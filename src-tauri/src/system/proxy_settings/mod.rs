use serde::Serialize;
use std::{io, net::SocketAddr};
use thiserror::Error;

#[cfg(target_os = "windows")]
#[path = "windows.rs"]
mod platform;
#[cfg(target_os = "linux")]
#[path = "linux.rs"]
mod platform;
#[cfg(target_os = "macos")]
#[path = "macos.rs"]
mod platform;

pub(crate) use platform::read_system_proxy;

#[derive(Error, Debug, Serialize)]
pub enum SystemProxyError {
    #[error(transparent)]
    ReadingSystem(
        #[from]
        #[serde(skip_serializing)]
        Box<dyn std::error::Error + Send + Sync>,
    ),
}

#[derive(Serialize)]
pub enum SystemProxyMode {
    Direct,
    Pac { url: String },
    Manual { host: String, port: u16, bypass: String },
}

#[derive(Clone, PartialEq)]
struct PacSettings {
    mode: platform::Mode,
    url: Option<String>,
}

trait PacStore {
    fn read(&self) -> io::Result<PacSettings>;
    fn write(&self, settings: &PacSettings) -> io::Result<()>;
}

struct Override<S> {
    store: S,
    previous: PacSettings,
    installed: PacSettings,
}

impl<S: PacStore> Override<S> {
    fn restore(&self) -> io::Result<()> {
        let current = self.store.read()?;
        // A new PAC URL belongs to the user, including their choice of mode.
        if current.url != self.installed.url {
            return Ok(());
        }
        let mut restored = self.previous.clone();
        if current.mode != self.installed.mode {
            restored.mode.clone_from(&current.mode);
        }
        if restored != current {
            self.store.write(&restored)?;
        }
        Ok(())
    }
}

struct ManagedPac<S>(Option<Override<S>>);

impl<S> Default for ManagedPac<S> {
    fn default() -> Self {
        Self(None)
    }
}

#[derive(Default)]
pub struct SystemPac(ManagedPac<platform::Session>);

impl SystemPac {
    pub fn restore(&mut self) -> io::Result<()> {
        self.0.restore()
    }

    pub fn apply(&mut self, address: SocketAddr) -> io::Result<()> {
        self.0.apply_with(platform::Session::open()?, address)
    }
}

impl<S: PacStore> ManagedPac<S> {
    fn apply_with(&mut self, store: S, address: SocketAddr) -> io::Result<()> {
        let previous = store.read()?;
        let installed = PacSettings {
            mode: platform::auto_mode(),
            url: Some(exposed_url(address)),
        };
        if previous == installed {
            return Ok(());
        }
        let change = self.0.insert(Override {
            store,
            previous,
            installed,
        });
        if let Err(err) = change.store.write(&change.installed) {
            self.restore()
                .map_err(|rollback| io::Error::other(format!("Cannot set system PAC: {err}; restore: {rollback}")))?;
            return Err(io::Error::other(format!("Cannot set system PAC: {err}")));
        }
        Ok(())
    }

    pub fn restore(&mut self) -> io::Result<()> {
        if let Some(change) = &self.0 {
            change.restore()?;
            self.0 = None;
        }
        Ok(())
    }
}

fn exposed_url(address: SocketAddr) -> String {
    format!("{}/proxy.pac", super::listener_url(address))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    impl PacStore for RefCell<PacSettings> {
        fn read(&self) -> io::Result<PacSettings> {
            Ok(self.borrow().clone())
        }
        fn write(&self, value: &PacSettings) -> io::Result<()> {
            self.replace(value.clone());
            Ok(())
        }
    }

    #[test]
    fn applies_listener_pac_and_only_tracks_changes_it_owns() {
        let address = "127.0.0.1:3129".parse().unwrap();
        let previous = PacSettings {
            mode: Default::default(),
            url: None,
        };
        let mut pac = ManagedPac::default();
        pac.apply_with(RefCell::new(previous.clone()), address).unwrap();
        let change = pac.0.as_ref().unwrap();
        assert!(change.previous == previous);
        let installed = change.store.read().unwrap();
        assert!(installed.mode == platform::auto_mode());
        assert_eq!(installed.url.as_deref(), Some("http://127.0.0.1:3129/proxy.pac"));
        pac.restore().unwrap();
        assert!(pac.0.is_none());
        pac.apply_with(RefCell::new(installed), address).unwrap();
        assert!(pac.0.is_none());
    }
    #[test]
    fn restores_previous_pac_but_preserves_external_edits() {
        let installed = PacSettings {
            mode: platform::auto_mode(),
            url: Some("http://localhost:3129/proxy.pac".into()),
        };
        let previous = PacSettings {
            mode: Default::default(),
            url: Some("https://enterprise.example/default.pac".into()),
        };
        let change = Override {
            store: RefCell::new(installed.clone()),
            installed: installed.clone(),
            previous: previous.clone(),
        };
        change.restore().unwrap();
        assert!(change.store.read().unwrap() == previous);
        let external = PacSettings {
            url: Some("https://enterprise.example/new.pac".into()),
            ..installed
        };
        change.store.write(&external).unwrap();
        change.restore().unwrap();
        assert!(change.store.read().unwrap() == external);
    }

    #[tokio::test]
    async fn published_url_serves_the_loaded_script_on_the_bound_port() {
        use crate::{commands::PacServerCommand, pac::server::ProxyPacServer};
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let path = std::env::temp_dir().join(format!("rs-proxy-exposed-{}.pac", std::process::id()));
        let script = "function FindProxyForURL(url, host) { return 'DIRECT'; }";
        std::fs::write(&path, script).unwrap();
        let result = ProxyPacServer::new(PacServerCommand {
            host: "localhost".into(),
            port: 0,
            pac_url: tauri::Url::from_file_path(&path).unwrap().to_string(),
        })
        .await;
        std::fs::remove_file(path).unwrap();
        let mut server = result.unwrap();
        let url = tauri::Url::parse(&exposed_url(server.address)).unwrap();
        assert_eq!(url.host_str(), Some("127.0.0.1"));
        assert_eq!(crate::pac_loader::load_str(url.as_str()).await.unwrap(), script);
        let ipv6 = std::net::SocketAddr::from((std::net::Ipv6Addr::LOCALHOST, server.address.port()));
        assert_eq!(crate::pac_loader::load_str(&exposed_url(ipv6)).await.unwrap(), script);
        let missing = url.join("/missing").unwrap();
        let Err(crate::pac_loader::LoaderError::Loading { source, .. }) =
            crate::pac_loader::load_str(missing.as_str()).await
        else {
            panic!("expected HTTP loading error");
        };
        assert!(source.to_string().contains("404"));

        for (method, status, header) in [
            ("HEAD", "200", "content-type: application/x-ns-proxy-autoconfig"),
            ("POST", "405", "allow: GET, HEAD"),
        ] {
            let mut client = tokio::net::TcpStream::connect(server.address).await.unwrap();
            client
                .write_all(
                    format!("{method} /proxy.pac HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n").as_bytes(),
                )
                .await
                .unwrap();
            let mut response = String::new();
            tokio::time::timeout(std::time::Duration::from_secs(5), client.read_to_string(&mut response))
                .await
                .unwrap()
                .unwrap();
            let (headers, body) = response.split_once("\r\n\r\n").unwrap();
            assert!(headers.starts_with(&format!("HTTP/1.1 {status}")));
            assert!(headers.lines().any(|line| line.eq_ignore_ascii_case(header)));
            assert!(body.is_empty());
        }
        server.shutdown().await.unwrap();
        for address in [server.address, ipv6] {
            assert!(tokio::net::TcpStream::connect(address).await.is_err());
        }
        assert_eq!(
            exposed_url("0.0.0.0:3129".parse().unwrap()),
            "http://127.0.0.1:3129/proxy.pac"
        );
        assert_eq!(exposed_url("[::]:3129".parse().unwrap()), "http://[::1]:3129/proxy.pac");
    }
}

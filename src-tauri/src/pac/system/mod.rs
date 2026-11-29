use std::{
    io,
    net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr},
};

#[cfg(target_os = "windows")]
#[path = "windows.rs"]
mod platform;
#[cfg(target_os = "linux")]
#[path = "linux.rs"]
mod platform;
#[cfg(target_os = "macos")]
#[path = "macos.rs"]
mod platform;

#[derive(Clone, PartialEq)]
struct Settings {
    mode: platform::Mode,
    url: Option<String>,
}

trait Store {
    fn read(&self) -> io::Result<Settings>;
    fn write(&self, settings: &Settings) -> io::Result<()>;
}

struct Override<S> {
    store: S,
    previous: Settings,
    installed: Settings,
}

impl<S: Store> Override<S> {
    fn restore(&self) -> io::Result<()> {
        let current = self.store.read()?;
        // A new PAC URL belongs to the user, including their choice of mode.
        if current.url != self.installed.url {
            return Ok(());
        }
        let mut restored = self.previous.clone();
        if current.mode != self.installed.mode {
            restored.mode = current.mode.clone();
        }
        if restored != current {
            self.store.write(&restored)?;
        }
        Ok(())
    }
}

#[derive(Default)]
pub struct SystemPac(Option<Override<platform::Session>>);

impl SystemPac {
    pub fn apply(&mut self, address: SocketAddr) -> io::Result<()> {
        let store = platform::Session::open()?;
        let previous = store.read()?;
        let installed = Settings {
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

fn exposed_url(mut address: SocketAddr) -> String {
    if address.ip().is_unspecified() {
        address.set_ip(if address.is_ipv4() {
            IpAddr::V4(Ipv4Addr::LOCALHOST)
        } else {
            IpAddr::V6(Ipv6Addr::LOCALHOST)
        });
    }
    format!("http://{address}/proxy.pac")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    impl Store for RefCell<Settings> {
        fn read(&self) -> io::Result<Settings> {
            Ok(self.borrow().clone())
        }
        fn write(&self, value: &Settings) -> io::Result<()> {
            self.replace(value.clone());
            Ok(())
        }
    }

    #[test]
    fn restores_previous_pac_but_preserves_external_edits() {
        let installed = Settings {
            mode: platform::auto_mode(),
            url: Some("http://localhost:3129/proxy.pac".into()),
        };
        let previous = Settings {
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
        let external = Settings {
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
            host: "127.0.0.1".into(),
            port: 0,
            pac_url: tauri::Url::from_file_path(&path).unwrap().to_string(),
        })
        .await;
        std::fs::remove_file(path).unwrap();
        let mut server = result.unwrap();
        let url = tauri::Url::parse(&exposed_url(server.address)).unwrap();
        assert_eq!(url.host_str(), Some("127.0.0.1"));
        let mut client = tokio::net::TcpStream::connect((url.host_str().unwrap(), url.port().unwrap()))
            .await
            .unwrap();
        client
            .write_all(
                format!(
                    "GET {} HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n",
                    url.path()
                )
                .as_bytes(),
            )
            .await
            .unwrap();
        let mut response = String::new();
        client.read_to_string(&mut response).await.unwrap();
        assert!(response.starts_with("HTTP/1.1 200"));
        assert!(response.ends_with(script));
        server.shutdown().await.unwrap();
        assert_eq!(
            exposed_url("0.0.0.0:3129".parse().unwrap()),
            "http://127.0.0.1:3129/proxy.pac"
        );
        assert_eq!(exposed_url("[::]:3129".parse().unwrap()), "http://[::1]:3129/proxy.pac");
    }
}

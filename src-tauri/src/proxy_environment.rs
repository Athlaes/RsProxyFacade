use std::{
    io,
    net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr},
};

trait Environment {
    type Value: PartialEq;
    fn value(url: &str) -> Self::Value;
    fn read(&self, name: &str) -> io::Result<Option<Self::Value>>;
    fn write(&self, name: &str, value: Option<&Self::Value>) -> io::Result<()>;
    fn notify(&self) {}
}

#[derive(Default)]
pub struct ProxyEnvironment {
    changes: Vec<Change<platform::Value>>,
}

struct Change<V> {
    name: &'static str,
    previous: Option<V>,
    installed: V,
}

impl ProxyEnvironment {
    pub fn apply(&mut self, mut address: SocketAddr) -> io::Result<()> {
        if address.ip().is_unspecified() {
            address.set_ip(if address.is_ipv4() {
                IpAddr::V4(Ipv4Addr::LOCALHOST)
            } else {
                IpAddr::V6(Ipv6Addr::LOCALHOST)
            });
        }
        install(&platform::Session, &mut self.changes, &format!("http://{address}"))
    }

    pub fn restore(&mut self) -> io::Result<()> {
        restore(&platform::Session, &mut self.changes)
    }
}

fn install<E: Environment>(env: &E, changes: &mut Vec<Change<E::Value>>, url: &str) -> io::Result<()> {
    for name in ["HTTP_PROXY", "HTTPS_PROXY"] {
        let installed = E::value(url);
        let result = env.read(name).and_then(|previous| {
            if previous.as_ref() != Some(&installed) {
                env.write(name, Some(&installed))?;
                changes.push(Change {
                    name,
                    previous,
                    installed,
                });
            }
            Ok(())
        });
        if let Err(err) = result {
            restore(env, changes)
                .map_err(|rollback| io::Error::other(format!("{name}: {err}; restoration failed: {rollback}")))?;
            return Err(io::Error::other(format!("{name}: {err}")));
        }
    }
    if !changes.is_empty() {
        env.notify();
    }
    Ok(())
}

fn restore<E: Environment>(env: &E, changes: &mut Vec<Change<E::Value>>) -> io::Result<()> {
    let mut error = None;
    let mut modified = false;
    changes.retain(|change| {
        let result = env.read(change.name).and_then(|current| {
            if current.as_ref() == Some(&change.installed) {
                env.write(change.name, change.previous.as_ref())?;
                modified = true;
            }
            Ok(())
        });
        if let Err(err) = result {
            error = Some(io::Error::other(format!("{}: {err}", change.name)));
            return true;
        }
        false
    });
    if modified {
        env.notify();
    }
    error.map_or(Ok(()), Err)
}

#[cfg(windows)]
mod platform {
    use super::*;
    use windows::{
        Win32::{
            Foundation::{LPARAM, WPARAM},
            UI::WindowsAndMessaging::{HWND_BROADCAST, SMTO_ABORTIFHUNG, SendMessageTimeoutW, WM_SETTINGCHANGE},
        },
        core::w,
    };
    use winreg::{RegKey, RegValue, enums::HKEY_CURRENT_USER, types::ToRegValue};

    pub type Value = RegValue<'static>;
    pub struct Session;
    impl Environment for Session {
        type Value = Value;
        fn value(url: &str) -> Value {
            let value = url.to_reg_value();
            RegValue {
                bytes: value.bytes.into_owned().into(),
                vtype: value.vtype,
            }
        }
        fn read(&self, name: &str) -> io::Result<Option<Value>> {
            let result = RegKey::predef(HKEY_CURRENT_USER)
                .open_subkey("Environment")
                .and_then(|key| key.get_raw_value(name));
            match result {
                Ok(v) => Ok(Some(v)),
                Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
                Err(e) => Err(e),
            }
        }
        fn write(&self, name: &str, value: Option<&Value>) -> io::Result<()> {
            let (key, _) = RegKey::predef(HKEY_CURRENT_USER).create_subkey("Environment")?;
            match value {
                Some(v) => key.set_raw_value(name, v),
                None => key.delete_value(name),
            }
        }
        fn notify(&self) {
            // The Environment string has static storage for the duration of the broadcast.
            unsafe {
                let _ = SendMessageTimeoutW(
                    HWND_BROADCAST,
                    WM_SETTINGCHANGE,
                    WPARAM(0),
                    LPARAM(w!("Environment").as_ptr() as isize),
                    SMTO_ABORTIFHUNG,
                    250,
                    None,
                );
            }
        }
    }
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
mod platform {
    use super::*;
    use std::process::Command;

    pub type Value = String;
    pub struct Session;

    impl Environment for Session {
        type Value = Value;
        fn value(url: &str) -> Value {
            url.to_owned()
        }

        #[cfg(target_os = "linux")]
        fn read(&self, name: &str) -> io::Result<Option<Value>> {
            let output = Command::new("busctl")
                .args([
                    "--user",
                    "--json=short",
                    "get-property",
                    "org.freedesktop.systemd1",
                    "/org/freedesktop/systemd1",
                    "org.freedesktop.systemd1.Manager",
                    "Environment",
                ])
                .output()?;
            if !output.status.success() {
                return Err(io::Error::other("Cannot read systemd user environment"));
            }
            #[derive(serde::Deserialize)]
            struct Property {
                data: Vec<String>,
            }
            let property: Property = serde_json::from_slice(&output.stdout)?;
            Ok(property
                .data
                .iter()
                .filter_map(|s| s.split_once('='))
                .find(|(k, _)| *k == name)
                .map(|(_, v)| v.to_owned()))
        }

        #[cfg(target_os = "macos")]
        fn read(&self, name: &str) -> io::Result<Option<Value>> {
            let output = Command::new("launchctl").args(["getenv", name]).output()?;
            if output.status.code() == Some(1) && output.stderr.is_empty() {
                return Ok(None);
            }
            if !output.status.success() {
                return Err(io::Error::other("Cannot read launchd user environment"));
            }
            let value = String::from_utf8(output.stdout).map_err(io::Error::other)?;
            Ok(Some(value.strip_suffix('\n').unwrap_or(&value).to_owned()))
        }

        fn write(&self, name: &str, value: Option<&Value>) -> io::Result<()> {
            #[cfg(target_os = "linux")]
            let mut command = {
                let mut cmd = Command::new("systemctl");
                cmd.arg("--user");
                match value {
                    Some(v) => cmd.args(["set-environment", &format!("{name}={v}")]),
                    None => cmd.args(["unset-environment", name]),
                };
                cmd
            };
            #[cfg(target_os = "macos")]
            let mut command = {
                let mut cmd = Command::new("launchctl");
                match value {
                    Some(v) => cmd.args(["setenv", name, v]),
                    None => cmd.args(["unsetenv", name]),
                };
                cmd
            };
            if command.output()?.status.success() {
                Ok(())
            } else {
                Err(io::Error::other("Cannot update user session environment"))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{cell::RefCell, collections::HashMap};

    #[derive(Default)]
    struct Session {
        values: RefCell<HashMap<String, String>>,
        fail_https_write: bool,
    }

    impl Environment for Session {
        type Value = String;
        fn value(url: &str) -> String {
            url.to_owned()
        }
        fn read(&self, name: &str) -> io::Result<Option<String>> {
            Ok(self.values.borrow().get(name).cloned())
        }
        fn write(&self, name: &str, value: Option<&String>) -> io::Result<()> {
            if self.fail_https_write && name == "HTTPS_PROXY" {
                return Err(io::Error::other("write refused"));
            }
            let mut values = self.values.borrow_mut();
            match value {
                Some(v) => values.insert(name.to_owned(), v.clone()),
                None => values.remove(name),
            };
            Ok(())
        }
    }

    #[test]
    fn restores_existing_and_absent_values() {
        let env = Session::default();
        env.values.borrow_mut().insert("HTTPS_PROXY".into(), "original".into());
        let mut changes = Vec::new();
        let url = "http://[::1]:3128";
        install(&env, &mut changes, url).unwrap();
        for name in ["HTTP_PROXY", "HTTPS_PROXY"] {
            assert_eq!(env.read(name).unwrap().as_deref(), Some(url));
        }
        restore(&env, &mut changes).unwrap();
        assert_eq!(env.read("HTTPS_PROXY").unwrap().as_deref(), Some("original"));
        assert_eq!(env.read("HTTP_PROXY").unwrap(), None);
        assert!(changes.is_empty());
    }

    #[test]
    fn preserves_external_change_and_rolls_back_partial_install() {
        let mut env = Session {
            fail_https_write: true,
            ..Session::default()
        };
        let mut changes = Vec::new();
        assert!(install(&env, &mut changes, "http://localhost:3128").is_err());
        assert!(env.values.borrow().is_empty());
        env.fail_https_write = false;
        install(&env, &mut changes, "http://localhost:3128").unwrap();
        env.values.borrow_mut().insert("HTTP_PROXY".into(), "external".into());
        restore(&env, &mut changes).unwrap();
        assert_eq!(env.read("HTTP_PROXY").unwrap().as_deref(), Some("external"));
        assert_eq!(env.read("HTTPS_PROXY").unwrap(), None);
    }
}

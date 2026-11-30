use std::{io, net::SocketAddr};

#[cfg(windows)]
#[path = "windows.rs"]
mod platform;
#[cfg(any(target_os = "linux", target_os = "macos"))]
#[path = "unix.rs"]
mod platform;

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
    pub fn apply(&mut self, address: SocketAddr) -> io::Result<()> {
        install(&platform::Session, &mut self.changes, &super::listener_url(address))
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

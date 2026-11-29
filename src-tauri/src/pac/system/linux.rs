use super::*;
use crate::proxy::system_proxy::linux::pac_settings;
use gio::prelude::*;

pub(super) type Mode = Option<String>;
pub(super) fn auto_mode() -> Mode {
    Some("auto".into())
}
pub(super) struct Session;
impl Session {
    pub(super) fn open() -> io::Result<Self> {
        Ok(Self)
    }
}

impl Store for Session {
    fn read(&self) -> io::Result<Settings> {
        let proxy = pac_settings().map_err(io::Error::other)?;
        let get = |key| proxy.user_value(key).and_then(|value| value.get::<String>());
        Ok(Settings {
            mode: get("mode"),
            url: get("autoconfig-url"),
        })
    }

    fn write(&self, config: &Settings) -> io::Result<()> {
        let proxy = pac_settings().map_err(io::Error::other)?;
        proxy.delay();
        for (key, value) in [("autoconfig-url", &config.url), ("mode", &config.mode)] {
            if !proxy.is_writable(key) {
                return Err(io::Error::other(format!("GSettings key {key} is locked")));
            }
            match value {
                Some(s) => proxy.set_string(key, s).map_err(io::Error::other)?,
                None => proxy.reset(key),
            }
        }
        proxy.apply();
        gio::Settings::sync();
        if self.read()? != *config {
            return Err(io::Error::other("GNOME did not apply the PAC settings"));
        }
        Ok(())
    }
}

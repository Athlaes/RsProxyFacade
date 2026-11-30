use super::Environment;
use std::io;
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

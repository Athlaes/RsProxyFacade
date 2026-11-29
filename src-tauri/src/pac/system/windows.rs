use super::*;
use windows::{
    Win32::{
        Foundation::{GlobalFree, HGLOBAL},
        Networking::WinInet::*,
    },
    core::PWSTR,
};

pub(super) type Mode = u32;
pub(super) fn auto_mode() -> Mode {
    PROXY_TYPE_DIRECT | PROXY_TYPE_AUTO_PROXY_URL
}
pub(super) struct Session;
impl Session {
    pub(super) fn open() -> io::Result<Self> {
        Ok(Self)
    }
}

fn list(options: &mut [INTERNET_PER_CONN_OPTIONW]) -> INTERNET_PER_CONN_OPTION_LISTW {
    INTERNET_PER_CONN_OPTION_LISTW {
        dwSize: size_of::<INTERNET_PER_CONN_OPTION_LISTW>() as u32,
        dwOptionCount: options.len() as u32,
        pOptions: options.as_mut_ptr(),
        ..Default::default() // Default LAN connection of the current user.
    }
}

impl Store for Session {
    fn read(&self) -> io::Result<Settings> {
        let mut options = [
            INTERNET_PER_CONN_OPTIONW {
                dwOption: INTERNET_PER_CONN(INTERNET_PER_CONN_FLAGS_UI),
                ..Default::default()
            },
            INTERNET_PER_CONN_OPTIONW {
                dwOption: INTERNET_PER_CONN_AUTOCONFIG_URL,
                ..Default::default()
            },
        ];
        let mut list = list(&mut options);
        let mut len = list.dwSize;
        // WinINet returns an owned GlobalAlloc string for the URL option.
        unsafe {
            let result = InternetQueryOptionW(
                None,
                INTERNET_OPTION_PER_CONNECTION_OPTION,
                Some((&raw mut list).cast()),
                &mut len,
            );
            let ptr = options[1].Value.pszValue;
            let url = if ptr.is_null() {
                Ok(None)
            } else {
                let url = ptr.to_string().map(Some);
                let _ = GlobalFree(Some(HGLOBAL(ptr.0.cast())));
                url
            };
            result.map_err(io::Error::other)?;
            Ok(Settings {
                mode: options[0].Value.dwValue,
                url: url.map_err(io::Error::other)?.filter(|s| !s.is_empty()),
            })
        }
    }

    fn write(&self, settings: &Settings) -> io::Result<()> {
        let mut url: Vec<u16> = settings
            .url
            .as_deref()
            .unwrap_or("")
            .encode_utf16()
            .chain([0])
            .collect();
        let mut options = [
            INTERNET_PER_CONN_OPTIONW {
                dwOption: INTERNET_PER_CONN_AUTOCONFIG_URL,
                Value: INTERNET_PER_CONN_OPTIONW_0 {
                    pszValue: PWSTR(url.as_mut_ptr()),
                },
            },
            INTERNET_PER_CONN_OPTIONW {
                dwOption: INTERNET_PER_CONN_FLAGS,
                Value: INTERNET_PER_CONN_OPTIONW_0 { dwValue: settings.mode },
            },
        ];
        let list = list(&mut options);
        // Both the option array and UTF-16 backing storage live through this call.
        unsafe {
            InternetSetOptionW(
                None,
                INTERNET_OPTION_PER_CONNECTION_OPTION,
                Some((&raw const list).cast()),
                list.dwSize,
            )
            .map_err(io::Error::other)?;
            InternetSetOptionW(None, INTERNET_OPTION_SETTINGS_CHANGED, None, 0).map_err(io::Error::other)?;
            InternetSetOptionW(None, INTERNET_OPTION_REFRESH, None, 0).map_err(io::Error::other)
        }
    }
}

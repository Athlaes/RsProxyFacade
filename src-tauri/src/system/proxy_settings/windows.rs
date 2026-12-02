use tauri::Url;
use windows::{
    Win32::{
        Foundation::{GlobalFree, HGLOBAL},
        Networking::{
            WinHttp::{WINHTTP_CURRENT_USER_IE_PROXY_CONFIG, WinHttpGetIEProxyConfigForCurrentUser},
            WinInet::*,
        },
    },
    core::PWSTR,
};

use super::{PacSettings, PacStore, SystemProxyError, SystemProxyMode};
use std::io;

#[derive(Default)]
struct NativeConfig(WINHTTP_CURRENT_USER_IE_PROXY_CONFIG);

impl Drop for NativeConfig {
    fn drop(&mut self) {
        for ptr in [self.0.lpszAutoConfigUrl, self.0.lpszProxy, self.0.lpszProxyBypass] {
            if !ptr.is_null() {
                // WinHTTP allocates these strings with GlobalAlloc.
                unsafe {
                    let _ = GlobalFree(Some(HGLOBAL(ptr.0.cast())));
                }
            }
        }
    }
}

// The non-null pointer must reference a live, zero-terminated WinHTTP string.
unsafe fn copy_string(ptr: PWSTR) -> Result<Option<String>, SystemProxyError> {
    if ptr.is_null() {
        return Ok(None);
    }
    let value = unsafe {
        ptr.to_string()
            .map_err(|error| SystemProxyError::ReadingSystem(Box::new(error)))?
    };
    Ok((!value.is_empty()).then_some(value))
}

fn parse_proxy(value: &str) -> Result<(String, u16), SystemProxyError> {
    let address = value.trim();
    if address.contains(['=', ';']) || address.chars().any(char::is_whitespace) {
        return Err(SystemProxyError::ReadingSystem(
            "Advanced proxy settings are unsupported; configure a single proxy address and port in Windows Settings"
                .into(),
        ));
    }
    if address.is_empty() || address.contains(['/', '\\', '@', '?', '#']) {
        return Err(SystemProxyError::ReadingSystem("Invalid system proxy address".into()));
    }
    let url =
        Url::parse(&format!("http://{address}")).map_err(|error| SystemProxyError::ReadingSystem(Box::new(error)))?;
    let host = url
        .host()
        .ok_or_else(|| SystemProxyError::ReadingSystem("Missing system proxy host".into()))?;
    let port = url
        .port_or_known_default()
        .ok_or_else(|| SystemProxyError::ReadingSystem("Missing system proxy port".into()))?;
    if port == 0 {
        return Err(SystemProxyError::ReadingSystem("Invalid system proxy port".into()));
    }
    Ok((host.to_string(), port))
}

pub(crate) fn read_system_proxy() -> Result<SystemProxyMode, SystemProxyError> {
    let mut native = NativeConfig::default();
    // The guard keeps allocations alive during conversion and frees them on every exit.
    unsafe {
        WinHttpGetIEProxyConfigForCurrentUser(&mut native.0)
            .map_err(|error| SystemProxyError::ReadingSystem(Box::new(error)))?;
        decode_proxy(&native.0)
    }
}

// All non-null string pointers must remain valid through this call.
unsafe fn decode_proxy(native: &WINHTTP_CURRENT_USER_IE_PROXY_CONFIG) -> Result<SystemProxyMode, SystemProxyError> {
    unsafe {
        if let Some(url) = copy_string(native.lpszAutoConfigUrl)? {
            return Ok(SystemProxyMode::Pac { url });
        }
        if let Some(proxy) = copy_string(native.lpszProxy)? {
            let (host, port) = parse_proxy(&proxy)?;
            return Ok(SystemProxyMode::Manual {
                host,
                port,
                bypass: copy_string(native.lpszProxyBypass)?.unwrap_or_default(),
            });
        }
    }
    // Automatic discovery (fAutoDetect / WPAD) is deliberately ignored for now.
    Ok(SystemProxyMode::Direct)
}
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

impl PacStore for Session {
    fn read(&self) -> io::Result<PacSettings> {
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
            Ok(PacSettings {
                mode: options[0].Value.dwValue,
                url: url.map_err(io::Error::other)?.filter(|s| !s.is_empty()),
            })
        }
    }

    fn write(&self, settings: &PacSettings) -> io::Result<()> {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pac_precedes_manual_proxy_and_bypass_survives_utf16_conversion() {
        let wide = |value: &str| value.encode_utf16().chain([0]).collect::<Vec<_>>();
        let mut pac = wide("https://config.example/réseau.pac");
        let mut proxy = wide("proxy.example:8123");
        let mut bypass = wide("<local>;*.example");
        let mut config = WINHTTP_CURRENT_USER_IE_PROXY_CONFIG::default();
        // The backing buffers outlive every decode and are not owned by WinHTTP.
        assert!(matches!(
            unsafe { decode_proxy(&config) }.unwrap(),
            SystemProxyMode::Direct
        ));
        config.lpszProxy = PWSTR(proxy.as_mut_ptr());
        config.lpszProxyBypass = PWSTR(bypass.as_mut_ptr());
        assert!(
            matches!(unsafe { decode_proxy(&config) }.unwrap(), SystemProxyMode::Manual {host,port:8123,bypass}
            if host == "proxy.example" && bypass == "<local>;*.example")
        );
        config.lpszAutoConfigUrl = PWSTR(pac.as_mut_ptr());
        assert!(
            matches!(unsafe { decode_proxy(&config) }.unwrap(), SystemProxyMode::Pac {url} if url == "https://config.example/réseau.pac")
        );
    }
    #[test]
    fn absent_native_strings_are_supported() {
        assert_eq!(unsafe { copy_string(PWSTR::null()) }.unwrap(), None);
    }

    #[test]
    fn manual_proxy_preserves_default_port() {
        assert_eq!(parse_proxy("proxy.example:80").unwrap(), ("proxy.example".into(), 80));
        assert_eq!(
            parse_proxy("proxy.example:8080").unwrap(),
            ("proxy.example".into(), 8080)
        );
    }

    #[test]
    fn advanced_proxy_settings_are_rejected() {
        for value in [
            "http=proxy-a:8080;https=proxy-b:80",
            "http=proxy:8080",
            "proxy-a:80 proxy-b:80",
        ] {
            assert!(parse_proxy(value).is_err());
        }
    }

    #[test]
    fn malformed_addresses_are_not_silently_truncated() {
        for value in [
            "http=",
            "proxy:8080/path",
            "user:secret@proxy:8080",
            "proxy:0",
            "proxy:8080?query",
        ] {
            assert!(parse_proxy(value).is_err());
        }
    }
}

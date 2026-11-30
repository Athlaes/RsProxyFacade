use core_foundation::{
    array::CFArray,
    base::{CFType, TCFType},
    dictionary::{CFDictionary, CFDictionaryCreateMutableCopy, CFDictionaryRef, CFMutableDictionary},
    number::CFNumber,
    string::{CFString, CFStringRef},
};
use system_configuration::{
    dynamic_store::SCDynamicStoreBuilder,
    preferences::SCPreferences,
    sys::preferences::{SCPreferencesApplyChanges, SCPreferencesCommitChanges, SCPreferencesLock, SCPreferencesRef},
};

use super::{PacSettings, PacStore, SystemProxyError, SystemProxyMode};
use std::io;

type ProxySettings = CFDictionary<CFString, CFType>;

fn error(message: impl Into<String>) -> SystemProxyError {
    SystemProxyError::ReadingSystem(message.into().into())
}

fn number(settings: &ProxySettings, key: &str) -> Result<Option<i64>, SystemProxyError> {
    settings
        .find(CFString::new(key))
        .map(|value| {
            value
                .downcast::<CFNumber>()
                .and_then(|number| number.to_i64())
                .ok_or_else(|| error(format!("Invalid macOS proxy setting: {key}")))
        })
        .transpose()
}

fn enabled(settings: &ProxySettings, key: &str) -> Result<bool, SystemProxyError> {
    Ok(number(settings, key)?.unwrap_or(0) != 0)
}

fn string(settings: &ProxySettings, key: &str) -> Result<String, SystemProxyError> {
    settings
        .find(CFString::new(key))
        .and_then(|value| value.downcast::<CFString>())
        .map(|value| value.to_string())
        .filter(|value| !value.trim().is_empty())
        .ok_or_else(|| error(format!("Missing or invalid macOS proxy setting: {key}")))
}

fn endpoint(settings: &ProxySettings, protocol: &str) -> Result<(String, u16), SystemProxyError> {
    let host = string(settings, &format!("{protocol}Proxy"))?;
    let port = number(settings, &format!("{protocol}Port"))?
        .and_then(|port| u16::try_from(port).ok())
        .filter(|port| *port != 0)
        .ok_or_else(|| error(format!("Missing or invalid macOS {protocol} proxy port")))?;
    Ok((host.trim().to_owned(), port))
}

fn read_settings(settings: &ProxySettings) -> Result<SystemProxyMode, SystemProxyError> {
    // An explicit PAC takes precedence; ProxyAutoDiscoveryEnable (WPAD) is ignored.
    if enabled(settings, "ProxyAutoConfigEnable")? {
        return Ok(SystemProxyMode::Pac {
            url: string(settings, "ProxyAutoConfigURLString")?,
        });
    }
    if enabled(settings, "SOCKSEnable")? {
        return Err(error("SOCKS system proxies are not supported"));
    }
    let http = enabled(settings, "HTTPEnable")?;
    let https = enabled(settings, "HTTPSEnable")?;
    if !http && !https {
        return Ok(SystemProxyMode::Direct);
    }
    if !http || !https {
        return Err(error(
            "Configure the same proxy for both HTTP and HTTPS in macOS settings",
        ));
    }
    let (host, port) = endpoint(settings, "HTTP")?;
    let (https_host, https_port) = endpoint(settings, "HTTPS")?;
    if !host.eq_ignore_ascii_case(&https_host) || port != https_port {
        return Err(error("Separate HTTP and HTTPS system proxies are not supported"));
    }
    let mut bypass = Vec::new();
    if let Some(value) = settings.find(CFString::new("ExceptionsList")) {
        let array = value
            .downcast::<CFArray>()
            .ok_or_else(|| error("Invalid macOS proxy exclusions"))?;
        for item in array.iter() {
            // SystemConfiguration returns an array of CF objects. Check each object's type.
            let value = unsafe { CFType::wrap_under_get_rule(*item) };
            let exception = value
                .downcast::<CFString>()
                .ok_or_else(|| error("Invalid macOS proxy exclusion"))?;
            bypass.push(exception.to_string());
        }
    }
    if enabled(settings, "ExcludeSimpleHostnames")? {
        bypass.push("<local>".into());
    }
    Ok(SystemProxyMode::Manual {
        host,
        port,
        bypass: bypass.join(";"),
    })
}

pub(crate) fn read_system_proxy() -> Result<SystemProxyMode, SystemProxyError> {
    let store = SCDynamicStoreBuilder::new("rs-proxy-facade")
        .build()
        .ok_or_else(|| error("Could not open the macOS system configuration store"))?;
    // None means either unavailable settings or an API failure, not a confirmed DIRECT route.
    let settings = store
        .get_proxies()
        .ok_or_else(|| error("Could not read macOS proxy settings"))?;
    read_settings(&settings)
}

// These two SystemConfiguration path functions are absent from system-configuration-sys.
unsafe extern "C" {
    fn SCPreferencesPathGetValue(prefs: SCPreferencesRef, path: CFStringRef) -> CFDictionaryRef;
    fn SCPreferencesPathSetValue(prefs: SCPreferencesRef, path: CFStringRef, value: CFDictionaryRef) -> u8;
}

pub(super) type Mode = Option<i64>;
pub(super) fn auto_mode() -> Mode {
    Some(1)
}
pub(super) struct Session {
    path: String,
}
impl Session {
    pub(super) fn open() -> io::Result<Self> {
        let store = SCDynamicStoreBuilder::new("rs-proxy-facade")
            .build()
            .ok_or_else(|| io::Error::other("Cannot open SystemConfiguration"))?;
        for key in ["State:/Network/Global/IPv4", "State:/Network/Global/IPv6"] {
            if let Some(dict) = store.get(key).and_then(|p| p.downcast::<CFDictionary>()) {
                let dict: ProxySettings = unsafe { ProxySettings::wrap_under_get_rule(dict.as_concrete_TypeRef()) };
                if let Some(id) = dict
                    .find(CFString::new("PrimaryService"))
                    .and_then(|v| v.downcast::<CFString>())
                {
                    return Ok(Self {
                        path: format!("/NetworkServices/{id}/Proxies"),
                    });
                }
            }
        }
        Err(io::Error::other("Cannot find the primary macOS network service"))
    }

    fn dictionary(&self, prefs: &SCPreferences) -> io::Result<ProxySettings> {
        let path = CFString::new(&self.path);
        let ptr = unsafe { SCPreferencesPathGetValue(prefs.as_concrete_TypeRef(), path.as_concrete_TypeRef()) };
        if ptr.is_null() {
            return Err(io::Error::other("Network service proxy configuration unavailable"));
        }
        Ok(unsafe { ProxySettings::wrap_under_get_rule(ptr) })
    }
}

fn pac_from_dictionary(dict: &ProxySettings) -> io::Result<PacSettings> {
    let mode = dict
        .find(CFString::new("ProxyAutoConfigEnable"))
        .map(|v| {
            v.downcast::<CFNumber>()
                .and_then(|n| n.to_i64())
                .ok_or_else(|| io::Error::other("Invalid ProxyAutoConfigEnable"))
        })
        .transpose()?;
    let url = dict
        .find(CFString::new("ProxyAutoConfigURLString"))
        .map(|v| {
            v.downcast::<CFString>()
                .map(|s| s.to_string())
                .ok_or_else(|| io::Error::other("Invalid ProxyAutoConfigURLString"))
        })
        .transpose()?;
    Ok(PacSettings { mode, url })
}

fn updated_pac_dictionary(dict: &ProxySettings, settings: &PacSettings) -> CFMutableDictionary<CFString, CFType> {
    let copy = unsafe { CFDictionaryCreateMutableCopy(std::ptr::null(), 0, dict.as_concrete_TypeRef()) };
    let mut copy: CFMutableDictionary<CFString, CFType> = unsafe { CFMutableDictionary::wrap_under_create_rule(copy) };
    for (key, value) in [
        (
            "ProxyAutoConfigEnable",
            settings.mode.map(|v| CFNumber::from(v).as_CFType()),
        ),
        (
            "ProxyAutoConfigURLString",
            settings.url.as_ref().map(|v| CFString::new(v).as_CFType()),
        ),
    ] {
        let key = CFString::new(key);
        match value {
            Some(value) => copy.set(key, value),
            None => copy.remove(key),
        }
    }
    copy
}

impl PacStore for Session {
    fn read(&self) -> io::Result<PacSettings> {
        let prefs = SCPreferences::default(&CFString::new("rs-proxy-facade"));
        let dict = self.dictionary(&prefs)?;
        pac_from_dictionary(&dict)
    }

    fn write(&self, settings: &PacSettings) -> io::Result<()> {
        let prefs = SCPreferences::default(&CFString::new("rs-proxy-facade"));
        let handle = prefs.as_concrete_TypeRef();
        // Releasing the preferences session also releases its lock.
        if unsafe { SCPreferencesLock(handle, 0) } == 0 {
            return Err(io::Error::other("Cannot lock network preferences; check permissions"));
        }
        let dict = self.dictionary(&prefs)?;
        let copy = updated_pac_dictionary(&dict, settings);
        let path = CFString::new(&self.path);
        if unsafe {
            SCPreferencesPathSetValue(
                handle,
                path.as_concrete_TypeRef(),
                copy.to_immutable().as_concrete_TypeRef(),
            ) == 0
                || SCPreferencesCommitChanges(handle) == 0
                || SCPreferencesApplyChanges(handle) == 0
        } {
            return Err(io::Error::other(
                "Cannot apply network proxy settings; check permissions",
            ));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dictionary(entries: &[(&str, CFType)]) -> ProxySettings {
        CFDictionary::from_CFType_pairs(
            &entries
                .iter()
                .map(|(key, value)| (CFString::new(key), value.clone()))
                .collect::<Vec<_>>(),
        )
    }

    fn manual(http_port: i64, https_port: i64) -> Vec<(&'static str, CFType)> {
        vec![
            ("HTTPEnable", CFNumber::from(1).as_CFType()),
            ("HTTPSEnable", CFNumber::from(1).as_CFType()),
            ("HTTPProxy", CFString::new("proxy.example").as_CFType()),
            ("HTTPSProxy", CFString::new("proxy.example").as_CFType()),
            ("HTTPPort", CFNumber::from(http_port).as_CFType()),
            ("HTTPSPort", CFNumber::from(https_port).as_CFType()),
        ]
    }

    #[test]
    fn applying_and_removing_pac_preserves_unrelated_network_settings() {
        let original = dictionary(&manual(8080, 8080));
        let previous = pac_from_dictionary(&original).unwrap();
        let installed = PacSettings {
            mode: auto_mode(),
            url: Some("http://127.0.0.1:3129/proxy.pac".into()),
        };
        let changed = updated_pac_dictionary(&original, &installed).to_immutable();
        assert!(pac_from_dictionary(&changed).unwrap() == installed);
        assert!(
            matches!(read_settings(&changed).unwrap(), SystemProxyMode::Pac {url} if Some(url.as_str()) == installed.url.as_deref())
        );
        let restored = updated_pac_dictionary(&changed, &previous).to_immutable();
        assert!(pac_from_dictionary(&restored).unwrap() == previous);
        assert!(
            matches!(read_settings(&restored).unwrap(), SystemProxyMode::Manual {host, port: 8080, ..} if host == "proxy.example")
        );
    }
    #[test]
    fn pac_snapshot_distinguishes_absent_disabled_and_invalid_values() {
        let missing = pac_from_dictionary(&dictionary(&[])).unwrap();
        assert!(missing.mode.is_none() && missing.url.is_none());
        let saved = dictionary(&[
            ("ProxyAutoConfigEnable", CFNumber::from(0).as_CFType()),
            (
                "ProxyAutoConfigURLString",
                CFString::new("https://config.example/previous.pac").as_CFType(),
            ),
        ]);
        let snapshot = pac_from_dictionary(&saved).unwrap();
        assert_eq!(snapshot.mode, Some(0));
        assert_eq!(snapshot.url.as_deref(), Some("https://config.example/previous.pac"));
        assert!(
            pac_from_dictionary(&dictionary(&[(
                "ProxyAutoConfigURLString",
                CFNumber::from(1).as_CFType()
            )]))
            .is_err()
        );
    }
    #[test]
    fn direct_and_wpad_only_do_not_enable_a_proxy() {
        assert!(matches!(
            read_settings(&dictionary(&[])).unwrap(),
            SystemProxyMode::Direct
        ));
        let settings = dictionary(&[("ProxyAutoDiscoveryEnable", CFNumber::from(1).as_CFType())]);
        assert!(matches!(read_settings(&settings).unwrap(), SystemProxyMode::Direct));
    }

    #[test]
    fn explicit_pac_has_priority_and_requires_a_url() {
        let mut entries = manual(80, 8080);
        entries.push(("ProxyAutoConfigEnable", CFNumber::from(1).as_CFType()));
        assert!(read_settings(&dictionary(&entries)).is_err());
        entries.push((
            "ProxyAutoConfigURLString",
            CFString::new("https://config.example/proxy.pac").as_CFType(),
        ));
        assert!(
            matches!(read_settings(&dictionary(&entries)).unwrap(), SystemProxyMode::Pac { url } if url == "https://config.example/proxy.pac")
        );
    }

    #[test]
    fn common_proxy_preserves_port_80_and_exclusions() {
        let mut entries = manual(80, 80);
        entries.push(("ExcludeSimpleHostnames", CFNumber::from(1).as_CFType()));
        entries.push((
            "ExceptionsList",
            CFArray::from_CFTypes(&[CFString::new("*.example"), CFString::new("10.0.0.0/8")]).as_CFType(),
        ));
        let SystemProxyMode::Manual { host, port, bypass } = read_settings(&dictionary(&entries)).unwrap() else {
            panic!("Expected manual proxy")
        };
        assert_eq!(host, "proxy.example");
        assert_eq!(port, 80);
        assert_eq!(bypass, "*.example;10.0.0.0/8;<local>");
    }

    #[test]
    fn unsupported_or_malformed_settings_fail() {
        assert!(read_settings(&dictionary(&manual(80, 8080))).is_err());
        assert!(read_settings(&dictionary(&manual(0, 0))).is_err());
        assert!(read_settings(&dictionary(&manual(65536, 65536))).is_err());
        assert!(read_settings(&dictionary(&[("HTTPEnable", CFNumber::from(1).as_CFType())])).is_err());
        assert!(read_settings(&dictionary(&[("SOCKSEnable", CFNumber::from(1).as_CFType())])).is_err());
        assert!(read_settings(&dictionary(&[("HTTPEnable", CFString::new("invalid").as_CFType())])).is_err());
    }
}

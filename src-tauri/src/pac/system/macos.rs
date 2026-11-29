use super::*;
use core_foundation::{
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

// These two SystemConfiguration path functions are absent from system-configuration-sys.
unsafe extern "C" {
    fn SCPreferencesPathGetValue(prefs: SCPreferencesRef, path: CFStringRef) -> CFDictionaryRef;
    fn SCPreferencesPathSetValue(prefs: SCPreferencesRef, path: CFStringRef, value: CFDictionaryRef) -> u8;
}

pub(super) type Mode = Option<i64>;
pub(super) fn auto_mode() -> Mode {
    Some(1)
}
type Dict = CFDictionary<CFString, CFType>;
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
                let dict: Dict = unsafe { Dict::wrap_under_get_rule(dict.as_concrete_TypeRef()) };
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

    fn dictionary(&self, prefs: &SCPreferences) -> io::Result<Dict> {
        let path = CFString::new(&self.path);
        let ptr = unsafe { SCPreferencesPathGetValue(prefs.as_concrete_TypeRef(), path.as_concrete_TypeRef()) };
        if ptr.is_null() {
            return Err(io::Error::other("Network service proxy configuration unavailable"));
        }
        Ok(unsafe { Dict::wrap_under_get_rule(ptr) })
    }
}

impl Store for Session {
    fn read(&self) -> io::Result<Settings> {
        let prefs = SCPreferences::default(&CFString::new("rs-proxy-facade"));
        let dict = self.dictionary(&prefs)?;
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
        Ok(Settings { mode, url })
    }

    fn write(&self, settings: &Settings) -> io::Result<()> {
        let prefs = SCPreferences::default(&CFString::new("rs-proxy-facade"));
        let handle = prefs.as_concrete_TypeRef();
        // Releasing the preferences session also releases its lock.
        if unsafe { SCPreferencesLock(handle, 0) } == 0 {
            return Err(io::Error::other("Cannot lock network preferences; check permissions"));
        }
        let dict = self.dictionary(&prefs)?;
        let copy = unsafe { CFDictionaryCreateMutableCopy(std::ptr::null(), 0, dict.as_concrete_TypeRef()) };
        let mut copy: CFMutableDictionary<CFString, CFType> =
            unsafe { CFMutableDictionary::wrap_under_create_rule(copy) };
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

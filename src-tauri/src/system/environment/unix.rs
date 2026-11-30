use super::Environment;
use std::io;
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

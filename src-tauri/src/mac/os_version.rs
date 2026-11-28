//! The operating system's version, as the startup log reports it.

use std::process::Command;

/// The log field that names the system the report came from.
pub(crate) const KIND: &str = "macos";

fn sw_vers(flag: &str) -> Option<String> {
    let output = Command::new("/usr/bin/sw_vers").arg(flag).output().ok()?;
    if !output.status.success() {
        return None;
    }
    let value = String::from_utf8_lossy(&output.stdout).trim().to_string();
    (!value.is_empty()).then_some(value)
}

/// The product version (for example `15.2`) and its build (`24C101`).
pub(crate) fn system_version() -> (String, String) {
    (
        sw_vers("-productVersion").unwrap_or_default(),
        sw_vers("-buildVersion").unwrap_or_default(),
    )
}

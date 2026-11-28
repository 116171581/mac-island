//! The operating system's version, as the startup log reports it.

use windows::Win32::System::Registry::HKEY_LOCAL_MACHINE;

use super::registry;

/// The log field that names the system the report came from.
pub(crate) const KIND: &str = "windows";

/// The product name's release (`22H2`) and its build number (`22621`).
pub(crate) fn system_version() -> (String, String) {
    let read = |value| {
        registry::read_string(
            HKEY_LOCAL_MACHINE,
            r"SOFTWARE\Microsoft\Windows NT\CurrentVersion",
            value,
        )
        .unwrap_or_default()
    };
    (read("DisplayVersion"), read("CurrentBuild"))
}

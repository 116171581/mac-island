//! The version a program file reports, read from its bundle metadata.

use std::path::Path;
use std::process::Command;

/// The version of the application bundle at `path`, `None` when it has none.
pub(crate) fn read(path: &Path) -> Option<String> {
    let info = path.join("Contents").join("Info.plist");
    if !info.is_file() {
        return None;
    }
    let output = Command::new("/usr/bin/plutil")
        .args(["-extract", "CFBundleShortVersionString", "raw", "-o", "-"])
        .arg(&info)
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let version = String::from_utf8_lossy(&output.stdout).trim().to_string();
    (!version.is_empty()).then_some(version)
}

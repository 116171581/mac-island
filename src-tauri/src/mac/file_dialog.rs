//! The native save/open file picker, driven through AppleScript so it can be called
//! from any thread.

use std::process::Command;

/// The file kinds the configuration transfer reads and writes.
#[derive(Clone, Copy)]
pub(crate) enum FileType {
    Json,
    Zip,
}

fn escape(text: &str) -> String {
    text.replace('\\', "\\\\").replace('"', "\\\"")
}

/// Shows a save dialog when `save_name` is given and an open dialog otherwise.
pub(crate) fn choose(
    _owner: isize,
    save_name: Option<&str>,
    title: &str,
    file_type: FileType,
) -> Result<Option<String>, String> {
    let extension = match file_type {
        FileType::Json => "json",
        FileType::Zip => "zip",
    };
    let script = match save_name {
        Some(name) => format!(
            "set target to choose file name with prompt \"{}\" default name \"{}\"\nPOSIX path of target",
            escape(title),
            escape(name)
        ),
        None => format!(
            "set target to choose file with prompt \"{}\" of type {{\"{}\"}}\nPOSIX path of target",
            escape(title),
            extension
        ),
    };
    let output = Command::new("/usr/bin/osascript")
        .arg("-e")
        .arg(&script)
        .output()
        .map_err(|error| format!("无法打开文件选择器：{error}"))?;
    if !output.status.success() {
        return Ok(None);
    }
    let path = String::from_utf8_lossy(&output.stdout).trim().to_string();
    if path.is_empty() {
        return Ok(None);
    }
    Ok(Some(path))
}

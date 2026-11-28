//! The native folder picker, driven through AppleScript so it can be called from any
//! thread.

use std::process::Command;

fn escape(text: &str) -> String {
    text.replace('\\', "\\\\").replace('"', "\\\"")
}

/// Shows the folder picker; `None` when the user cancels.
pub(crate) fn pick_folder(_owner: isize, initial: &str, title: &str) -> Result<Option<String>, String> {
    let mut script = format!("choose folder with prompt \"{}\"", escape(title));
    if !initial.is_empty() {
        script.push_str(&format!(" default location POSIX file \"{}\"", escape(initial)));
    }
    let output = Command::new("/usr/bin/osascript")
        .arg("-e")
        .arg(&script)
        .arg("-e")
        .arg("POSIX path of result")
        .output()
        .map_err(|error| format!("无法打开文件夹选择器：{error}"))?;
    if !output.status.success() {
        return Ok(None);
    }
    let path = String::from_utf8_lossy(&output.stdout).trim().to_string();
    if path.is_empty() {
        return Ok(None);
    }
    Ok(Some(path.trim_end_matches('/').to_string()))
}

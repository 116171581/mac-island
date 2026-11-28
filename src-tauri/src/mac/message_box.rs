//! A system warning dialog, shown without blocking the caller.

use std::process::{Command, Stdio};

fn escape(text: &str) -> String {
    text.replace('\\', "\\\\").replace('"', "\\\"")
}

/// Shows a warning dialog with the app's name on it.
pub(crate) fn show_warning(title: &str, text: &str) {
    let script = format!(
        "display alert \"{}\" message \"{}\" as warning buttons {{\"OK\"}} default button \"OK\"",
        escape(title),
        escape(text)
    );
    let _ = Command::new("/usr/bin/osascript")
        .arg("-e")
        .arg(script)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
}

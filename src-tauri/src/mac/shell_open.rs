//! Opening a URL in the default browser without bringing anything to the front.

use std::process::Command;

/// Opens `url` in the background; `false` when the launcher could not be started.
pub(crate) fn open_url_without_ui(url: &str) -> bool {
    // `-g` keeps the browser behind the current app, like ShellExecute with SW_SHOWNOACTIVATE.
    Command::new("/usr/bin/open")
        .arg("-g")
        .arg(url)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .is_ok()
}

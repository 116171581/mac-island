//! Launch at login through a per-user `LaunchAgent`.
//!
//! macOS has no startup folder the user can untick; the supported place for a
//! locally built app is `~/Library/LaunchAgents/<label>.plist`, which `launchd`
//! reads at login. The plist starts the bundle's executable with `--autostart`
//! so a sign-in launch can be told from one by hand.

use std::{fs, path::PathBuf};

/// The LaunchAgent label; it is the app identifier, which must stay unchanged.
const LABEL: &str = "com.flyisland.app";

fn agent_path() -> Option<PathBuf> {
    let home = std::env::var_os("HOME").map(PathBuf::from)?;
    if home.as_os_str().is_empty() {
        return None;
    }
    Some(home.join("Library").join("LaunchAgents").join(format!("{LABEL}.plist")))
}

fn executable() -> Result<PathBuf, String> {
    std::env::current_exe().map_err(|error| format!("Failed to resolve current executable: {error}"))
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

fn plist(executable: &std::path::Path, arguments: &[&str]) -> String {
    let mut items = format!("        <string>{}</string>\n", escape(&executable.to_string_lossy()));
    for argument in arguments {
        items.push_str(&format!("        <string>{}</string>\n", escape(argument)));
    }
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>Label</key>
    <string>{LABEL}</string>
    <key>ProgramArguments</key>
    <array>
{items}    </array>
    <key>RunAtLoad</key>
    <true/>
    <key>LimitLoadToSessionType</key>
    <string>Aqua</string>
    <key>ProcessType</key>
    <string>Interactive</string>
</dict>
</plist>
"#
    )
}

/// The agent's contents, or `None` when launch at login is off.
pub(crate) fn read_entry() -> Option<String> {
    let text = fs::read_to_string(agent_path()?).ok()?;
    let executable = executable().ok()?;
    text.contains(&escape(&executable.to_string_lossy())).then_some(text)
}

/// Writes the agent that starts `executable` at login with `arguments`.
pub(crate) fn write_entry(executable: &std::path::Path, arguments: &[&str]) -> Result<(), String> {
    let path = agent_path().ok_or_else(|| "Failed to locate the home folder".to_string())?;
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|error| format!("Failed to create the LaunchAgents folder: {error}"))?;
    }
    // `launchd` picks the agent up at the next login; `bootstrap` is deliberately
    // left alone so toggling the switch cannot restart the running app.
    fs::write(&path, plist(executable, arguments))
        .map_err(|error| format!("Failed to write the launch agent: {error}"))
}

/// Removes the agent; `launchd` then no longer starts the app.
pub(crate) fn delete_entry() -> Result<(), String> {
    let Some(path) = agent_path() else {
        return Ok(());
    };
    match fs::remove_file(&path) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(format!("Failed to remove the launch agent: {error}")),
    }
}

/// macOS keeps no separate "disabled at login" marker for a LaunchAgent the app
/// wrote itself, so the settings page never warns.
pub(crate) fn entry_is_disabled() -> bool {
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_plist_names_the_label_and_the_executable() {
        let text = plist(std::path::Path::new("/Applications/Fly Island.app/Contents/MacOS/fly-island"), &["--autostart"]);
        assert!(text.contains("<string>com.flyisland.app</string>"));
        assert!(text.contains("<string>/Applications/Fly Island.app/Contents/MacOS/fly-island</string>"));
        assert!(text.contains("<string>--autostart</string>"));
        assert!(text.contains("<key>RunAtLoad</key>"));
    }

    #[test]
    fn paths_with_xml_characters_are_escaped() {
        let text = plist(std::path::Path::new("/Users/a&b/Fly<Island>.app"), &[]);
        assert!(text.contains("/Users/a&amp;b/Fly&lt;Island&gt;.app"));
    }
}

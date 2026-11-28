//! Launch at startup.
//!
//! The platform layer owns the entry itself: the current user's `Run` value on
//! Windows, a per-user LaunchAgent on macOS. Either way the app starts with
//! [`AUTOSTART_ARG`], so a launch at sign-in can be told from one by hand. At
//! sign-in the desktop and every other startup app compete for the machine, so
//! the island then shows without taking the focus and its background services
//! that watch other apps wait a little and start one after another
//! ([`hold_after_autostart`]).

use std::{sync::OnceLock, time::Instant};

// 延时启动（`hold_after_autostart`）和旧启动项的改写都只跑在 Windows 上。
#[cfg(windows)]
use std::{thread, time::Duration};

use crate::{legacy_migration, platform::autostart};

/// Passed by the startup entry; any other launch has no arguments.
const AUTOSTART_ARG: &str = "--autostart";

static LAUNCHED_AT: OnceLock<Instant> = OnceLock::new();

/// Notes when the process started; called first thing in `run()`.
pub(crate) fn note_launch() {
    let _ = LAUNCHED_AT.set(Instant::now());
}

/// Started by the startup entry at sign-in.
pub(crate) fn launched_at_startup() -> bool {
    static AT_STARTUP: OnceLock<bool> = OnceLock::new();
    *AT_STARTUP.get_or_init(|| std::env::args().skip(1).any(|arg| arg == AUTOSTART_ARG))
}

/// Whether this process was started by the system's startup entry.
#[tauri::command]
pub fn is_autostart_launch() -> bool {
    launched_at_startup()
}

/// On a launch at sign-in, blocks the calling background thread until `delay` after the
/// process started; at once otherwise. Each service passes its own delay so they start in turn.
/// 调用方全是 Windows 侧的后台服务（QQ / 微信 / 媒体插件），macOS 没有这些服务。
#[cfg(windows)]
pub(crate) fn hold_after_autostart(delay: Duration) {
    if !launched_at_startup() {
        return;
    }
    let elapsed = LAUNCHED_AT.get_or_init(Instant::now).elapsed();
    if let Some(left) = delay.checked_sub(elapsed) {
        thread::sleep(left);
    }
}

/// The `Run` command line an installation below the current one used; only the
/// Windows legacy migration reads it back.
#[cfg(windows)]
pub(crate) fn startup_value() -> Result<String, String> {
    let current_exe = std::env::current_exe()
        .map_err(|error| format!("Failed to resolve current executable: {error}"))?;
    Ok(format!("\"{}\" {AUTOSTART_ARG}", current_exe.display()))
}

/// The recorded startup entry, `None` when launch at startup is off.
fn read_value() -> Option<String> {
    autostart::read_entry()
        .or_else(|| legacy_migration::legacy_startup_value_present().then_some(String::new()))
}

/// Read-only status of the platform's own disable marker (Startup Apps on Windows).
#[tauri::command]
pub fn is_launch_at_startup_disabled() -> bool {
    read_value().is_some() && autostart::entry_is_disabled()
}

/// A `Run` value written before the argument existed is rewritten to the current form
/// (same name, same executable), a minute after start so it costs nothing at sign-in.
#[cfg(windows)]
pub(crate) fn upgrade_legacy_value() {
    thread::spawn(|| {
        thread::sleep(Duration::from_secs(60));
        if read_value().is_some_and(|value| !command_has_argument(&value, AUTOSTART_ARG)) {
            if let Err(error) = set_launch_at_startup(true) {
                eprintln!("failed to update the startup entry: {error}");
            }
        }
    });
}

/// macOS records the executable in the LaunchAgent itself, so there is nothing to rewrite.
#[cfg(not(windows))]
pub(crate) fn upgrade_legacy_value() {}

/// Finds an exact command-line argument while ignoring text inside a quoted executable path.
#[cfg(windows)]
fn command_has_argument(command_line: &str, expected: &str) -> bool {
    let mut quoted = false;
    let mut argument = String::new();
    for character in command_line.chars() {
        match character {
            '"' => quoted = !quoted,
            ' ' | '\t' if !quoted => {
                if argument == expected {
                    return true;
                }
                argument.clear();
            }
            character => argument.push(character),
        }
    }
    argument == expected
}

#[tauri::command]
pub fn get_launch_at_startup() -> Result<bool, String> {
    Ok(read_value().is_some())
}

#[tauri::command]
pub fn set_launch_at_startup(enabled: bool) -> Result<(), String> {
    if enabled {
        let result = current_executable().and_then(|executable| {
            autostart::write_entry(&executable, &[AUTOSTART_ARG])
        });
        if result.is_ok() {
            legacy_migration::delete_legacy_startup_value();
        }
        result
    } else {
        let result = autostart::delete_entry();
        legacy_migration::delete_legacy_startup_value();
        result
    }
}

fn current_executable() -> Result<std::path::PathBuf, String> {
    std::env::current_exe()
        .map_err(|error| format!("Failed to resolve current executable: {error}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[cfg(windows)]
    fn startup_argument_is_matched_outside_the_quoted_executable_path() {
        assert!(command_has_argument(
            r#""C:\Program Files\Fly Island.exe" --autostart"#,
            AUTOSTART_ARG
        ));
        assert!(!command_has_argument(
            r#""C:\Apps\--autostart\Fly Island.exe""#,
            AUTOSTART_ARG
        ));
        assert!(!command_has_argument(
            r#""C:\Apps\--autostart Folder\Fly Island.exe" --autostart-old"#,
            AUTOSTART_ARG
        ));
    }

    #[test]
    fn the_startup_argument_stays_the_same_on_every_platform() {
        assert_eq!(AUTOSTART_ARG, "--autostart");
    }

    #[test]
    fn a_manual_launch_is_not_a_sign_in_launch() {
        // The test binary is started by the test runner, never by the startup entry.
        assert!(!launched_at_startup());
    }
}

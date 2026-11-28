//! Launch at startup through the current user's `Run` key.
//!
//! The `Run` value (its name stays `Fly Island`) records the executable and
//! `--autostart`; Explorer's Startup Apps page can disable it, which the shell
//! stores as a separate binary value this module reads back.

use windows::Win32::System::Registry::HKEY_CURRENT_USER;

use super::registry;

/// The `Run` key under `HKEY_CURRENT_USER`.
const STARTUP_REGISTRY_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
/// The value name; it is part of the app's public contract.
const STARTUP_REGISTRY_VALUE: &str = "Fly Island";
const STARTUP_APPROVED_RUN_KEY: &str =
    r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run";

/// The command line the `Run` value holds, or `None` when launch at startup is off.
pub(crate) fn read_entry() -> Option<String> {
    registry::read_string(HKEY_CURRENT_USER, STARTUP_REGISTRY_KEY, STARTUP_REGISTRY_VALUE)
}

/// Writes the `Run` value that starts `executable` with `arguments`.
pub(crate) fn write_entry(executable: &std::path::Path, arguments: &[&str]) -> Result<(), String> {
    let command = command_line(executable, arguments);
    registry::write_string(HKEY_CURRENT_USER, STARTUP_REGISTRY_KEY, STARTUP_REGISTRY_VALUE, &command)
        .map_err(|error| format!("Failed to update startup registry: {error}"))
}

/// Removes the `Run` value.
pub(crate) fn delete_entry() -> Result<(), String> {
    registry::delete_value(HKEY_CURRENT_USER, STARTUP_REGISTRY_KEY, STARTUP_REGISTRY_VALUE)
        .map_err(|error| format!("Failed to update startup registry: {error}"))
}

/// Whether Startup Apps (Task Manager) has disabled the current entry.
pub(crate) fn entry_is_disabled() -> bool {
    registry::read_binary(HKEY_CURRENT_USER, STARTUP_APPROVED_RUN_KEY, STARTUP_REGISTRY_VALUE)
        .is_some_and(|value| startup_approved_is_disabled(&value))
}

/// Explorer marks a disabled `Run` entry with a DWORD state of 3 at the start of
/// its binary blob. Unknown or malformed values count as not disabled, so the UI
/// only warns on known state.
fn startup_approved_is_disabled(value: &[u8]) -> bool {
    value.len() >= 12 && value[..4] == [3, 0, 0, 0]
}

/// `"C:\path to\app.exe" --autostart`.
fn command_line(executable: &std::path::Path, arguments: &[&str]) -> String {
    let mut command = format!("\"{}\"", executable.display());
    for argument in arguments {
        command.push(' ');
        command.push_str(argument);
    }
    command
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn startup_approved_recognizes_only_the_disabled_dword() {
        assert!(startup_approved_is_disabled(&[3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]));
        assert!(!startup_approved_is_disabled(&[2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]));
        assert!(!startup_approved_is_disabled(&[3, 0, 0, 0]));
        assert!(!startup_approved_is_disabled(&[3, 0, 0]));
        assert!(!startup_approved_is_disabled(&[]));
    }

    #[test]
    fn the_command_line_quotes_paths_with_spaces_and_unicode() {
        assert_eq!(
            command_line(std::path::Path::new(r"C:\Program Files\小岛\Fly Island.exe"), &["--autostart"]),
            r#""C:\Program Files\小岛\Fly Island.exe" --autostart"#
        );
    }

    #[test]
    fn the_run_value_keeps_the_product_name() {
        assert_eq!(STARTUP_REGISTRY_VALUE, "Fly Island");
    }
}

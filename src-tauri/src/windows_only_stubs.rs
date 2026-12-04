//! Empty command lists for the Windows-only integrations.
//!
//! `lib.rs` collects every module's `tauri_commands!` into one `generate_handler!`.
//! The QQ / WeChat / DingTalk reminders and the NetEase media plugins are compiled on
//! Windows only, so on macOS their names resolve here and contribute no commands.

/// Contributes nothing and hands the collected list on unchanged.
macro_rules! empty_tauri_commands {
    ($next:ident [$($done:tt)*] $($rest:tt)*) => {
        $next!([$($done)*] $($rest)*)
    };
}
pub(crate) use empty_tauri_commands;

pub(crate) mod media_plugins {
    pub(crate) use super::empty_tauri_commands as tauri_commands;
}

pub(crate) mod office_im {
    pub(crate) use super::empty_tauri_commands as tauri_commands;
}

// Any-app notification capture reads Windows Toasts (win32/notification_access.rs); macOS keeps
// the chat reminders it already reads from Notification Center (notifications_mac).
pub(crate) mod notification_capture {
    pub(crate) use super::empty_tauri_commands as tauri_commands;
}

pub(crate) mod qq_notifications {
    pub(crate) use super::empty_tauri_commands as tauri_commands;
}

// macOS answers for QQ and WeChat itself (`notifications_mac`), so only the other targets fall
// back to an empty command list here.
#[cfg(not(target_os = "macos"))]
pub(crate) mod notifications_mac {
    pub(crate) use super::empty_tauri_commands as tauri_commands;
}

pub(crate) mod telegram_notifications {
    pub(crate) use super::empty_tauri_commands as tauri_commands;
}

pub(crate) mod wechat_reminders {
    pub(crate) use super::empty_tauri_commands as tauri_commands;
}

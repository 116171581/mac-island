//! The system's media session and audio endpoint behind the music page.
//!
//! Windows reads the SMTC sessions; macOS reads the system's own now-playing
//! session through MediaRemote. Both report the same [`state::MediaState`].

#[cfg(windows)]
mod audio;
#[cfg(target_os = "macos")]
#[path = "audio_mac.rs"]
mod audio;
#[cfg(windows)]
mod cover;
#[cfg(windows)]
#[path = "diagnostics.rs"]
mod diagnostics;
#[cfg(target_os = "macos")]
#[path = "diagnostics_mac.rs"]
mod diagnostics;
pub(crate) mod hotkeys;
mod state;
#[cfg(windows)]
mod service;
#[cfg(target_os = "macos")]
#[path = "service_mac.rs"]
mod service;
#[cfg(windows)]
mod session;
mod session_log;
mod timeline;
#[cfg(windows)]
mod watcher;
#[cfg(windows)]
mod worker;

pub(super) use state::{AudioLevel, MediaCommand, MediaState, PlayModeRejections};
// 会话列表与毫秒时钟是 Windows 的 SMTC 侧在用；macOS 的 MediaRemote 侧有自己的读取。
#[cfg(windows)]
pub(super) use state::MediaSessionInfo;
#[cfg(windows)]
pub(crate) use service::current_unix_millis;

#[tauri::command]
pub async fn get_media_diagnostics() -> Result<diagnostics::MediaDiagnostics, String> {
    tauri::async_runtime::spawn_blocking(diagnostics::get)
        .await.map_err(|error| format!("播放器诊断任务失败: {error}"))?
}

#[tauri::command]
pub async fn get_media_state(
    app: tauri::AppHandle,
    target: Option<String>,
) -> Result<MediaState, String> {
    // Reading the state is what keeps the Windows session event watcher alive.
    #[cfg(windows)]
    watcher::keep_alive(&app);
    #[cfg(not(windows))]
    let _ = &app;
    tauri::async_runtime::spawn_blocking(move || service::get_state(target))
        .await
        .map_err(|error| format!("Failed to join the media state task: {error}"))?
}

/// Points the macOS now-playing reader at the bridge the app bundled, and records which
/// route the music page will use: the bridged read is the one that works on macOS 15.4+.
#[cfg(target_os = "macos")]
pub(crate) fn prepare_media_remote(app: &tauri::AppHandle) {
    let bridged = crate::platform::media_remote::prepare(tauri::Manager::path(app).resource_dir().ok());
    crate::app_log::event(
        crate::app_log::Category::Media,
        "now_playing_route",
        &[("reason", if bridged { "perl_bridge" } else { "direct_framework" })],
    );
    // The music buttons are media keys, which the system only delivers from a trusted app.
    crate::app_log::event(
        crate::app_log::Category::Media,
        "media_keys",
        &[("reason", if crate::platform::input::is_trusted() { "trusted" } else { "missing" })],
    );
}

#[tauri::command]
pub async fn get_audio_level() -> Result<AudioLevel, String> {
    tauri::async_runtime::spawn_blocking(service::get_audio_level)
        .await
        .map_err(|error| format!("Failed to join the audio level task: {error}"))?
}

#[tauri::command]
pub async fn media_play_pause(target: Option<String>) -> Result<MediaState, String> {
    run_media_command(service::MediaCommand::PlayPause, target).await
}

#[tauri::command]
pub async fn media_next(target: Option<String>) -> Result<MediaState, String> {
    run_media_command(service::MediaCommand::Next, target).await
}

#[tauri::command]
pub async fn media_previous(target: Option<String>) -> Result<MediaState, String> {
    run_media_command(service::MediaCommand::Previous, target).await
}

#[tauri::command]
pub async fn media_toggle_shuffle(target: Option<String>) -> Result<MediaState, String> {
    run_media_command(service::MediaCommand::ToggleShuffle, target).await
}

#[tauri::command]
pub async fn media_cycle_repeat(target: Option<String>) -> Result<MediaState, String> {
    run_media_command(service::MediaCommand::CycleRepeat, target).await
}

#[tauri::command]
pub async fn media_set_play_mode(
    target: String,
    shuffle: Option<bool>,
    repeat: Option<String>,
) -> Result<PlayModeRejections, String> {
    tauri::async_runtime::spawn_blocking(move || service::set_play_mode(target, shuffle, repeat))
        .await
        .map_err(|error| format!("Failed to join the play mode task: {error}"))?
}

#[tauri::command]
pub async fn media_seek(
    position_ms: i64,
    target: Option<String>,
) -> Result<MediaState, String> {
    tauri::async_runtime::spawn_blocking(move || service::seek(position_ms, target))
        .await
        .map_err(|error| format!("Failed to join the media seek task: {error}"))?
}

#[tauri::command]
pub async fn media_set_volume(level: f32) -> Result<MediaState, String> {
    tauri::async_runtime::spawn_blocking(move || service::set_volume(level))
        .await
        .map_err(|error| format!("Failed to join the media volume task: {error}"))?
}

async fn run_media_command(
    command: service::MediaCommand,
    target: Option<String>,
) -> Result<MediaState, String> {
    tauri::async_runtime::spawn_blocking(move || service::run_command(command, target))
        .await
        .map_err(|error| format!("Failed to join the media command task: {error}"))?
}

/// This module's Tauri commands. `lib.rs` chains every module's list into one
/// `generate_handler!`, so adding a command only touches this file.
macro_rules! tauri_commands {
    ($next:ident [$($done:tt)*] $($rest:tt)*) => {
        $next!([$($done)*
            crate::media_control::get_media_state,
            crate::media_control::get_media_diagnostics,
            crate::media_control::hotkeys::set_media_shortcuts,
            crate::media_control::hotkeys::get_media_shortcut_errors,
            crate::media_control::get_audio_level,
            crate::media_control::media_play_pause,
            crate::media_control::media_next,
            crate::media_control::media_previous,
            crate::media_control::media_toggle_shuffle,
            crate::media_control::media_cycle_repeat,
            crate::media_control::media_set_play_mode,
            crate::media_control::media_seek,
            crate::media_control::media_set_volume,
        ] $($rest)*)
    };
}
pub(crate) use tauri_commands;

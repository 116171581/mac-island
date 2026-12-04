//! Media state and commands, each run on a COM-initialized media thread.

use std::{thread, time::Duration};
use crate::platform::types::{VIRTUAL_KEY, VK_MEDIA_NEXT_TRACK, VK_MEDIA_PLAY_PAUSE, VK_MEDIA_PREV_TRACK};

use super::audio::{read_system_audio_peak, set_master_volume, AUDIO_ACTIVE_THRESHOLD};
use super::session::*;
use super::timeline;

pub(super) use super::state::{AudioLevel, MediaCommand, MediaSessionInfo, MediaState};

pub(crate) fn get_state(target: Option<String>) -> Result<MediaState, String> {
    on_media_thread(move || {
        let state = read_media_state(target.as_deref())?;
        super::session_log::record(&state);
        Ok(state)
    })
}

pub(crate) fn get_audio_level() -> Result<AudioLevel, String> {
    on_media_thread(|| {
        let peak = read_system_audio_peak()?;
        Ok(AudioLevel {
            active: peak > AUDIO_ACTIVE_THRESHOLD,
            peak,
            updated_at: current_unix_millis(),
        })
    })
}

pub(crate) fn run_command(
    command: MediaCommand,
    target: Option<String>,
) -> Result<MediaState, String> {
    on_media_thread(move || {
        // When a source is explicitly selected, operate only on it: never fall
        // back to another session or to global media keys, which could control
        // an unexpected player.
        if let Some(id) = target.as_deref() {
            let manager = request_manager()?;
            let session = session_by_id(&manager, id)?
                .ok_or_else(|| "The selected media source is no longer available.".to_string())?;
            if run_session_command(&session, command)? {
                thread::sleep(Duration::from_millis(40));
                return read_media_state_from_manager(&manager, Some(id));
            }
            return Err("The selected media source did not accept the command.".to_string());
        }

        // No source specified: control the active session, then fall back to
        // global media keys.
        if let Ok(manager) = request_manager() {
            if let Ok(Some(session)) = target_session(&manager) {
                if run_session_command(&session, command).unwrap_or(false) {
                    thread::sleep(Duration::from_millis(40));
                    return read_media_state_from_manager(&manager, None);
                }
            }
        }

        if let Some(key_command) = command.as_media_key() {
            send_media_key(key_command);
            thread::sleep(Duration::from_millis(80));
        }
        read_media_state(None)
    })
}

/// A global shortcut only addresses an existing media session. In particular it must not
/// send a system media key when no session exists, which could launch a dormant player.
pub(super) fn run_shortcut(command: MediaCommand, target: Option<String>) -> Result<(), String> {
    on_media_thread(move || {
        let manager = request_manager()?;
        let session = match target.as_deref() {
            Some(id) => session_by_id(&manager, id)?,
            None => target_session(&manager)?,
        };
        if let Some(session) = session {
            let _ = run_session_command(&session, command)?;
        }
        Ok(())
    })
}

/// Windows implements the absolute play-mode change over SMTC (session.rs). The command
/// layer passes the repeat mode by name so both platforms share `media_set_play_mode`.
pub(crate) fn set_play_mode(
    target: String,
    shuffle: Option<bool>,
    repeat: Option<String>,
) -> Result<PlayModeRejections, String> {
    use windows::Media::MediaPlaybackAutoRepeatMode as RepeatMode;
    let repeat = match repeat.as_deref() {
        Some("none") => Some(RepeatMode::None),
        Some("list") => Some(RepeatMode::List),
        Some("track") => Some(RepeatMode::Track),
        None => None,
        Some(_) => return Err("Invalid repeat mode.".to_string()),
    };
    session::set_play_mode(target, shuffle, repeat)
}

pub(crate) fn seek(position_ms: i64, target: Option<String>) -> Result<MediaState, String> {
    on_media_thread(move || {
        let manager = request_manager()?;
        let session = match target.as_deref() {
            Some(id) => session_by_id(&manager, id)?
                .ok_or_else(|| "The selected media source is no longer available.".to_string())?,
            None => target_session(&manager)?
                .ok_or_else(|| "No media is currently playing.".to_string())?,
        };

        let can_seek = session
            .GetPlaybackInfo()
            .and_then(|info| info.Controls())
            .and_then(|controls| controls.IsPlaybackPositionEnabled())
            .unwrap_or(false);
        if !can_seek {
            return Err("This player does not allow seeking from outside.".to_string());
        }

        let timeline = session.GetTimelineProperties().ok();
        let start_ms = timeline
            .as_ref()
            .and_then(|timeline| timeline.StartTime().ok())
            .map(ticks_to_ms)
            .unwrap_or(0);
        let end_ms = timeline
            .as_ref()
            .and_then(|timeline| timeline.EndTime().ok())
            .map(ticks_to_ms)
            .unwrap_or(0);
        let elapsed_ms = if end_ms > start_ms {
            position_ms.clamp(0, end_ms - start_ms)
        } else {
            position_ms.max(0)
        };
        let ticks = (start_ms + elapsed_ms).saturating_mul(10_000);
        let operation = session
            .TryChangePlaybackPositionAsync(ticks)
            .map_err(|error| media_error("Failed to request the seek", error))?;
        if !pollster::block_on(operation).unwrap_or(false) {
            return Err("The media source did not accept the seek.".to_string());
        }
        // Players that push no new timeline after a seek would otherwise snap back to the old one.
        if let Some(id) = session_id(&session) {
            timeline::seeked(&id, elapsed_ms, current_unix_millis());
        }
        thread::sleep(Duration::from_millis(40));
        read_media_state_from_manager(&manager, target.as_deref())
    })
}

pub(crate) fn set_volume(level: f32) -> Result<MediaState, String> {
    on_media_thread(move || {
        set_master_volume(level)?;
        read_media_state(None)
    })
}

impl MediaCommand {
    pub(super) fn as_media_key(self) -> Option<VIRTUAL_KEY> {
        match self {
            MediaCommand::PlayPause => Some(VK_MEDIA_PLAY_PAUSE),
            MediaCommand::Next => Some(VK_MEDIA_NEXT_TRACK),
            MediaCommand::Previous => Some(VK_MEDIA_PREV_TRACK),
            MediaCommand::ToggleShuffle | MediaCommand::CycleRepeat => None,
        }
    }
}

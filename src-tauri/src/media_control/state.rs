//! What the music page reads, in the shape both platform services report.

use serde::Serialize;

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct MediaSessionInfo {
    pub(super) id: String,
    pub(super) label: String,
    pub(super) playing: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct MediaState {
    pub(super) available: bool,
    pub(super) audio_active: bool,
    pub(super) audio_peak: f32,
    pub(super) playback_status: &'static str,
    pub(super) title: Option<String>,
    pub(super) artist: Option<String>,
    pub(super) album: Option<String>,
    pub(super) thumbnail: Option<String>,
    /// A song id a player plugin gives (`NCM-<id>`, `QQ-<id>`); the lyrics use it to skip a search.
    pub(super) track_id: Option<String>,
    pub(super) position_ms: i64,
    pub(super) duration_ms: i64,
    pub(super) has_timeline: bool,
    pub(super) can_seek: bool,
    pub(super) can_next: bool,
    pub(super) can_previous: bool,
    pub(super) shuffle_active: Option<bool>,
    pub(super) can_shuffle: bool,
    pub(super) repeat_mode: &'static str,
    pub(super) can_repeat: bool,
    pub(super) volume: f32,
    pub(super) source_app: Option<String>,
    pub(super) active_session_id: Option<String>,
    pub(super) sessions: Vec<MediaSessionInfo>,
    pub(super) updated_at: i64,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct AudioLevel {
    pub(super) active: bool,
    pub(super) peak: f32,
    pub(super) updated_at: i64,
}

/// What a play-mode change could not apply (the requested field had no effect), in the shape
/// the music page reads. Field names follow `media_set_play_mode`, which the Windows build
/// implements over SMTC and macOS over MediaRemote's advance commands.
#[derive(Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PlayModeRejections {
    pub(super) shuffle_rejected: bool,
    pub(super) repeat_rejected: bool,
}

#[derive(Clone, Copy)]
pub(crate) enum MediaCommand {
    PlayPause,
    Next,
    Previous,
    ToggleShuffle,
    CycleRepeat,
}

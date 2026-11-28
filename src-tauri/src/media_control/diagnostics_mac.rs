//! What the compatibility panel reports on macOS: which application owns the
//! system's now-playing session and whether it publishes a timeline.

use std::path::Path;

use serde::Serialize;

use crate::platform::{self, media_remote};

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct MediaDiagnostics {
    players: Vec<PlayerDiagnostic>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct PlayerDiagnostic {
    source_app_id: String,
    label: String,
    has_session: bool,
    has_timeline: bool,
    has_plugin_track_id: bool,
    exe_path: Option<String>,
    directory: Option<String>,
    version: Option<String>,
    status: &'static str,
    netease_plugin_state: Option<&'static str>,
}

pub(super) fn get() -> Result<MediaDiagnostics, String> {
    let Some(session) = media_remote::now_playing()? else {
        return Ok(MediaDiagnostics { players: Vec::new() });
    };
    let id = session
        .bundle_id
        .clone()
        .or_else(|| session.app_name.clone())
        .unwrap_or_else(|| "com.apple.nowplaying".to_string());
    let label = session
        .app_name
        .clone()
        .unwrap_or_else(|| id.clone());
    let path = u32::try_from(session.pid)
        .ok()
        .and_then(platform::process::image_path);
    let directory = path
        .as_deref()
        .and_then(|path| Path::new(path).parent())
        .and_then(Path::to_str)
        .map(str::to_string);
    let version = path
        .as_deref()
        .and_then(|path| platform::file_version::read(Path::new(path)));
    Ok(MediaDiagnostics {
        players: vec![PlayerDiagnostic {
            source_app_id: id,
            label,
            has_session: true,
            has_timeline: session.duration_ms > 0,
            has_plugin_track_id: false,
            exe_path: path,
            directory,
            version,
            status: if session.duration_ms > 0 { "ok" } else { "noTimeline" },
            netease_plugin_state: None,
        }],
    })
}

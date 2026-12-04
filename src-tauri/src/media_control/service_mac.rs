//! Media state and commands for macOS: the system's now-playing session first,
//! AppleScript for Music and Spotify when the framework refuses a command.

use std::{thread, time::Duration};

use super::audio::{read_master_volume, read_system_audio_peak, AUDIO_ACTIVE_THRESHOLD};
pub(super) use super::state::{AudioLevel, MediaCommand, MediaSessionInfo, MediaState, PlayModeRejections};
use super::timeline::{self, TimelineSample};
use crate::platform::media_remote::{
    self, NowPlaying, COMMAND_ADVANCE_REPEAT, COMMAND_ADVANCE_SHUFFLE, COMMAND_NEXT_TRACK,
    COMMAND_PREVIOUS_TRACK, COMMAND_TOGGLE_PLAY_PAUSE,
};

/// How long the player is given to act before the state is read again.
const COMMAND_SETTLE: Duration = Duration::from_millis(140);

/// The player AppleScript can talk to directly when MediaRemote will not.
const SCRIPTED_APPS: &[(&str, &str)] = &[("com.apple.Music", "Music"), ("com.spotify.client", "Spotify")];

pub(crate) fn current_unix_millis() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_millis() as i64)
        .unwrap_or_default()
}

/// The id the page uses for one session: its bundle identifier, else its name.
fn session_id(session: &NowPlaying) -> String {
    session
        .bundle_id
        .clone()
        .filter(|id| !id.trim().is_empty())
        .or_else(|| session.app_name.clone().filter(|name| !name.trim().is_empty()))
        .unwrap_or_else(|| "com.apple.nowplaying".to_string())
}

fn label(session: &NowPlaying) -> String {
    session
        .app_name
        .clone()
        .filter(|name| !name.trim().is_empty())
        .unwrap_or_else(|| "Now Playing".to_string())
}

fn thumb_of(session: &NowPlaying) -> Option<String> {
    use base64::Engine;
    let artwork = session.artwork.as_ref().filter(|bytes| !bytes.is_empty())?;
    let mime = session
        .artwork_mime
        .clone()
        .filter(|mime| mime.starts_with("image/"))
        .unwrap_or_else(|| "image/jpeg".to_string());
    let encoded = base64::engine::general_purpose::STANDARD.encode(artwork);
    Some(format!("data:{mime};base64,{encoded}"))
}

fn repeat_mode(value: Option<i32>) -> &'static str {
    match value {
        Some(0) => "none",
        Some(1) => "track",
        Some(2) => "list",
        Some(_) => "unknown",
        None => "unknown",
    }
}

fn unavailable(volume: f32, peak: f32) -> MediaState {
    MediaState {
        available: false,
        audio_active: peak > AUDIO_ACTIVE_THRESHOLD,
        audio_peak: peak,
        playback_status: "unavailable",
        title: None,
        artist: None,
        album: None,
        thumbnail: None,
        track_id: None,
        position_ms: 0,
        duration_ms: 0,
        has_timeline: false,
        can_seek: false,
        can_next: false,
        can_previous: false,
        shuffle_active: None,
        can_shuffle: false,
        repeat_mode: "unknown",
        can_repeat: false,
        volume,
        source_app: None,
        active_session_id: None,
        sessions: Vec::new(),
        updated_at: current_unix_millis(),
    }
}

fn read_state(target: Option<&str>) -> Result<MediaState, String> {
    let volume = read_master_volume().unwrap_or(0.0);
    let peak = read_system_audio_peak().unwrap_or(0.0);
    let session = match media_remote::now_playing() {
        Ok(None) => return Ok(unavailable(volume, peak)),
        Ok(Some(session)) => session,
        Err(error) => return Err(error),
    };
    let id = session_id(&session);
    if target.is_some_and(|target| target != id) {
        return Err("The selected media source is no longer available.".to_string());
    }
    let now = current_unix_millis();
    let (position_ms, duration_ms) = timeline::observe(
        &id,
        TimelineSample {
            start_ms: 0,
            end_ms: session.duration_ms,
            position_ms: session.elapsed_ms,
            // MediaRemote keeps the elapsed time current; the read itself is the sample.
            updated_ms: None,
        },
        session.playing,
        1.0,
        now,
    );
    let playing = session.playing;
    Ok(MediaState {
        available: true,
        audio_active: playing && peak > AUDIO_ACTIVE_THRESHOLD,
        audio_peak: peak,
        playback_status: if playing { "playing" } else { "paused" },
        title: session.title.clone(),
        artist: session.artist.clone(),
        album: session.album.clone(),
        thumbnail: thumb_of(&session),
        track_id: None,
        position_ms,
        duration_ms,
        has_timeline: duration_ms > 0,
        can_seek: duration_ms > 0,
        can_next: true,
        can_previous: true,
        shuffle_active: session.shuffle.map(|mode| mode != 0),
        can_shuffle: session.shuffle.is_some(),
        repeat_mode: repeat_mode(session.repeat),
        can_repeat: session.repeat.is_some(),
        volume,
        source_app: session.app_name.clone(),
        active_session_id: Some(id.clone()),
        sessions: vec![MediaSessionInfo { id, label: label(&session), playing }],
        updated_at: now,
    })
}

pub(crate) fn get_state(target: Option<String>) -> Result<MediaState, String> {
    let state = read_state(target.as_deref())?;
    super::session_log::record(&state);
    Ok(state)
}

pub(crate) fn get_audio_level() -> Result<AudioLevel, String> {
    let peak = read_system_audio_peak()?;
    Ok(AudioLevel {
        active: peak > AUDIO_ACTIVE_THRESHOLD,
        peak,
        updated_at: current_unix_millis(),
    })
}

/// The library command behind one of the island's own buttons.
fn send(command: MediaCommand) -> bool {
    media_remote::send(command_code(command))
}

/// The framework's own number for one of the island's buttons.
fn command_code(command: MediaCommand) -> u32 {
    match command {
        MediaCommand::PlayPause => COMMAND_TOGGLE_PLAY_PAUSE,
        MediaCommand::Next => COMMAND_NEXT_TRACK,
        MediaCommand::Previous => COMMAND_PREVIOUS_TRACK,
        MediaCommand::ToggleShuffle => COMMAND_ADVANCE_SHUFFLE,
        MediaCommand::CycleRepeat => COMMAND_ADVANCE_REPEAT,
    }
}

/// Music and Spotify accept AppleScript when the framework refuses the command.
fn run_applescript(command: MediaCommand, bundle_id: Option<&str>) -> bool {
    let Some((_, app)) = SCRIPTED_APPS
        .iter()
        .find(|(id, _)| bundle_id.is_some_and(|bundle| bundle == *id))
    else {
        return false;
    };
    let verb = match command {
        MediaCommand::PlayPause => "playpause",
        MediaCommand::Next => "next track",
        MediaCommand::Previous => "previous track",
        MediaCommand::ToggleShuffle | MediaCommand::CycleRepeat => return false,
    };
    std::process::Command::new("/usr/bin/osascript")
        .args(["-e", &format!("tell application \"{app}\" to {verb}")])
        .output()
        .is_ok_and(|output| output.status.success())
}

fn send_with_fallback(command: MediaCommand, bundle_id: Option<&str>) -> bool {
    if send(command) {
        return true;
    }
    run_applescript(command, bundle_id)
}

/// Sends one button through the route that actually reaches the player.
///
/// The media key goes first because the system routes it to whatever is playing, which is
/// what a player ignoring commands from other apps still hears. When the state shows nothing
/// happened, the framework and AppleScript get their turn.
fn dispatch(command: MediaCommand, bundle_id: Option<&str>, target: Option<&str>, before: &MediaState) -> bool {
    if media_remote::send_media_key(command_code(command)) {
        // The system drops that key without the Accessibility switch, so the user is asked
        // for it while they are looking at the button they just pressed.
        ask_for_media_keys();
        if moved(command, before, target) {
            return true;
        }
    }
    if !send_with_fallback(command, bundle_id) {
        return false;
    }
    thread::sleep(COMMAND_SETTLE);
    true
}

/// Asks for the Accessibility switch once per launch; the media keys need it.
fn ask_for_media_keys() {
    use std::sync::atomic::{AtomicBool, Ordering};

    static ASKED: AtomicBool = AtomicBool::new(false);
    if crate::platform::input::is_trusted() || ASKED.swap(true, Ordering::Relaxed) {
        return;
    }
    crate::platform::input::request_trust();
    crate::app_log::event(crate::app_log::Category::Media, "media_keys", &[("reason", "prompted")]);
}

/// Reads the state once more, answering whether the player acted on the command.
fn moved(command: MediaCommand, before: &MediaState, target: Option<&str>) -> bool {
    thread::sleep(COMMAND_SETTLE);
    matches!(read_state(target), Ok(after) if changed(command, before, &after))
}

/// What a command looks like in the state it changes.
fn changed(command: MediaCommand, before: &MediaState, after: &MediaState) -> bool {
    match command {
        MediaCommand::PlayPause => before.playback_status != after.playback_status,
        // A repeat-one player keeps the title, but every player restarts the timeline.
        MediaCommand::Next | MediaCommand::Previous => {
            before.title != after.title || before.position_ms > after.position_ms + 1_000
        }
        MediaCommand::ToggleShuffle => before.shuffle_active != after.shuffle_active,
        MediaCommand::CycleRepeat => before.repeat_mode != after.repeat_mode,
    }
}

fn current_bundle_id() -> Option<String> {
    media_remote::now_playing().ok().flatten().and_then(|session| session.bundle_id)
}

pub(crate) fn run_command(command: MediaCommand, target: Option<String>) -> Result<MediaState, String> {
    let state = read_state(target.as_deref())?;
    if !state.available {
        return Err("No media is currently playing.".to_string());
    }
    let bundle = current_bundle_id();
    if !dispatch(command, bundle.as_deref(), target.as_deref(), &state) {
        return Err("The media source did not accept the command.".to_string());
    }
    read_state(target.as_deref())
}

/// Applies the play mode the music page's menu asked for. MediaRemote only offers the
/// "advance" commands for shuffle and repeat, so the state is read back and advanced until it
/// matches (at most three times); a field that never matches is reported as rejected.
pub(crate) fn set_play_mode(
    target: String,
    shuffle: Option<bool>,
    repeat: Option<String>,
) -> Result<PlayModeRejections, String> {
    let target = Some(target);
    let before = read_state(target.as_deref())?;
    if !before.available {
        return Err("No media is currently playing.".to_string());
    }
    let repeat = match repeat.as_deref() {
        None => None,
        Some("none") => Some("none"),
        Some("list") => Some("list"),
        Some("track") => Some("track"),
        Some(_) => return Err("Invalid repeat mode.".to_string()),
    };
    let mut rejections = PlayModeRejections::default();
    let mut state = before;
    if let Some(desired) = shuffle {
        let mut applied = state.shuffle_active == Some(desired);
        for _ in 0..3 {
            if applied {
                break;
            }
            if !state.can_shuffle {
                break;
            }
            let bundle = current_bundle_id();
            if !dispatch(MediaCommand::ToggleShuffle, bundle.as_deref(), target.as_deref(), &state) {
                break;
            }
            state = read_state(target.as_deref())?;
            applied = state.shuffle_active == Some(desired);
        }
        rejections.shuffle_rejected = !applied;
    }
    if let Some(desired) = repeat {
        let mut applied = state.repeat_mode == desired;
        for _ in 0..3 {
            if applied {
                break;
            }
            if !state.can_repeat {
                break;
            }
            let bundle = current_bundle_id();
            if !dispatch(MediaCommand::CycleRepeat, bundle.as_deref(), target.as_deref(), &state) {
                break;
            }
            state = read_state(target.as_deref())?;
            applied = state.repeat_mode == desired;
        }
        rejections.repeat_rejected = !applied;
    }
    Ok(rejections)
}

/// A global shortcut only addresses an existing media session, and does nothing
/// when none is playing (which could otherwise start a dormant player).
pub(super) fn run_shortcut(command: MediaCommand, target: Option<String>) -> Result<(), String> {
    let state = read_state(target.as_deref())?;
    if !state.available {
        return Ok(());
    }
    let bundle = current_bundle_id();
    let _ = dispatch(command, bundle.as_deref(), target.as_deref(), &state);
    Ok(())
}

pub(crate) fn seek(position_ms: i64, target: Option<String>) -> Result<MediaState, String> {
    let state = read_state(target.as_deref())?;
    if !state.available {
        return Err("No media is currently playing.".to_string());
    }
    if !state.can_seek {
        return Err("This player does not allow seeking from outside.".to_string());
    }
    let elapsed = if state.duration_ms > 0 {
        position_ms.clamp(0, state.duration_ms)
    } else {
        position_ms.max(0)
    };
    if !media_remote::set_elapsed(elapsed as f64 / 1000.0) {
        let bundle = current_bundle_id();
        if !seek_applescript(elapsed, bundle.as_deref()) {
            return Err("The media source did not accept the seek.".to_string());
        }
    }
    // Players that push no new timeline after a seek would otherwise snap back.
    if let Some(id) = state.active_session_id.as_deref() {
        timeline::seeked(id, elapsed, current_unix_millis());
    }
    thread::sleep(COMMAND_SETTLE);
    read_state(target.as_deref())
}

/// Music and Spotify take the position in seconds through AppleScript.
fn seek_applescript(position_ms: i64, bundle_id: Option<&str>) -> bool {
    let Some((_, app)) = SCRIPTED_APPS
        .iter()
        .find(|(id, _)| bundle_id.is_some_and(|bundle| bundle == *id))
    else {
        return false;
    };
    let script = format!("tell application \"{app}\" to set player position to {}", position_ms as f64 / 1000.0);
    std::process::Command::new("/usr/bin/osascript")
        .args(["-e", &script])
        .output()
        .is_ok_and(|output| output.status.success())
}

pub(crate) fn set_volume(level: f32) -> Result<MediaState, String> {
    super::audio::set_master_volume(level)?;
    read_state(None)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn repeat_modes_map_onto_the_page() {
        assert_eq!(repeat_mode(Some(0)), "none");
        assert_eq!(repeat_mode(Some(1)), "track");
        assert_eq!(repeat_mode(Some(2)), "list");
        assert_eq!(repeat_mode(Some(9)), "unknown");
        assert_eq!(repeat_mode(None), "unknown");
    }

    #[test]
    fn a_session_without_a_bundle_id_falls_back_to_its_name() {
        let session = NowPlaying { app_name: Some("Podcasts".into()), ..NowPlaying::default() };
        assert_eq!(session_id(&session), "Podcasts");
        assert_eq!(label(&session), "Podcasts");
        assert_eq!(session_id(&NowPlaying::default()), "com.apple.nowplaying");
    }

    #[test]
    fn an_empty_artwork_is_not_a_thumbnail() {
        let session = NowPlaying { artwork: Some(Vec::new()), ..NowPlaying::default() };
        assert_eq!(thumb_of(&session), None);
    }

    fn state(playback: &'static str, title: &str, position_ms: i64) -> MediaState {
        MediaState {
            available: true,
            audio_active: false,
            audio_peak: 0.0,
            playback_status: playback,
            title: Some(title.to_string()),
            artist: None,
            album: None,
            thumbnail: None,
            track_id: None,
            position_ms,
            duration_ms: 0,
            has_timeline: false,
            can_seek: false,
            can_next: true,
            can_previous: true,
            shuffle_active: None,
            can_shuffle: false,
            repeat_mode: "unknown",
            can_repeat: false,
            volume: 0.0,
            source_app: None,
            active_session_id: None,
            sessions: Vec::new(),
            updated_at: 0,
        }
    }

    #[test]
    fn a_command_only_reports_back_when_the_state_moved() {
        let paused = state("paused", "绿色", 4_000);
        assert!(changed(MediaCommand::PlayPause, &paused, &state("playing", "绿色", 4_200)));
        assert!(!changed(MediaCommand::PlayPause, &paused, &state("paused", "绿色", 6_000)));
        // The next track restarts the timeline; a repeat-one player keeps the same title.
        assert!(changed(MediaCommand::Next, &paused, &state("paused", "绿色", 0)));
        assert!(changed(MediaCommand::Next, &paused, &state("paused", "晚安", 4_100)));
        assert!(!changed(MediaCommand::Next, &paused, &state("paused", "绿色", 4_600)));

        let off = state("playing", "绿色", 4_000);
        let mut shuffled = state("playing", "绿色", 4_000);
        shuffled.shuffle_active = Some(true);
        assert!(changed(MediaCommand::ToggleShuffle, &off, &shuffled));
        assert!(!changed(MediaCommand::ToggleShuffle, &off, &off));

        let mut repeating = state("playing", "绿色", 4_000);
        repeating.repeat_mode = "track";
        assert!(changed(MediaCommand::CycleRepeat, &off, &repeating));
        assert!(!changed(MediaCommand::CycleRepeat, &off, &off));
    }
}

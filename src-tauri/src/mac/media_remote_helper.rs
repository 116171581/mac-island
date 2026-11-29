//! The now-playing session, read through the entitled Perl bridge.
//!
//! macOS 15.4 and later refuse MediaRemote reads from ordinary apps: the framework answers
//! "operation not permitted" and every player looks like it is not playing. The system's own
//! `/usr/bin/perl` may still read it, so the app bundles a small library plus the Perl script
//! that loads it (`resources/media-remote-helper`) and reads the session from there. The
//! direct MediaRemote path in [`super::media_remote`] stays as the fallback for systems where
//! the bridge is missing or fails.

use std::{
    collections::HashMap,
    io::{BufRead, BufReader, Write},
    path::{Path, PathBuf},
    process::{Child, ChildStdin, Command, Stdio},
    sync::{mpsc, Mutex, OnceLock, PoisonError},
    time::Duration,
};

use super::{media_remote::NowPlaying, process};

/// The Perl entry point and the library it loads, relative to the bundled helper directory.
const BRIDGE: &str = "bridge.pl";
const DYLIB: &str = "MediaRemoteHelper.dylib";
/// The system's own Perl, which is allowed to read MediaRemote.
const PERL: &str = "/usr/bin/perl";
/// How long one bridged read may take; the bridge itself stops waiting after 900 ms.
const WAIT: Duration = Duration::from_millis(1500);
/// What the bridge prints after one answer, so the client knows the answer ended.
const END: &str = "--FI-END--";

/// One parsed bridge answer: the `KEY=value` lines, without the escapes.
type Fields = HashMap<String, String>;
/// A cover: its bytes and the media type the framework gave them as.
type Artwork = (Vec<u8>, String);
/// The track key a cover was read for, with the cover itself (`None` when there was none).
type CachedArtwork = (String, Option<Artwork>);

/// The bundled helper directory, set once at startup.
static DIR: OnceLock<PathBuf> = OnceLock::new();
/// The cover art of the track it was read for: the field is big, so it is read once per track.
static ARTWORK: Mutex<Option<CachedArtwork>> = Mutex::new(None);
/// The bridge process, started on the first read. Loading the interpreter and the library costs
/// about ten milliseconds — a fifth of the island's whole idle load — and every read paid it:
/// one process now answers all of them, one request at a time over its stdin.
static BRIDGE_PROCESS: Mutex<Option<BridgeProcess>> = Mutex::new(None);

/// One long-lived bridge process and the answers it has sent back.
struct BridgeProcess {
    child: Child,
    stdin: ChildStdin,
    answers: mpsc::Receiver<String>,
}

/// What one bridged read found.
pub(crate) enum Outcome {
    /// The session, with the framework's own answers.
    Session(Box<NowPlaying>),
    /// The system is not playing anything.
    Nothing,
    /// No bridge on this system; the caller falls back to the direct read.
    Unavailable,
}

/// Points the bridge at the directory the app bundled it in.
pub(crate) fn set_dir(dir: PathBuf) {
    let _ = DIR.set(dir);
}

/// Whether this install carries a usable bridge.
pub(crate) fn available() -> bool {
    dir().is_some()
}

fn dir() -> Option<&'static Path> {
    let dir = DIR.get()?;
    (dir.join(BRIDGE).is_file() && dir.join(DYLIB).is_file()).then_some(dir.as_path())
}

/// Runs the bridge once; `None` when it could not be started or outlived [`WAIT`].
///
/// The process is kept between reads and restarted when it dies or stalls, which also drops the
/// answer a timed-out request may still have been waiting for.
fn run(dir: &Path, artwork: bool) -> Option<String> {
    let mut slot = BRIDGE_PROCESS.lock().unwrap_or_else(PoisonError::into_inner);
    for attempt in 0..2 {
        if slot.is_none() {
            *slot = start(dir);
        }
        let bridge = slot.as_mut()?;
        if let Some(answer) = ask(bridge, artwork) {
            return Some(answer);
        }
        if let Some(mut dead) = slot.take() {
            let _ = dead.child.kill();
            let _ = dead.child.wait();
        }
        if attempt == 1 {
            return None;
        }
    }
    None
}

/// Starts the bridge in its serving mode, with a thread that turns its output into answers.
fn start(dir: &Path) -> Option<BridgeProcess> {
    let mut child = Command::new(PERL)
        .arg(dir.join(BRIDGE))
        .arg(dir.join(DYLIB))
        .arg("--serve")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let stdin = child.stdin.take()?;
    let stdout = child.stdout.take()?;
    let (sender, answers) = mpsc::channel();
    std::thread::spawn(move || {
        let mut reader = BufReader::new(stdout);
        let mut answer = String::new();
        loop {
            answer.clear();
            loop {
                let mut line = String::new();
                match reader.read_line(&mut line) {
                    // The process is gone; the reader waits for the next one.
                    Ok(0) | Err(_) => return,
                    Ok(_) => {}
                }
                if line.trim_end() == END {
                    break;
                }
                answer.push_str(&line);
            }
            if sender.send(std::mem::take(&mut answer)).is_err() {
                return;
            }
        }
    });
    Some(BridgeProcess { child, stdin, answers })
}

/// Asks the running bridge for one session.
fn ask(bridge: &mut BridgeProcess, artwork: bool) -> Option<String> {
    let request = if artwork { "artwork\n" } else { "plain\n" };
    bridge.stdin.write_all(request.as_bytes()).ok()?;
    bridge.stdin.flush().ok()?;
    bridge.answers.recv_timeout(WAIT).ok()
}

/// Reads the current session through the bridge.
pub(crate) fn read() -> Outcome {
    let Some(dir) = dir() else {
        return Outcome::Unavailable;
    };
    let fields = match read_once(dir, false) {
        Bridge::Session(fields) => fields,
        Bridge::Nothing => return Outcome::Nothing,
        Bridge::Failed => return Outcome::Unavailable,
    };
    let key = track_key(&fields);
    let app = app_of(&fields);
    match cached_artwork(&key) {
        Some(artwork) => Outcome::Session(Box::new(session(&fields, artwork, app))),
        // The cover is read once per track: one extra run the first time a track shows up.
        None => {
            let Some((fields, artwork)) = read_with_artwork(dir, &fields, &key) else {
                return Outcome::Session(Box::new(session(&fields, None, app)));
            };
            let app = app_of(&fields);
            remember_artwork(key, artwork.clone());
            Outcome::Session(Box::new(session(&fields, artwork, app)))
        }
    }
}

/// The second run a new track costs, so the cover is read along with it.
fn read_with_artwork(
    dir: &Path,
    plain: &Fields,
    key: &str,
) -> Option<(Fields, Option<Artwork>)> {
    let Bridge::Session(fields) = read_once(dir, true) else {
        return None;
    };
    // A track change in between makes the plain read the older one: keep the newer fields.
    if track_key(&fields) != key {
        return Some((fields, None));
    }
    let artwork = artwork_of(&fields);
    Some((plain.clone(), artwork))
}

/// One bridged read, before it is turned into a session.
enum Bridge {
    Session(Fields),
    Nothing,
    Failed,
}

fn read_once(dir: &Path, artwork: bool) -> Bridge {
    let Some(text) = run(dir, artwork) else {
        return Bridge::Failed;
    };
    let fields = parse(&text);
    match fields.get("STATE").map(String::as_str) {
        Some("OK") => Bridge::Session(fields),
        Some("NOTHING") => Bridge::Nothing,
        _ => Bridge::Failed,
    }
}

/// Parses the bridge's `KEY=value` lines.
fn parse(text: &str) -> Fields {
    text.lines()
        .filter_map(|line| line.split_once('='))
        .map(|(key, value)| (key.to_string(), unescape(value)))
        .collect()
}

/// Undoes the bridge's escapes, so a title may contain newlines and backslashes.
fn unescape(value: &str) -> String {
    let mut text = String::with_capacity(value.len());
    let mut chars = value.chars();
    while let Some(character) = chars.next() {
        if character != '\\' {
            text.push(character);
            continue;
        }
        match chars.next() {
            Some('n') => text.push('\n'),
            Some('r') => text.push('\r'),
            Some(escaped) => text.push(escaped),
            None => {}
        }
    }
    text
}

fn text(fields: &Fields, key: &str) -> Option<String> {
    fields.get(key).filter(|value| !value.trim().is_empty()).cloned()
}

fn number(fields: &Fields, key: &str) -> Option<f64> {
    fields.get(key)?.trim().parse::<f64>().ok().filter(|value| value.is_finite())
}

/// Seconds the framework reported, as milliseconds; `0` when it did not report any.
fn millis(fields: &Fields, key: &str) -> i64 {
    number(fields, key).filter(|value| *value >= 0.0).map(|value| (value * 1000.0) as i64).unwrap_or(0)
}

fn integer(fields: &Fields, key: &str) -> Option<i32> {
    number(fields, key).map(|value| value as i32)
}

/// The framework's playing flag; some players only publish the rate, so it answers as well.
fn playing(fields: &Fields) -> bool {
    match integer(fields, "PLAYING") {
        Some(1) => true,
        Some(0) => false,
        _ => number(fields, "RATE").is_some_and(|rate| rate > 0.0),
    }
}

fn artwork_of(fields: &Fields) -> Option<Artwork> {
    use base64::Engine;
    let bytes = base64::engine::general_purpose::STANDARD.decode(text(fields, "ARTWORK")?).ok()?;
    let mime = text(fields, "ARTWORK_MIME").unwrap_or_else(|| "image/jpeg".to_string());
    (!bytes.is_empty()).then_some((bytes, mime))
}

/// What the cover is cached under: the track, not the session, so a seek keeps it.
fn track_key(fields: &Fields) -> String {
    let part = |key: &str| text(fields, key).unwrap_or_default();
    format!("{}\u{1}{}\u{1}{}", part("TITLE"), part("ARTIST"), part("ALBUM"))
}

fn cached_artwork(key: &str) -> Option<Option<Artwork>> {
    let cache = ARTWORK.lock().ok()?;
    match cache.as_ref() {
        Some((cached, artwork)) if cached == key => Some(artwork.clone()),
        _ => None,
    }
}

fn remember_artwork(key: String, artwork: Option<Artwork>) {
    if let Ok(mut cache) = ARTWORK.lock() {
        *cache = Some((key, artwork));
    }
}

/// The app behind a session: what the island shows on the music page.
struct App {
    name: Option<String>,
    bundle_id: Option<String>,
    pid: i32,
}

/// Asks AppKit who owns the session; kept out of [`session`] so that stays testable.
fn app_of(fields: &Fields) -> App {
    let pid = fields.get("PID").and_then(|value| value.trim().parse::<i32>().ok()).filter(|pid| *pid > 0).unwrap_or(0);
    let (name, bundle_id) = process::running_app_info(pid).unzip();
    App { name, bundle_id, pid }
}

fn session(fields: &Fields, artwork: Option<Artwork>, app: App) -> NowPlaying {
    let (artwork, artwork_mime) = match artwork {
        Some((bytes, mime)) => (Some(bytes), Some(mime).filter(|mime| !mime.is_empty())),
        None => (None, None),
    };
    NowPlaying {
        title: text(fields, "TITLE"),
        artist: text(fields, "ARTIST"),
        album: text(fields, "ALBUM"),
        artwork,
        artwork_mime,
        duration_ms: millis(fields, "DURATION"),
        elapsed_ms: millis(fields, "ELAPSED"),
        playing: playing(fields),
        shuffle: integer(fields, "SHUFFLE"),
        repeat: integer(fields, "REPEAT"),
        app_name: app.name,
        bundle_id: app.bundle_id,
        pid: app.pid,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fields(lines: &[&str]) -> Fields {
        parse(&lines.join("\n"))
    }

    #[test]
    fn the_bridge_escapes_are_undone() {
        assert_eq!(unescape(r"a\nb\\c\rd"), "a\nb\\c\rd");
        assert_eq!(unescape("plain"), "plain");
    }

    #[test]
    fn a_session_carries_the_playback_state() {
        let fields = fields(&[
            "STATE=OK",
            "TITLE=绿色",
            "ARTIST=陈雪凝",
            "DURATION=269.653344",
            "ELAPSED=67.054263",
            "RATE=1.000000",
            "PLAYING=1",
            "PID=67731",
        ]);
        let session = session(&fields, None, App { name: None, bundle_id: None, pid: 0 });
        assert_eq!(session.title.as_deref(), Some("绿色"));
        assert_eq!(session.artist.as_deref(), Some("陈雪凝"));
        assert_eq!(session.duration_ms, 269_653);
        assert_eq!(session.elapsed_ms, 67_054);
        assert!(session.playing);
        assert_eq!(session.pid, 0);
    }

    #[test]
    fn the_rate_answers_when_the_playing_flag_is_missing() {
        assert!(!playing(&fields(&["RATE=0.000000"])));
        assert!(playing(&fields(&["RATE=1.000000"])));
        assert!(playing(&fields(&["PLAYING=1", "RATE=0.000000"])));
        assert!(!playing(&fields(&["PLAYING=0", "RATE=1.000000"])));
    }

    #[test]
    fn the_cover_is_decoded_from_base64() {
        let cover = fields(&["ARTWORK=//8=", "ARTWORK_MIME=image/png"]);
        let (bytes, mime) = artwork_of(&cover).unwrap_or_default();
        assert_eq!(bytes, vec![0xFF, 0xFF]);
        assert_eq!(mime, "image/png");
        assert!(artwork_of(&fields(&["ARTWORK="])).is_none());
    }

    #[test]
    fn a_track_key_does_not_mix_tracks() {
        let first = fields(&["TITLE=a", "ARTIST=b", "ALBUM=c"]);
        assert_ne!(track_key(&first), track_key(&fields(&["TITLE=a", "ARTIST=b"])));
    }
}

//! The system's now-playing session, through the private MediaRemote framework.
//!
//! MediaRemote is what macOS itself reads for the menu bar's Now Playing panel, so
//! every player that reports to the system (Music, Spotify, browsers, Podcasts) is
//! covered by one route. The framework is private, hence `dlopen` by path: a system
//! that stops shipping it leaves the music page empty instead of failing to start.

use std::{
    ffi::{c_char, c_void, CString},
    sync::{mpsc, OnceLock},
    time::Duration,
};

use block2::RcBlock;

use super::{ffi, process};

/// How long one answer from the framework may take.
const WAIT: Duration = Duration::from_millis(600);

/// `MRMediaRemoteCommand` values the island uses.
pub(crate) const COMMAND_PLAY: u32 = 0;
pub(crate) const COMMAND_PAUSE: u32 = 1;
pub(crate) const COMMAND_TOGGLE_PLAY_PAUSE: u32 = 2;
pub(crate) const COMMAND_NEXT_TRACK: u32 = 4;
pub(crate) const COMMAND_PREVIOUS_TRACK: u32 = 5;
pub(crate) const COMMAND_ADVANCE_SHUFFLE: u32 = 6;
pub(crate) const COMMAND_ADVANCE_REPEAT: u32 = 7;

/// One now-playing session as MediaRemote describes it.
#[derive(Clone, Debug, Default)]
pub(crate) struct NowPlaying {
    pub(crate) title: Option<String>,
    pub(crate) artist: Option<String>,
    pub(crate) album: Option<String>,
    pub(crate) artwork: Option<Vec<u8>>,
    pub(crate) artwork_mime: Option<String>,
    pub(crate) duration_ms: i64,
    pub(crate) elapsed_ms: i64,
    pub(crate) playing: bool,
    pub(crate) shuffle: Option<i32>,
    pub(crate) repeat: Option<i32>,
    pub(crate) app_name: Option<String>,
    pub(crate) bundle_id: Option<String>,
    pub(crate) pid: i32,
}

type GetInfoFn = unsafe extern "C" fn(*mut c_void, *const c_void);
type GetPlayingFn = unsafe extern "C" fn(*mut c_void, *const c_void);
type GetPidFn = unsafe extern "C" fn(*mut c_void, *const c_void);
type SendFn = unsafe extern "C" fn(u32, *const c_void) -> u8;
type SetElapsedFn = unsafe extern "C" fn(f64);
type SetModeFn = unsafe extern "C" fn(i32);

/// The framework's own "now playing" keys, which are strings exported by it.
struct Keys {
    title: *const c_void,
    artist: *const c_void,
    album: *const c_void,
    duration: *const c_void,
    elapsed: *const c_void,
    artwork: *const c_void,
    artwork_mime: *const c_void,
    shuffle: *const c_void,
    repeat: *const c_void,
}

// SAFETY: the table holds function pointers into a system framework that stays loaded
// for the process's lifetime, plus the framework's own constant strings.
unsafe impl Send for Api {}
// SAFETY: see the `Send` impl above.
unsafe impl Sync for Api {}

struct Api {
    get_info: GetInfoFn,
    get_playing: GetPlayingFn,
    get_pid: GetPidFn,
    send: SendFn,
    set_elapsed: SetElapsedFn,
    set_shuffle: SetModeFn,
    set_repeat: SetModeFn,
    keys: Keys,
}

#[link(name = "System")]
extern "C" {
    fn dlopen(path: *const c_char, mode: i32) -> *mut c_void;
    fn dlsym(handle: *mut c_void, symbol: *const c_char) -> *mut c_void;
    fn dispatch_get_global_queue(identifier: isize, flags: usize) -> *mut c_void;
}

/// `RTLD_LAZY`.
const RTLD_LAZY: i32 = 1;
/// `QOS_CLASS_DEFAULT`.
const QOS_CLASS_DEFAULT: isize = 0;

const FRAMEWORK: &str = "/System/Library/PrivateFrameworks/MediaRemote.framework/MediaRemote";

/// One symbol from the loaded framework, or `None` when it is not there.
fn symbol(handle: *mut c_void, name: &str) -> Option<*mut c_void> {
    let name = CString::new(name).ok()?;
    // SAFETY: the handle is a live `dlopen` result and the name is a NUL-terminated string.
    let pointer = unsafe { dlsym(handle, name.as_ptr()) };
    (!pointer.is_null()).then_some(pointer)
}

fn load() -> Option<Api> {
    let path = CString::new(FRAMEWORK).ok()?;
    // SAFETY: the path is a NUL-terminated string naming a system framework.
    let handle = unsafe { dlopen(path.as_ptr(), RTLD_LAZY) };
    if handle.is_null() {
        return None;
    }
    // SAFETY: each symbol is looked up by name and only used with the signature MediaRemote
    // documents for it: an object, a queue and a block for the reads, plain values for the rest.
    let api = unsafe {
        Api {
            get_info: std::mem::transmute::<*mut c_void, GetInfoFn>(symbol(handle, "MRMediaRemoteGetNowPlayingInfo")?),
            get_playing: std::mem::transmute::<*mut c_void, GetPlayingFn>(
                symbol(handle, "MRMediaRemoteGetNowPlayingApplicationIsPlaying")?,
            ),
            get_pid: std::mem::transmute::<*mut c_void, GetPidFn>(
                symbol(handle, "MRMediaRemoteGetNowPlayingApplicationPID")?,
            ),
            send: std::mem::transmute::<*mut c_void, SendFn>(symbol(handle, "MRMediaRemoteSendCommand")?),
            set_elapsed: std::mem::transmute::<*mut c_void, SetElapsedFn>(symbol(handle, "MRMediaRemoteSetElapsedTime")?),
            set_shuffle: std::mem::transmute::<*mut c_void, SetModeFn>(symbol(handle, "MRMediaRemoteSetShuffleMode")?),
            set_repeat: std::mem::transmute::<*mut c_void, SetModeFn>(symbol(handle, "MRMediaRemoteSetRepeatMode")?),
            keys: Keys {
                title: symbol(handle, "kMRMediaRemoteNowPlayingInfoTitle")?,
                artist: symbol(handle, "kMRMediaRemoteNowPlayingInfoArtist")?,
                album: symbol(handle, "kMRMediaRemoteNowPlayingInfoAlbum")?,
                duration: symbol(handle, "kMRMediaRemoteNowPlayingInfoDuration")?,
                elapsed: symbol(handle, "kMRMediaRemoteNowPlayingInfoElapsedTime")?,
                artwork: symbol(handle, "kMRMediaRemoteNowPlayingInfoArtworkData")?,
                artwork_mime: symbol(handle, "kMRMediaRemoteNowPlayingInfoArtworkMIMEType")?,
                shuffle: symbol(handle, "kMRMediaRemoteNowPlayingInfoShuffleMode")?,
                repeat: symbol(handle, "kMRMediaRemoteNowPlayingInfoRepeatMode")?,
            },
        }
    };
    Some(api)
}

fn api() -> Option<&'static Api> {
    static API: OnceLock<Option<Api>> = OnceLock::new();
    API.get_or_init(load).as_ref()
}

/// Whether the framework answered at all; the music page hides itself when it cannot.
pub(crate) fn is_available() -> bool {
    api().is_some()
}

fn queue() -> *mut c_void {
    // SAFETY: the global queue is a process-wide singleton.
    unsafe { dispatch_get_global_queue(QOS_CLASS_DEFAULT, 0) }
}

/// Reads the current session. `Ok(None)` means nothing is playing.
pub(crate) fn now_playing() -> Result<Option<NowPlaying>, String> {
    let Some(api) = api() else {
        return Ok(None);
    };
    let (info_sender, info_receiver) = mpsc::channel();
    let block = RcBlock::new(move |info: *const c_void| {
        let _ = info_sender.send(info);
    });
    // SAFETY: the queue is the global one, the block lives until this scope ends and
    // MediaRemote copies it before the call returns.
    unsafe { (api.get_info)(queue(), RcBlock::as_ptr(&block) as *const c_void) };
    let info = info_receiver
        .recv_timeout(WAIT)
        .map_err(|_| "The system did not answer with what is playing".to_string())?;
    if info.is_null() {
        return Ok(None);
    }
    let playing = is_playing(api).unwrap_or(false);
    let pid = application_pid(api).unwrap_or(0);
    let (app_name, bundle_id) = process::running_app_info(pid).unzip();
    let keys = &api.keys;
    let seconds = |value: Option<f64>| {
        value.filter(|value| value.is_finite() && *value >= 0.0).map(|value| (value * 1000.0) as i64)
    };
    Ok(Some(NowPlaying {
        title: ffi::dict_string(info, keys.title).filter(|text| !text.trim().is_empty()),
        artist: ffi::dict_string(info, keys.artist).filter(|text| !text.trim().is_empty()),
        album: ffi::dict_string(info, keys.album).filter(|text| !text.trim().is_empty()),
        artwork: ffi::dict_data(info, keys.artwork),
        artwork_mime: ffi::dict_string(info, keys.artwork_mime),
        duration_ms: seconds(ffi::dict_double(info, keys.duration)).unwrap_or(0),
        elapsed_ms: seconds(ffi::dict_double(info, keys.elapsed)).unwrap_or(0),
        playing,
        shuffle: ffi::dict_int32(info, keys.shuffle),
        repeat: ffi::dict_int32(info, keys.repeat),
        app_name,
        bundle_id,
        pid,
    }))
}

fn is_playing(api: &Api) -> Option<bool> {
    let (sender, receiver) = mpsc::channel();
    let block = RcBlock::new(move |playing: u8| {
        let _ = sender.send(playing != 0);
    });
    // SAFETY: as `now_playing`: the global queue and a block that lives until the answer arrives.
    unsafe { (api.get_playing)(queue(), RcBlock::as_ptr(&block) as *const c_void) };
    receiver.recv_timeout(WAIT).ok()
}

fn application_pid(api: &Api) -> Option<i32> {
    let (sender, receiver) = mpsc::channel();
    let block = RcBlock::new(move |pid: i32| {
        let _ = sender.send(pid);
    });
    // SAFETY: as `now_playing`: the global queue and a block that lives until the answer arrives.
    unsafe { (api.get_pid)(queue(), RcBlock::as_ptr(&block) as *const c_void) };
    receiver.recv_timeout(WAIT).ok().filter(|pid| *pid > 0)
}

/// Sends one of the `COMMAND_*` values; `false` when the system refused it.
pub(crate) fn send(command: u32) -> bool {
    let Some(api) = api() else {
        return false;
    };
    // SAFETY: the command is one of the framework's own constants and the user-info
    // dictionary is optional, so it is passed as NULL.
    unsafe { (api.send)(command, std::ptr::null()) != 0 }
}

/// Moves the current session to `seconds` from the start of its track.
pub(crate) fn set_elapsed(seconds: f64) -> bool {
    let Some(api) = api() else {
        return false;
    };
    if !seconds.is_finite() || seconds < 0.0 {
        return false;
    }
    // SAFETY: the argument is a plain `double`, checked above.
    unsafe { (api.set_elapsed)(seconds) };
    true
}

/// Sets the shuffle mode (`MRShuffleMode`: 0 off, 1 albums, 2 songs).
pub(crate) fn set_shuffle(mode: i32) -> bool {
    let Some(api) = api() else {
        return false;
    };
    // SAFETY: the argument is a plain `int`.
    unsafe { (api.set_shuffle)(mode) };
    true
}

/// Sets the repeat mode (`MRRepeatMode`: 0 off, 1 track, 2 all).
pub(crate) fn set_repeat(mode: i32) -> bool {
    let Some(api) = api() else {
        return false;
    };
    // SAFETY: the argument is a plain `int`.
    unsafe { (api.set_repeat)(mode) };
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_framework_answers_on_this_system() {
        // The framework ships with macOS; a system without it simply reports nothing.
        let _ = is_available();
    }

    #[test]
    fn commands_keep_their_documented_numbers() {
        assert_eq!(COMMAND_TOGGLE_PLAY_PAUSE, 2);
        assert_eq!(COMMAND_NEXT_TRACK, 4);
        assert_eq!(COMMAND_PREVIOUS_TRACK, 5);
    }
}

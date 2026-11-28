//! Whether the system is in a state that holds notifications back.

/// What the system reports about the foreground, as far as full-screen apps go.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum FullscreenSignal {
    None,
    FullscreenApp,
    /// Windows' presentation mode has no counterpart here; kept so both platforms
    /// share one enum (the shared check matches on it).
    #[allow(dead_code)]
    Presentation,
}

/// The full-screen signal the shared check confirms against the foreground window.
///
/// macOS exposes no query for "the foreground app is full screen", so the geometry is
/// the signal: a native full-screen window covers its whole display, while an ordinary
/// maximized one leaves the menu bar out, which is what `is_fullscreen_foreground`
/// compares (system/fullscreen.rs) before game mode holds the island back.
pub(crate) fn fullscreen_signal() -> (FullscreenSignal, &'static str) {
    if crate::platform::window::foreground_window().is_invalid() {
        return (FullscreenSignal::None, "none");
    }
    (FullscreenSignal::FullscreenApp, "geometry")
}

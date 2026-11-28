//! Whether the system is in a state that holds notifications back.

/// What the system reports about the foreground, as far as full-screen apps go.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum FullscreenSignal {
    None,
    FullscreenApp,
    Presentation,
}

/// macOS exposes no query for presentation mode or "quiet" state to plain apps; the
/// island detects full-screen windows from their geometry instead.
pub(crate) fn fullscreen_signal() -> (FullscreenSignal, &'static str) {
    (FullscreenSignal::None, "macos")
}

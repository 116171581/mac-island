//! Whether the console is quiet. Windows keeps its timers running: the flag exists so the
//! shared readers can ask the same question on both platforms.

/// Windows never reports a quiet console; its readers keep their own pacing.
pub(crate) fn console_quiet() -> bool {
    false
}

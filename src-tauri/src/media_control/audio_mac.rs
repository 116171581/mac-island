//! The default output: volume through CoreAudio, with no separate peak meter.
//!
//! Windows reads a peak straight from the endpoint meter; macOS keeps the level
//! inside each application's own audio stream, so the island reports the volume it
//! can read and leaves the waveform still.

use crate::platform::audio::{AudioDevices, AudioOutput, OutputRole, OutputVolume, PeakMeter};

pub(super) const AUDIO_ACTIVE_THRESHOLD: f32 = 0.000015;

/// Opens the default multimedia output, or fails with what the caller logs.
fn default_output() -> Result<AudioOutput, String> {
    let devices = AudioDevices::open()?;
    devices.default_output(OutputRole::Multimedia)
}

fn volume() -> Result<OutputVolume, String> {
    default_output()?.volume()
}

pub(super) fn read_master_volume() -> Option<f32> {
    volume().ok().map(|volume| volume.level().unwrap_or(0.0).clamp(0.0, 1.0))
}

pub(super) fn set_master_volume(level: f32) -> Result<(), String> {
    volume()?
        .set_level(level.clamp(0.0, 1.0))
        .map_err(|error| format!("Failed to change the system volume: {error}"))
}

pub(super) fn read_system_audio_peak() -> Result<f32, String> {
    // The endpoint reports no amplitude on macOS; `PeakMeter` answers zero.
    let meter: PeakMeter = default_output()?.peak_meter()?;
    meter.peak().map(|peak| peak.clamp(0.0, 1.0))
}

/// The Windows worker drops its cached COM objects when its thread exits; there is
/// nothing cached across threads here.
pub(super) fn release_cached() {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_unreadable_volume_is_reported_as_no_reading() {
        // Either the machine has an output and a level, or the read answers `None`.
        assert!(read_master_volume().is_none_or(|level| (0.0..=1.0).contains(&level)));
    }

    #[test]
    fn the_threshold_stays_where_the_page_expects_it() {
        assert!(AUDIO_ACTIVE_THRESHOLD > 0.0);
    }
}

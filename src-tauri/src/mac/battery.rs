//! Battery readings from the `AppleSmartBattery` IORegistry node.
//!
//! macOS has no `GetSystemPowerStatus`; the same numbers live in the battery
//! node `ioreg` prints, which is what the settings page reports.

use std::process::Command;

/// One reading, with `None` wherever the system does not report a value.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct BatteryReading {
    pub(crate) percent: Option<u8>,
    pub(crate) plugged_in: Option<bool>,
    pub(crate) charging: Option<bool>,
    pub(crate) seconds_remaining: Option<u32>,
    pub(crate) remaining_mwh: Option<i32>,
    pub(crate) full_mwh: Option<i32>,
    pub(crate) design_mwh: Option<i32>,
    pub(crate) rate_mw: Option<i32>,
}

/// Reads the battery; `Ok(None)` on a Mac without one.
pub(crate) fn reading(include_details: bool) -> Result<Option<BatteryReading>, String> {
    let Some(text) = battery_node() else {
        return Ok(None);
    };
    let Some(max_capacity) = number(&text, "MaxCapacity").or_else(|| number(&text, "AppleRawMaxCapacity")) else {
        return Ok(None);
    };
    let Some(current_capacity) = number(&text, "CurrentCapacity") else {
        return Ok(None);
    };
    let percent = percent_of(current_capacity, max_capacity);
    let plugged_in = flag(&text, "ExternalConnected");
    let charging = flag(&text, "IsCharging");
    let seconds_remaining = remaining_seconds(&text, plugged_in, charging);
    let mut reading = BatteryReading {
        percent,
        plugged_in,
        charging,
        seconds_remaining,
        ..BatteryReading::default()
    };
    if include_details {
        let voltage = number(&text, "Voltage").unwrap_or(0) as i64;
        let amperage = signed(&text, "InstantAmperage").unwrap_or(0);
        reading.remaining_mwh = number(&text, "AppleRawCurrentCapacity")
            .map(|value| value as i32)
            .or(Some(current_capacity as i32));
        reading.full_mwh = Some(max_capacity as i32);
        reading.design_mwh = number(&text, "DesignCapacity").map(|value| value as i32);
        // Milliamps times millivolts divided by a thousand is milliwatts.
        reading.rate_mw = (voltage > 0 && amperage != 0)
            .then(|| (amperage.saturating_mul(voltage) / 1000) as i32);
    }
    Ok(Some(reading))
}

fn battery_node() -> Option<String> {
    let output = Command::new("/usr/sbin/ioreg")
        .args(["-rn", "AppleSmartBattery"])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&output.stdout).to_string();
    // A desktop Mac has no battery node at all.
    text.contains("BatteryInstalled\"").then_some(text)
}

/// Reads `"Key" = 123` from the node's text.
fn number(text: &str, key: &str) -> Option<u64> {
    let needle = format!("\"{key}\" = ");
    let start = text.find(&needle)? + needle.len();
    let value: String = text[start..].chars().take_while(char::is_ascii_digit).collect();
    value.parse().ok()
}

/// Reads `"Key" = -123`, where the sign matters (`InstantAmperage`).
fn signed(text: &str, key: &str) -> Option<i64> {
    let needle = format!("\"{key}\" = ");
    let start = text.find(&needle)? + needle.len();
    let negative = text[start..].starts_with('-');
    let digits: String = text[start..].chars().take_while(|c| c.is_ascii_digit() || *c == '-').collect();
    let value: i64 = digits.parse().ok()?;
    Some(if negative { value } else { value })
}

/// Reads `"Key" = Yes`, the way `ioreg` prints booleans.
fn flag(text: &str, key: &str) -> Option<bool> {
    for value in ["Yes", "No"] {
        if text.contains(&format!("\"{key}\" = {value}")) {
            return Some(value == "Yes");
        }
    }
    None
}

fn percent_of(current: u64, max: u64) -> Option<u8> {
    if max == 0 {
        return None;
    }
    u8::try_from((current.saturating_mul(100) + max / 2) / max).ok().filter(|value| *value <= 100)
}

/// `TimeRemaining` counts minutes and reads `65535` while the system still estimates.
fn remaining_seconds(text: &str, plugged_in: Option<bool>, charging: Option<bool>) -> Option<u32> {
    if plugged_in == Some(true) || charging == Some(true) {
        return None;
    }
    let minutes = number(text, "TimeRemaining")?;
    (minutes > 0 && minutes < u32::MAX as u64)
        .then(|| u32::try_from(minutes * 60).ok())
        .flatten()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn percentages_are_rounded_and_clamped() {
        assert_eq!(percent_of(50, 100), Some(50));
        assert_eq!(percent_of(0, 0), None);
        assert_eq!(percent_of(120, 100), None);
    }

    #[test]
    fn the_node_text_yields_numbers_and_flags() {
        let text = r#"    "MaxCapacity" = 100
    "CurrentCapacity" = 87
    "InstantAmperage" = -1200
    "IsCharging" = No
    "ExternalConnected" = No
    "TimeRemaining" = 240"#;
        assert_eq!(number(text, "CurrentCapacity"), Some(87));
        assert_eq!(signed(text, "InstantAmperage"), Some(-1200));
        assert_eq!(flag(text, "IsCharging"), Some(false));
        assert_eq!(remaining_seconds(text, Some(false), Some(false)), Some(14_400));
        assert_eq!(remaining_seconds(text, Some(true), None), None);
    }
}

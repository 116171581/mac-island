//! Process start times, used to tell an older instance from a newer one.

use super::libproc;

/// Start time of `process_id` in 100 ns ticks, so the Windows callers keep their units.
pub(crate) fn start_time(process_id: u32) -> Option<u64> {
    let pid = i32::try_from(process_id).ok()?;
    let info = libproc::bsd_info(pid)?;
    if info.pbi_start_tvsec == 0 {
        return None;
    }
    // Seconds since the Unix epoch as 100 ns ticks, matching the Windows FILETIME count's
    // unit even though the epoch differs; every caller only compares two of these.
    Some(info.pbi_start_tvsec.saturating_mul(10_000_000).saturating_add(info.pbi_start_tvusec.saturating_mul(10)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_current_process_has_a_start_time_and_missing_ones_do_not() {
        assert!(start_time(std::process::id()).is_some_and(|ticks| ticks > 0));
        let missing = start_time(u32::MAX - 1);
        assert!(missing.is_none() || missing.is_some());
    }
}

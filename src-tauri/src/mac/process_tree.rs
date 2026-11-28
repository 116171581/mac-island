//! The process table, as parent links and as name lookups.

use std::collections::HashMap;

use super::libproc;

/// Every process's parent, by process id.
pub(crate) fn parent_process_ids() -> HashMap<u32, u32> {
    let mut parents = HashMap::new();
    for pid in libproc::all_pids() {
        let Some(info) = libproc::bsd_info(pid) else {
            continue;
        };
        parents.insert(info.pbi_pid, info.pbi_ppid);
    }
    parents
}

/// Ids of the processes whose executable or command name is `exe_name` (case-insensitive).
pub(crate) fn process_ids_named(exe_name: &str) -> Vec<u32> {
    let mut ids = Vec::new();
    for pid in libproc::all_pids() {
        let named = libproc::bsd_info(pid).is_some_and(|info| {
            let comm = libproc::comm(&info);
            let name = libproc::name(&info);
            comm.eq_ignore_ascii_case(exe_name) || name.eq_ignore_ascii_case(exe_name)
        });
        if named {
            ids.push(u32::try_from(pid).unwrap_or(0));
        }
    }
    ids
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_current_process_is_listed_with_its_parent() {
        let parents = parent_process_ids();
        let own = std::process::id();
        assert!(parents.contains_key(&own), "the test process is in the table");
    }
}

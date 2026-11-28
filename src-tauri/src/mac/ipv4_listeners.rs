//! Which process holds a loopback port.

use std::process::Command;

/// Owner of the first loopback listener on `port`, when there is one.
pub(crate) fn localhost_listener_owner(port: u16) -> Option<u32> {
    let output = Command::new("/usr/sbin/lsof")
        .args(["-nP", "-iTCP", "-sTCP:LISTEN", "-F", "pn"])
        .output()
        .ok()?;
    let text = String::from_utf8_lossy(&output.stdout);
    let mut pid: Option<u32> = None;
    for line in text.lines() {
        if let Some(value) = line.strip_prefix('p') {
            pid = value.trim().parse().ok();
        } else if let Some(name) = line.strip_prefix('n') {
            let matches_port = name.rsplit(':').next().is_some_and(|candidate| candidate.trim() == port.to_string());
            if matches_port {
                return pid;
            }
        }
    }
    None
}

//! A process group whose members go away with it: the macOS reading of a job object.

use std::process::Child;

/// Owns a child's process group and ends it on drop.
pub(crate) struct ProcessJob {
    pid: i32,
}

impl ProcessJob {
    /// Puts `child` in its own process group and returns the group handle.
    pub(crate) fn attach(child: &Child) -> Result<Self, String> {
        let pid = i32::try_from(child.id()).map_err(|error| format!("invalid child process id: {error}"))?;
        // SAFETY: plain id arithmetic; a failure only means the group stayed shared.
        let result = unsafe { setpgid(pid, pid) };
        if result != 0 {
            return Err("could not put the child into its own process group".to_string());
        }
        Ok(Self { pid })
    }
}

impl Drop for ProcessJob {
    fn drop(&mut self) {
        // SAFETY: signalling a process group; a gone group only returns an error.
        unsafe {
            libc_kill(-self.pid, 15);
        }
    }
}

unsafe extern "C" {
    fn setpgid(pid: i32, pgid: i32) -> i32;
    #[link_name = "kill"]
    fn libc_kill(pid: i32, signal: i32) -> i32;
}

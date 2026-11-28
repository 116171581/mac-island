//! `libproc` lookups: which processes exist, what they are called, where they run
//! from, and when they started. These replace the toolhelp and process-time calls of
//! the Windows build.

use std::{
    ffi::CStr,
    mem::size_of,
};

/// `PROC_ALL_PIDS`.
const PROC_ALL_PIDS: u32 = 1;
/// `PROC_PIDTBSDINFO`.
const PROC_PIDTBSDINFO: i32 = 3;

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub(crate) struct ProcBsdInfo {
    pub(crate) pbi_flags: u32,
    pub(crate) pbi_status: u32,
    pub(crate) pbi_xstatus: u32,
    pub(crate) pbi_pid: u32,
    pub(crate) pbi_ppid: u32,
    pub(crate) pbi_uid: u32,
    pub(crate) pbi_gid: u32,
    pub(crate) pbi_ruid: u32,
    pub(crate) pbi_rgid: u32,
    pub(crate) pbi_svuid: u32,
    pub(crate) pbi_svgid: u32,
    pub(crate) rfu_1: u32,
    pub(crate) pbi_comm: [u8; 16],
    pub(crate) pbi_name: [u8; 32],
    pub(crate) pbi_nfiles: u32,
    pub(crate) pbi_pgid: u32,
    pub(crate) pbi_pjobc: u32,
    pub(crate) e_tdev: u32,
    pub(crate) e_tpgid: u32,
    pub(crate) pbi_nice: i32,
    pub(crate) pbi_start_tvsec: u64,
    pub(crate) pbi_start_tvusec: u64,
}

extern "C" {
    fn proc_listpids(kind: u32, typeinfo: u32, buffer: *mut core::ffi::c_void, buffersize: i32) -> i32;
    fn proc_pidinfo(pid: i32, flavor: i32, arg: u64, buffer: *mut core::ffi::c_void, buffersize: i32) -> i32;
    fn proc_pidpath(pid: i32, buffer: *mut core::ffi::c_void, buffersize: u32) -> i32;
}

/// The command name recorded for a process, from the fixed-size field.
pub(crate) fn comm(info: &ProcBsdInfo) -> String {
    // SAFETY: `pbi_comm` is a NUL-terminated array inside the struct.
    let text = unsafe { CStr::from_ptr(info.pbi_comm.as_ptr().cast()) };
    text.to_string_lossy().into_owned()
}

/// The display name recorded for a process, when it differs from the command name.
pub(crate) fn name(info: &ProcBsdInfo) -> String {
    // SAFETY: `pbi_name` is a NUL-terminated array inside the struct.
    let text = unsafe { CStr::from_ptr(info.pbi_name.as_ptr().cast()) };
    text.to_string_lossy().into_owned()
}

/// Every process id on the system.
pub(crate) fn all_pids() -> Vec<i32> {
    // A growable probe: the list can grow between the sizing call and the read.
    let mut capacity = 4096usize;
    for _ in 0..4 {
        let mut buffer = vec![0i32; capacity];
        // SAFETY: the buffer is a live allocation of `capacity` i32 values and the call
        // only writes within the size it is given.
        let written = unsafe {
            proc_listpids(
                PROC_ALL_PIDS,
                0,
                buffer.as_mut_ptr().cast(),
                (buffer.len() * size_of::<i32>()) as i32,
            )
        };
        if written <= 0 {
            return Vec::new();
        }
        let count = written as usize / size_of::<i32>();
        if count < buffer.len() {
            buffer.truncate(count);
            buffer.retain(|pid| *pid > 0);
            return buffer;
        }
        capacity *= 2;
    }
    Vec::new()
}

/// The BSD info block for one process.
pub(crate) fn bsd_info(pid: i32) -> Option<ProcBsdInfo> {
    let mut info = ProcBsdInfo::default();
    let size = size_of::<ProcBsdInfo>() as i32;
    // SAFETY: the buffer is a live local of exactly the size handed to the call.
    let written = unsafe { proc_pidinfo(pid, PROC_PIDTBSDINFO, 0, (&raw mut info).cast(), size) };
    (written == size).then_some(info)
}

/// The full path of a process's executable.
pub(crate) fn path(pid: i32) -> Option<String> {
    let mut buffer = [0u8; 4096];
    // SAFETY: the buffer is a live local and the call writes at most its length.
    let written = unsafe { proc_pidpath(pid, buffer.as_mut_ptr().cast(), buffer.len() as u32) };
    if written <= 0 {
        return None;
    }
    let text = String::from_utf8_lossy(&buffer[..written as usize]);
    Some(text.trim_end_matches('\0').to_string())
}

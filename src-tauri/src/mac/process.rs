//! Process lookups: which process owns a window, where its executable lives, and
//! which of a set of names is running.

use std::path::{Path, PathBuf};

use super::{
    libproc, objc, window,
    types::HWND,
};

fn normalized_path(path: &Path) -> String {
    path.to_string_lossy().to_lowercase()
}

/// Whether two paths name the same file, comparing resolved paths when possible.
pub(crate) fn same_path(left: &Path, right: &Path) -> bool {
    paths_match(left, right, |path| path.canonicalize().ok())
}

fn paths_match(left: &Path, right: &Path, canonicalize: impl Fn(&Path) -> Option<PathBuf>) -> bool {
    let left = canonicalize(left).unwrap_or_else(|| left.to_owned());
    let right = canonicalize(right).unwrap_or_else(|| right.to_owned());
    normalized_path(&left) == normalized_path(&right)
}

/// Id of the process that owns `window`; 0 when the window is gone.
pub(crate) fn window_process_id(window: HWND) -> u32 {
    let number = window.number();
    let Some(number) = number else {
        return 0;
    };
    for entry in window::cached_list() {
        if entry.number == number {
            return u32::try_from(entry.pid.max(0)).unwrap_or(0);
        }
    }
    0
}

/// Full path of the executable running as `process_id`.
pub(crate) fn image_path(process_id: u32) -> Option<String> {
    let pid = i32::try_from(process_id).ok()?;
    libproc::path(pid)
}

/// Path of one of the running applications whose executable is named one of `file_names`
/// (compared without case).
pub(crate) fn running_executable(file_names: &[&str]) -> Option<String> {
    for path in running_app_paths() {
        let Some(name) = Path::new(&path).file_name().and_then(|name| name.to_str()) else {
            continue;
        };
        if file_names.iter().any(|candidate| candidate.eq_ignore_ascii_case(name)) {
            return Some(path);
        }
    }
    None
}

/// Display name and bundle identifier of one running application, in that order.
pub(crate) fn running_app_info(pid: i32) -> Option<(String, String)> {
    if pid <= 0 {
        return None;
    }
    objc::guarded(|| {
        let class = objc::class("NSRunningApplication")?;
        if !objc::class_responds(class, "runningApplicationWithProcessIdentifier:") {
            return None;
        }
        // SAFETY: the class method returns a live NSRunningApplication or nil.
        let app: *mut objc2::runtime::AnyObject =
            unsafe { objc2::msg_send![class, runningApplicationWithProcessIdentifier: pid] };
        if app.is_null() {
            return None;
        }
        // SAFETY: the call returns an NSString or nil on a live application object.
        let name = objc::string_from(unsafe { objc2::msg_send![app, localizedName] });
        // SAFETY: same call, same live application object; the result is an NSString or nil.
        let bundle = objc::string_from(unsafe { objc2::msg_send![app, bundleIdentifier] });
        name.map(|name| (name, bundle.unwrap_or_default()))
    })
    .flatten()
}

/// Executable paths of every application the workspace knows about.
pub(crate) fn running_app_paths() -> Vec<String> {
    objc::guarded(running_app_paths_unguarded).unwrap_or_default()
}

fn running_app_paths_unguarded() -> Vec<String> {
    let mut paths = Vec::new();
    let Some(class) = objc::class("NSWorkspace") else {
        return paths;
    };
    // SAFETY: `sharedWorkspace` returns the live singleton.
    let workspace: *mut objc2::runtime::AnyObject = unsafe { objc2::msg_send![class, sharedWorkspace] };
    if workspace.is_null() {
        return paths;
    }
    // SAFETY: `runningApplications` returns an NSArray of NSRunningApplication.
    let applications: *mut objc2::runtime::AnyObject = unsafe { objc2::msg_send![workspace, runningApplications] };
    if applications.is_null() {
        return paths;
    }
    // SAFETY: a plain count call on a live array.
    let count: usize = unsafe { objc2::msg_send![applications, count] };
    for index in 0..count {
        // SAFETY: every index below `count` is valid in the array.
        let app: *mut objc2::runtime::AnyObject = unsafe { objc2::msg_send![applications, objectAtIndex: index] };
        if app.is_null() {
            continue;
        }
        // SAFETY: `executableURL` returns an NSURL or nil.
        let url: *mut objc2::runtime::AnyObject = unsafe { objc2::msg_send![app, executableURL] };
        if url.is_null() {
            continue;
        }
        // SAFETY: `path` returns an NSString or nil.
        let path: *mut objc2::runtime::AnyObject = unsafe { objc2::msg_send![url, path] };
        if let Some(path) = objc::string_from(path) {
            paths.push(path);
        }
    }
    paths
}

/// The Windows build passes `CREATE_NO_WINDOW` / `CREATE_NEW_CONSOLE` to `Command`;
/// macOS starts console programs detached by default, so the flags are accepted and
/// ignored.
pub(crate) trait CreationFlagsExt {
    fn creation_flags(&mut self, flags: u32) -> &mut Self;
}

impl CreationFlagsExt for std::process::Command {
    fn creation_flags(&mut self, _flags: u32) -> &mut Self {
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolved_and_plain_paths_are_compared_without_case() {
        assert!(same_path(Path::new("/tmp"), Path::new("/tmp")));
        assert!(same_path(Path::new("/TMP"), Path::new("/tmp")));
        assert!(!same_path(Path::new("/tmp"), Path::new("/private")));
    }

    #[test]
    fn the_current_process_has_an_image_path() {
        let path = image_path(std::process::id()).expect("the test binary has a path");
        assert!(path.starts_with('/'));
    }
}

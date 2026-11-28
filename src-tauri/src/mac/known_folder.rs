//! The handful of well-known folders the app looks things up in.

use std::path::PathBuf;

fn home() -> Option<PathBuf> {
    std::env::var_os("HOME").map(PathBuf::from).filter(|path| !path.as_os_str().is_empty())
}

/// `~/Downloads`.
pub(crate) fn downloads() -> Option<PathBuf> {
    Some(home()?.join("Downloads"))
}

/// `~/Library/Application Support`, the macOS reading of `%LOCALAPPDATA%`.
pub(crate) fn local_app_data() -> Option<PathBuf> {
    Some(home()?.join("Library").join("Application Support"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_downloads_folder_is_an_absolute_path() {
        assert!(downloads().is_some_and(|path| path.is_absolute()));
    }
}

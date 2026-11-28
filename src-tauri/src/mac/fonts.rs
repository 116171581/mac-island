//! Installed font families, for the appearance settings' font picker.

use std::{
    collections::BTreeSet,
    path::{Path, PathBuf},
};

/// Names that mark a font as one of the system's Chinese families.
const CHINESE_MARKERS: [&str; 10] = [
    "PingFang", "Hiragino", "Songti", "STSong", "Heiti", "STHeiti", "Kaiti", "STKaiti", "Yuanti", "NotoSansCJK",
];

fn font_directories() -> Vec<PathBuf> {
    let mut directories = vec![PathBuf::from("/System/Library/Fonts"), PathBuf::from("/Library/Fonts")];
    if let Some(home) = std::env::var_os("HOME") {
        directories.push(PathBuf::from(home).join("Library").join("Fonts"));
    }
    directories
}

/// The family name a font file spells out: its file name without the extension and
/// the style words macOS appends.
fn family_of(path: &Path) -> Option<String> {
    let stem = path.file_stem()?.to_string_lossy().into_owned();
    if stem.starts_with('.') {
        return None;
    }
    let cleaned = stem
        .replace(['-', '_'], " ")
        .split_whitespace()
        .filter(|word| {
            !matches!(
                word.to_ascii_lowercase().as_str(),
                "regular" | "bold" | "italic" | "light" | "medium" | "thin" | "black" | "semibold" | "extrabold" | "oblique" | "roman"
            )
        })
        .collect::<Vec<_>>()
        .join(" ");
    let cleaned = if cleaned.is_empty() { stem } else { cleaned };
    Some(cleaned)
}

/// Every installed family, as `(family, label)`. `chinese` narrows the list to the
/// families that carry Chinese text.
pub(crate) fn installed_families(chinese: bool) -> Result<Vec<(String, String)>, String> {
    let mut families = BTreeSet::new();
    for directory in font_directories() {
        let Ok(entries) = std::fs::read_dir(&directory) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let is_font = path
                .extension()
                .and_then(|extension| extension.to_str())
                .is_some_and(|extension| matches!(extension.to_ascii_lowercase().as_str(), "ttf" | "otf" | "ttc" | "dfont"));
            if !is_font {
                continue;
            }
            let Some(family) = family_of(&path) else {
                continue;
            };
            let compact: String = family.chars().filter(|c| !c.is_whitespace()).collect();
            let lowered = compact.to_ascii_lowercase();
            if chinese && !CHINESE_MARKERS.iter().any(|marker| lowered.contains(&marker.to_ascii_lowercase())) {
                continue;
            }
            families.insert(family);
        }
    }
    Ok(families.into_iter().map(|family| (family.clone(), family)).collect())
}

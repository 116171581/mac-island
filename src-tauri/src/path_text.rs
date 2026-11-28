//! 跨平台的路径文本处理。
//!
//! 会话、日志和插件带来的路径保留**产生它们的系统**的分隔符：macOS 版会读到
//! Windows 程序写下的 `C:\…` 路径（本地 agent 的历史记录、同步过来的会话数据），
//! Windows 版也会读到 POSIX 风格的 `/…`。`std::path` 只认当前平台的分隔符，所以
//! 只要是根据路径取名字（会话宿主、文件夹标题、可执行文件名），就走这里。

/// 路径的最后一个组成部分，忽略结尾的分隔符。
pub(crate) fn file_name(path: &str) -> Option<&str> {
    let trimmed = path.trim_end_matches(['\\', '/']);
    let start = trimmed.rfind(['\\', '/']).map_or(0, |index| index + 1);
    let name = &trimmed[start..];
    // `C:` on its own is a drive, not a name.
    let is_drive = name.len() == 2 && name.ends_with(':') && name.as_bytes()[0].is_ascii_alphabetic();
    (!name.is_empty() && !is_drive).then_some(name)
}

/// [`file_name`] 去掉最后一个扩展名（`Code.exe` → `Code`）。
pub(crate) fn file_stem(path: &str) -> Option<&str> {
    let name = file_name(path)?;
    Some(match name.rfind('.') {
        Some(index) if index > 0 => &name[..index],
        _ => name,
    })
}

/// 扩展名，不含点。
pub(crate) fn extension(path: &str) -> Option<&str> {
    let name = file_name(path)?;
    let index = name.rfind('.')?;
    (index > 0).then(|| &name[index + 1..]).filter(|extension| !extension.is_empty())
}

/// 目录部分，去掉结尾的分隔符；`None` 表示没有目录。
pub(crate) fn parent(path: &str) -> Option<&str> {
    let index = path.rfind(['\\', '/'])?;
    let parent = path[..index].trim_end_matches(['\\', '/']);
    (!parent.is_empty()).then_some(parent)
}

/// 路径里是否有名为 `name` 的组成部分（不分大小写）。
pub(crate) fn has_component(path: &str, name: &str) -> bool {
    path.split(['\\', '/']).any(|part| part.eq_ignore_ascii_case(name))
}

/// 是否绝对路径：POSIX 的 `/…`、Windows 的 `C:\…` / `C:/…`、UNC 的 `\\server\…`。
pub(crate) fn is_absolute(path: &str) -> bool {
    if path.starts_with('/') || path.starts_with(r"\\") {
        return true;
    }
    let bytes = path.as_bytes();
    bytes.len() > 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' && matches!(bytes[2], b'\\' | b'/')
}

/// 按 `parent` 的分隔符风格拼接子路径。
pub(crate) fn join(parent: &str, children: &[&str]) -> String {
    let separator = if parent.contains('\\') && !parent.contains('/') { '\\' } else { '/' };
    let mut joined = parent.trim_end_matches(['\\', '/']).to_string();
    for child in children {
        for part in child.split(['\\', '/']).filter(|part| !part.is_empty()) {
            joined.push(separator);
            joined.push_str(part);
        }
    }
    joined
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_come_out_of_paths_from_both_systems() {
        assert_eq!(file_name(r"E:\Projects\fly-island\"), Some("fly-island"));
        assert_eq!(file_name("/home/me/repo"), Some("repo"));
        assert_eq!(file_name(r"C:\"), None);
        assert_eq!(file_name(""), None);
        assert_eq!(file_stem(r"C:\Program Files\Microsoft VS Code\Code.exe"), Some("Code"));
        assert_eq!(file_stem(".gitignore"), Some(".gitignore"));
        assert_eq!(extension(r"C:\Tools\App.EXE"), Some("EXE"));
        assert_eq!(extension("archive.tar.gz"), Some("gz"));
        assert_eq!(parent(r"C:\Apps\orca\Orca.exe"), Some(r"C:\Apps\orca"));
        assert_eq!(parent("/Applications/Orca.app/Contents/MacOS/Orca"), Some("/Applications/Orca.app/Contents/MacOS"));
        assert_eq!(parent("orca.exe"), None);
        assert!(has_component(r"C:\Programs\Antigravity\app.exe", "antigravity"));
        assert!(!has_component(r"C:\Programs\antigravity-helper\app.exe", "antigravity"));
    }

    #[test]
    fn absolute_paths_are_recognized_in_both_spellings() {
        assert!(is_absolute("/notes"));
        assert!(is_absolute(r"C:\notes"));
        assert!(is_absolute("C:/notes"));
        assert!(is_absolute(r"\\server\share"));
        assert!(!is_absolute("notes"));
        assert!(!is_absolute("../notes"));
        assert!(!is_absolute("C:"));
    }

    #[test]
    fn joins_keep_the_parents_separator() {
        assert_eq!(join(r"C:\Apps\orca", &["resources", "bin", "orca"]), r"C:\Apps\orca\resources\bin\orca");
        assert_eq!(join("/Applications/Orca.app", &["Contents/MacOS", "orca"]), "/Applications/Orca.app/Contents/MacOS/orca");
    }
}

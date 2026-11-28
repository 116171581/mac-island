//! File metadata helpers the shared code needs on both platforms.
//!
//! Windows marks symlinks and junctions with a reparse-point attribute and needs an
//! explicit `share_mode` when a second process must keep reading; macOS has symbolic
//! links as their own file type, and POSIX file locks already allow shared reads.

use std::fs::Metadata;
use std::path::Path;

/// Whether the metadata describes a link rather than a real file or folder.
pub(crate) fn is_link_like(metadata: &Metadata) -> bool {
    metadata.file_type().is_symlink()
}

/// Whether the metadata describes a real file that another process may still read.
pub(crate) fn is_plain_file(metadata: &Metadata) -> bool {
    metadata.is_file()
}

/// 系统自带的别名（`/var` → `/private/var`、`/tmp`、`/etc`）不是用户放出来的链接，
/// 写配置时不该把它们当成"路径被换掉了"。Windows 上没有这种东西。
pub(crate) fn is_system_alias(path: &Path) -> bool {
    matches!(path.to_str(), Some("/var" | "/tmp" | "/etc"))
}

/// 打开一个"只许本进程写"的文件：POSIX 没有共享模式，用 `open(2)` 的 `O_EXLOCK`
/// 拿一把排他锁，效果同样是挡住第二个写者。`O_NONBLOCK` 让抢不到锁时立即失败，
/// 而不是把调用线程挂住。
pub(crate) trait LockedOpenExt {
    fn open_locked(&mut self, path: &Path) -> std::io::Result<std::fs::File>;
}

/// `O_EXLOCK`：打开时原子地取排他 `flock`。
const O_EXLOCK: i32 = 0x0000_0020;
/// `O_NONBLOCK`：抢不到锁时立刻返回 `EWOULDBLOCK`。
const O_NONBLOCK: i32 = 0x0000_0004;

impl LockedOpenExt for std::fs::OpenOptions {
    fn open_locked(&mut self, path: &Path) -> std::io::Result<std::fs::File> {
        use std::os::unix::fs::OpenOptionsExt as _;
        self.custom_flags(O_EXLOCK | O_NONBLOCK).open(path)
    }
}

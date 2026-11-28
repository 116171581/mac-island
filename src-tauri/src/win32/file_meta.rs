//! File metadata helpers the shared code needs on both platforms.
//!
//! Windows marks symlinks and junctions with a reparse-point attribute; a file
//! opened for reading is shared unless the caller asks otherwise.

use std::fs::{File, Metadata, OpenOptions};
use std::os::windows::fs::MetadataExt;
use std::path::Path;

/// `FILE_ATTRIBUTE_REPARSE_POINT`.
const REPARSE_POINT: u32 = 0x400;

/// Whether the metadata describes a link rather than a real file or folder.
pub(crate) fn is_link_like(metadata: &Metadata) -> bool {
    metadata.file_attributes() & REPARSE_POINT != 0
}

/// Whether the metadata describes a real file that another process may still read.
pub(crate) fn is_plain_file(metadata: &Metadata) -> bool {
    metadata.is_file() && !is_link_like(metadata)
}

/// Windows has no system-owned aliases to forgive in a path check.
pub(crate) fn is_system_alias(_path: &Path) -> bool {
    false
}

/// 打开一个"只许本进程写"的文件：共享模式只留共享读，别的写者（包括本进程的第二次
/// 打开）拿不到句柄，删除同样被拒。
pub(crate) trait LockedOpenExt {
    fn open_locked(&mut self, path: &Path) -> std::io::Result<File>;
}

/// `FILE_SHARE_READ`.
const SHARE_READ: u32 = 1;

impl LockedOpenExt for OpenOptions {
    fn open_locked(&mut self, path: &Path) -> std::io::Result<File> {
        use std::os::windows::fs::OpenOptionsExt as _;
        self.share_mode(SHARE_READ).open(path)
    }
}

//! The macOS native layer: the counterpart of `win32/`.
//!
//! The rest of the crate only talks to the operating system through this module, so
//! the platform differences stay here. `unsafe` lives in this tree (and in `win32/`)
//! and nowhere else.
//!
//! 这一层和 `win32/` 保持同一组函数：共享代码在 Windows 上会调用的那些，有些在 macOS
//! 构建里暂时没有调用点（QQ / 微信提醒、键盘输入合成、COM 套间等仍只在 Windows 编译），
//! 留着给对应的 macOS 接入用。接到某个功能时先看这里的实现是否已经可用，再决定要不要补。
#![allow(dead_code)]

pub(crate) mod types;

pub(crate) mod autostart;
pub(crate) mod audio;
pub(crate) mod battery;
pub(crate) mod browser_apps;
pub(crate) mod chinese;
pub(crate) mod clipboard;
pub(crate) mod com;
pub(crate) mod desktop_duplication;
pub(crate) mod eye_care;
pub(crate) mod file_meta;
pub(crate) mod file_dialog;
pub(crate) mod file_version;
pub(crate) mod folder_dialog;
pub(crate) mod fonts;
pub(crate) mod hotkey;
pub(crate) mod icon;
pub(crate) mod input;
pub(crate) mod ipv4_listeners;
pub(crate) mod known_folder;
pub(crate) mod media_remote;
pub(crate) mod message_box;
pub(crate) mod message_window;
pub(crate) mod notification_state;
pub(crate) mod ocr;
pub(crate) mod ole;
pub(crate) mod os_version;
pub(crate) mod power;
pub(crate) mod process;
pub(crate) mod process_env;
pub(crate) mod process_job;
pub(crate) mod process_times;
pub(crate) mod process_tree;
pub(crate) mod shell_open;
pub(crate) mod std_handle;
pub(crate) mod task_switcher;
pub(crate) mod taskbar_edge;
pub(crate) mod tree_watch;
pub(crate) mod uia_tabs;
pub(crate) mod vibrancy;
pub(crate) mod window;
pub(crate) mod window_rects;

mod coords;
mod ffi;
mod keycodes;
mod libproc;
mod media_remote_helper;
mod objc;

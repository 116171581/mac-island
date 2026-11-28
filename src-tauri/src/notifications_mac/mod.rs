//! QQ 通知与微信提醒（macOS）：只读系统通知中心已经送达的通知。
//!
//! Windows 侧读的是实时 Toast（`qq_notifications`）和微信窗口（`wechat_reminders`）；macOS 上
//! QQ 与微信自己把通知交给系统，这里读 Notification Center 的数据库
//! （`~/Library/Group Containers/group.com.apple.usernoted/db2/db`）里**已经送达**的那一份。
//! 应用不注入、不读写微信或 QQ 进程，也不改它们的文件，所以没有账号风险；代价是首次使用要在
//! 「系统设置 → 隐私与安全性 → 完全磁盘访问权限」里授权 Fly Island 并重启应用。
//!
//! 命令名、事件名和快照字段与 Windows 完全相同（见 `src/features/messages/qq-notifications/api.ts`
//! 与 `src/features/messages/wechat/api.ts`），因此前端不需要平台分支。
//!
//! On macOS the island reads the notifications macOS already delivered for QQ and WeChat from the
//! Notification Center database. Nothing is injected into either app and neither is modified, so
//! the account is never at risk; Full Disk Access is required, and the settings page walks the user
//! through granting it.

mod reader;
mod service;
mod state;

#[cfg(test)]
mod tests;

pub(crate) use service::{init, shutdown};

use serde_json::json;
use service::{failure_health, failure_report, publish_both, service};
use state::{Health, QQSnapshot, State, WeChatSnapshot};
use tauri::{AppHandle, WebviewWindow};
use tauri_plugin_opener::OpenerExt;

/// The pane that holds the Full Disk Access switch; the app needs it to read Notification Center.
const FULL_DISK_ACCESS_URL: &str =
    "x-apple.systempreferences:com.apple.preference.security?Privacy_AllFiles";

const QQ_BUNDLE_ID: &str = "com.tencent.qq";
const WECHAT_BUNDLE_ID: &str = "com.tencent.xinWeChat";

#[tauri::command]
pub fn get_qq_notification_state() -> Result<QQSnapshot, String> {
    Ok(service()?.state()?.qq_snapshot())
}

#[tauri::command]
pub fn set_qq_notifications_enabled(enabled: bool) -> Result<QQSnapshot, String> {
    qq_action(|state| state.set_qq_enabled(enabled))
}

#[tauri::command]
pub fn clear_qq_notifications() -> Result<QQSnapshot, String> {
    qq_action(State::clear_qq)
}

#[tauri::command]
pub fn dismiss_qq_contact(title: String) -> Result<QQSnapshot, String> {
    qq_action(|state| state.dismiss_qq_contact(&title))
}

/// Checks whether Notification Center can be read and reports it like the Windows access status:
/// `allowed` when the database opens, `denied` while Full Disk Access is missing. macOS has no
/// prompt to show here, so the settings page sends the user to the privacy pane instead.
#[tauri::command]
pub fn request_qq_notification_access() -> Result<String, String> {
    let service = service()?;
    let outcome = reader::latest_id();
    let health = match &outcome {
        Ok(_) => Health::ready(),
        Err(failure) => failure_health(failure, failure_report(failure)),
    };
    if service.state()?.set_health(health) {
        publish_both(service);
    }
    Ok(if outcome.is_ok() { "allowed" } else { "denied" }.to_string())
}

#[tauri::command]
pub fn open_qq_notification_settings(app: AppHandle, access: bool) -> Result<(), String> {
    let _ = access;
    app.opener()
        .open_url(FULL_DISK_ACCESS_URL, None::<&str>)
        .map_err(|error| format!("无法打开「完全磁盘访问权限」设置：{error}"))
}

#[tauri::command]
pub async fn open_qq() -> Result<(), String> {
    activate(QQ_BUNDLE_ID, "QQ").await
}

#[tauri::command]
pub fn get_wechat_reminder_state(window: WebviewWindow) -> Result<WeChatSnapshot, String> {
    let mut snapshot = service()?.state()?.wechat_snapshot();
    if window.label() != "main" {
        snapshot.clear_messages();
    }
    Ok(snapshot)
}

#[tauri::command]
pub fn clear_wechat_reminders() -> Result<WeChatSnapshot, String> {
    wechat_action(State::clear_wechat)
}

#[tauri::command]
pub fn dismiss_wechat_conversation(message_id: String) -> Result<WeChatSnapshot, String> {
    wechat_action(|state| state.dismiss_wechat_conversation(&message_id))
}

#[tauri::command]
pub fn set_wechat_reminders_enabled(
    enabled: bool,
    preview_enabled: Option<bool>,
    hide_minimized_taskbar: Option<bool>,
) -> Result<WeChatSnapshot, String> {
    wechat_action(|state| {
        let enabled_changed = state.set_wechat_enabled(enabled);
        let preview_changed = preview_enabled.is_some_and(|enabled| state.set_preview_enabled(enabled));
        let taskbar_changed =
            hide_minimized_taskbar.is_some_and(|hidden| state.set_hide_minimized_taskbar(hidden));
        enabled_changed || preview_changed || taskbar_changed
    })
}

#[tauri::command]
pub fn set_wechat_message_preview_enabled(enabled: bool) -> Result<WeChatSnapshot, String> {
    wechat_action(|state| state.set_preview_enabled(enabled))
}

#[tauri::command]
pub fn set_wechat_minimized_taskbar_hidden(hidden: bool) -> Result<WeChatSnapshot, String> {
    wechat_action(|state| state.set_hide_minimized_taskbar(hidden))
}

#[tauri::command]
pub async fn open_wechat() -> Result<(), String> {
    activate(WECHAT_BUNDLE_ID, "微信").await
}

/// Opening a conversation from a reminder brings WeChat forward. macOS cannot focus the chat
/// itself without driving WeChat's own interface, which the island never does — the user opens the
/// chat from WeChat's own list.
#[tauri::command]
pub async fn open_wechat_conversation(message_id: String) -> Result<bool, String> {
    let _ = message_id;
    activate(WECHAT_BUNDLE_ID, "微信").await?;
    Ok(true)
}

/// The QQ and WeChat states the diagnostics report records.
pub(crate) fn diagnostic_state() -> serde_json::Value {
    let Ok(service) = service() else {
        return json!({"error": "消息提醒服务尚未就绪。"});
    };
    let Ok(state) = service.state() else {
        return json!({"error": "消息提醒状态不可用。"});
    };
    let qq = state.qq_snapshot();
    let wechat = state.wechat_snapshot();
    json!({
        "qq": {
            "enabled": qq.enabled,
            "status": qq.status.name(),
            "error": qq.error,
            "itemCount": qq.items.len(),
        },
        "wechat": {
            "enabled": wechat.enabled,
            "status": wechat.status.name(),
            "pending": wechat.pending,
            "error": wechat.error,
            "messageCount": wechat.messages.len(),
        },
    })
}

fn qq_action(change: impl FnOnce(&mut State) -> bool) -> Result<QQSnapshot, String> {
    let service = service()?;
    let (snapshot, changed) = {
        let mut state = service.state()?;
        let changed = change(&mut state);
        (state.qq_snapshot(), changed)
    };
    service.request_wake();
    if changed {
        service.publish_qq(snapshot.clone(), None);
    }
    Ok(snapshot)
}

fn wechat_action(change: impl FnOnce(&mut State) -> bool) -> Result<WeChatSnapshot, String> {
    let service = service()?;
    let (snapshot, changed) = {
        let mut state = service.state()?;
        let changed = change(&mut state);
        (state.wechat_snapshot(), changed)
    };
    service.request_wake();
    if changed {
        service.publish_wechat(snapshot.clone());
    }
    Ok(snapshot)
}

/// Brings an already-installed chat app forward; `open -b` also starts one that is not running.
async fn activate(bundle_id: &'static str, name: &'static str) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        let output = std::process::Command::new("/usr/bin/open")
            .arg("-b")
            .arg(bundle_id)
            .output()
            .map_err(|error| format!("无法启动{name}：{error}"))?;
        if output.status.success() {
            return Ok(());
        }
        let detail = String::from_utf8_lossy(&output.stderr).trim().to_string();
        Err(if detail.is_empty() {
            format!("没有找到安装好的{name}桌面版。")
        } else {
            format!("无法启动{name}：{detail}")
        })
    })
    .await
    .map_err(|error| format!("打开{name}的线程失败：{error}"))?
}

/// This module's Tauri commands. `lib.rs` chains every module's list into one
/// `generate_handler!`, so adding a command only touches this file.
macro_rules! tauri_commands {
    ($next:ident [$($done:tt)*] $($rest:tt)*) => {
        $next!([$($done)*
            crate::notifications_mac::get_qq_notification_state,
            crate::notifications_mac::set_qq_notifications_enabled,
            crate::notifications_mac::request_qq_notification_access,
            crate::notifications_mac::open_qq_notification_settings,
            crate::notifications_mac::clear_qq_notifications,
            crate::notifications_mac::dismiss_qq_contact,
            crate::notifications_mac::open_qq,
            crate::notifications_mac::get_wechat_reminder_state,
            crate::notifications_mac::clear_wechat_reminders,
            crate::notifications_mac::dismiss_wechat_conversation,
            crate::notifications_mac::set_wechat_reminders_enabled,
            crate::notifications_mac::set_wechat_message_preview_enabled,
            crate::notifications_mac::set_wechat_minimized_taskbar_hidden,
            crate::notifications_mac::open_wechat,
            crate::notifications_mac::open_wechat_conversation,
        ] $($rest)*)
    };
}
pub(crate) use tauri_commands;

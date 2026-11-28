//! The snapshots the frontend reads, and the buffers behind them.
//!
//! The shapes match the Windows modules exactly (`qq_notifications`, `wechat_reminders`); the
//! frontend cannot tell which platform it talks to.

use serde::Serialize;

use super::reader::{Record, Source};

/// How many QQ notifications the island keeps.
const MAX_QQ_ITEMS: usize = 20;
/// How many WeChat messages the island keeps.
const MAX_WECHAT_MESSAGES: usize = 20;

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct QQNotification {
    pub(super) id: String,
    pub(super) title: String,
    pub(super) body: String,
    pub(super) created_at: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) enum QQStatus {
    Disabled,
    Waiting,
    Listening,
    PermissionRequired,
    Error,
}

impl QQStatus {
    pub(super) fn name(self) -> &'static str {
        match self {
            Self::Disabled => "disabled",
            Self::Waiting => "waiting",
            Self::Listening => "listening",
            Self::PermissionRequired => "permissionRequired",
            Self::Error => "error",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct QQSnapshot {
    pub(super) revision: u64,
    pub(super) enabled: bool,
    pub(super) status: QQStatus,
    pub(super) items: Vec<QQNotification>,
    pub(super) error: Option<String>,
}

impl Default for QQSnapshot {
    fn default() -> Self {
        Self {
            revision: 0,
            enabled: false,
            status: QQStatus::Disabled,
            items: Vec::new(),
            error: None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct WeChatMessage {
    pub(super) id: String,
    pub(super) received_at: u64,
    pub(super) contact: String,
    pub(super) body: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) enum WeChatStatus {
    Disabled,
    Waiting,
    Listening,
    Error,
}

impl WeChatStatus {
    pub(super) fn name(self) -> &'static str {
        match self {
            Self::Disabled => "disabled",
            Self::Waiting => "waiting",
            Self::Listening => "listening",
            Self::Error => "error",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) enum PreviewStatus {
    #[default]
    Off,
    Waiting,
    Ready,
    Unavailable,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct WeChatSnapshot {
    pub(super) revision: u64,
    pub(super) enabled: bool,
    pub(super) status: WeChatStatus,
    pub(super) pending: bool,
    pub(super) last_attention_at: Option<u64>,
    pub(super) error: Option<String>,
    preview_enabled: bool,
    pub(super) preview_status: PreviewStatus,
    hide_minimized_taskbar: bool,
    pub(super) messages: Vec<WeChatMessage>,
}

impl Default for WeChatSnapshot {
    fn default() -> Self {
        Self {
            revision: 0,
            enabled: false,
            status: WeChatStatus::Disabled,
            pending: false,
            last_attention_at: None,
            error: None,
            preview_enabled: false,
            preview_status: PreviewStatus::Off,
            hide_minimized_taskbar: false,
            messages: Vec::new(),
        }
    }
}

impl WeChatSnapshot {
    /// The settings window reads the switches, never the messages.
    pub(super) fn clear_messages(&mut self) {
        self.messages.clear();
    }
}

/// Whether the notification database could be read on the last attempt.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Health {
    pub(super) reading: bool,
    /// macOS refused the database: Full Disk Access is missing, rather than a passing failure.
    pub(super) blocked: bool,
    /// A user-readable reason, already localized, when reading failed.
    pub(super) error: Option<String>,
}

impl Health {
    pub(super) fn ready() -> Self {
        Self { reading: true, blocked: false, error: None }
    }

    /// Full Disk Access has not been granted.
    pub(super) fn blocked(error: impl Into<String>) -> Self {
        Self { reading: false, blocked: true, error: Some(error.into()) }
    }

    /// Reading failed for any other reason.
    pub(super) fn failed(error: impl Into<String>) -> Self {
        Self { reading: false, blocked: false, error: Some(error.into()) }
    }
}

/// What one delivered notification changed, for the events the island listens to.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Delivery {
    pub(super) newest_qq: Option<String>,
    pub(super) qq_changed: bool,
    pub(super) wechat_changed: bool,
}

#[derive(Default)]
pub(super) struct State {
    qq: QQSnapshot,
    wechat: WeChatSnapshot,
    /// Every QQ notification seen since the switch was turned on, newest first.
    qq_items: Vec<QQNotification>,
    /// Every WeChat message seen since the last clear, newest first, preview switch or not.
    wechat_messages: Vec<WeChatMessage>,
    /// The newest record id the reader has looked at.
    cursor: Option<i64>,
    health: Option<Health>,
}

impl State {
    pub(super) fn cursor(&self) -> Option<i64> {
        self.cursor
    }

    pub(super) fn set_cursor(&mut self, cursor: i64) {
        self.cursor = Some(cursor);
    }

    /// Whether either switch is on; with both off the listener waits instead of polling.
    pub(super) fn watching(&self) -> bool {
        self.qq.enabled || self.wechat.enabled
    }

    pub(super) fn qq_snapshot(&self) -> QQSnapshot {
        self.qq.clone()
    }

    /// What the island shows: the messages themselves only while previews are on, so turning
    /// previews off leaves content-free reminders behind.
    pub(super) fn wechat_snapshot(&self) -> WeChatSnapshot {
        let mut snapshot = self.wechat.clone();
        snapshot.pending = !self.wechat_messages.is_empty();
        snapshot.messages = if snapshot.preview_enabled {
            self.wechat_messages.clone()
        } else {
            Vec::new()
        };
        snapshot
    }

    pub(super) fn record(&mut self, record: Record) -> Delivery {
        match record.source {
            Source::Qq => self.record_qq(record),
            Source::WeChat => self.record_wechat(record),
        }
    }

    fn record_qq(&mut self, record: Record) -> Delivery {
        let item = QQNotification {
            id: record.id.to_string(),
            title: record.title,
            body: record.body,
            created_at: record.received_at,
        };
        let id = item.id.clone();
        self.qq_items.retain(|existing| existing.id != item.id);
        self.qq_items.insert(0, item);
        self.qq_items.truncate(MAX_QQ_ITEMS);
        self.qq.items = self.qq_items.clone();
        self.qq.revision += 1;
        Delivery { newest_qq: Some(id), qq_changed: true, wechat_changed: false }
    }

    fn record_wechat(&mut self, record: Record) -> Delivery {
        // Attention values only ever grow: the island opens its preview when a new one appears,
        // and two messages in the same millisecond must not look like the same reminder.
        let received_at = record.received_at.max(
            self.wechat
                .last_attention_at
                .unwrap_or_default()
                .saturating_add(1),
        );
        let message = WeChatMessage {
            id: record.id.to_string(),
            received_at,
            contact: record.title,
            body: record.body,
        };
        self.wechat_messages.retain(|existing| existing.id != message.id);
        self.wechat_messages.insert(0, message);
        self.wechat_messages.truncate(MAX_WECHAT_MESSAGES);
        self.wechat.last_attention_at = Some(received_at);
        self.wechat.revision += 1;
        Delivery { newest_qq: None, qq_changed: false, wechat_changed: true }
    }

    pub(super) fn set_qq_enabled(&mut self, enabled: bool) -> bool {
        if self.qq.enabled == enabled {
            return false;
        }
        self.qq_items.clear();
        self.qq = QQSnapshot {
            revision: self.qq.revision + 1,
            enabled,
            ..QQSnapshot::default()
        };
        self.refresh_statuses();
        true
    }

    pub(super) fn set_wechat_enabled(&mut self, enabled: bool) -> bool {
        if self.wechat.enabled == enabled {
            return false;
        }
        self.wechat_messages.clear();
        self.wechat = WeChatSnapshot {
            revision: self.wechat.revision + 1,
            enabled,
            preview_enabled: self.wechat.preview_enabled,
            hide_minimized_taskbar: self.wechat.hide_minimized_taskbar,
            ..WeChatSnapshot::default()
        };
        self.refresh_statuses();
        true
    }

    pub(super) fn set_preview_enabled(&mut self, enabled: bool) -> bool {
        if self.wechat.preview_enabled == enabled {
            return false;
        }
        self.wechat.preview_enabled = enabled;
        self.wechat.revision += 1;
        self.refresh_statuses();
        true
    }

    /// The macOS island has no taskbar to hide; the switch is kept so both platforms answer the
    /// same settings payload.
    pub(super) fn set_hide_minimized_taskbar(&mut self, hidden: bool) -> bool {
        if self.wechat.hide_minimized_taskbar == hidden {
            return false;
        }
        self.wechat.hide_minimized_taskbar = hidden;
        self.wechat.revision += 1;
        true
    }

    pub(super) fn clear_qq(&mut self) -> bool {
        if self.qq_items.is_empty() && self.qq.items.is_empty() {
            return false;
        }
        self.qq_items.clear();
        self.qq.items.clear();
        self.qq.revision += 1;
        true
    }

    /// Opening one contact's messages reads them all: that contact's notifications go, the rest
    /// stay.
    pub(super) fn dismiss_qq_contact(&mut self, title: &str) -> bool {
        let before = self.qq_items.len();
        self.qq_items.retain(|item| item.title != title);
        if self.qq_items.len() == before {
            return false;
        }
        self.qq.items = self.qq_items.clone();
        self.qq.revision += 1;
        true
    }

    pub(super) fn clear_wechat(&mut self) -> bool {
        if self.wechat_messages.is_empty() {
            return false;
        }
        self.wechat_messages.clear();
        self.wechat.revision += 1;
        true
    }

    /// The same as opening a conversation: every message of that contact goes.
    pub(super) fn dismiss_wechat_conversation(&mut self, message_id: &str) -> bool {
        let Some(contact) = self
            .wechat_messages
            .iter()
            .find(|message| message.id == message_id)
            .map(|message| message.contact.clone())
        else {
            return false;
        };
        self.wechat_messages.retain(|message| message.contact != contact);
        self.wechat.revision += 1;
        true
    }

    /// Records whether the notification database could be read, and moves both snapshots to the
    /// matching state. Returns whether anything the frontend can see changed.
    pub(super) fn set_health(&mut self, health: Health) -> bool {
        if self.health.as_ref() == Some(&health) {
            return false;
        }
        self.health = Some(health);
        if !self.refresh_statuses() || !(self.qq.enabled || self.wechat.enabled) {
            return false;
        }
        if self.qq.enabled {
            self.qq.revision += 1;
        }
        if self.wechat.enabled {
            self.wechat.revision += 1;
        }
        true
    }

    /// Rewrites every status the frontend shows from the current health: which of the reader's
    /// outcomes the snapshots describe. Nothing has been checked yet reads as "waiting". Returns
    /// whether anything changed; revisions are the caller's business.
    fn refresh_statuses(&mut self) -> bool {
        let reading = self.health.as_ref().map(|health| health.reading);
        let error = self.health.as_ref().and_then(|health| health.error.clone());
        let blocked = self.health.as_ref().is_some_and(|health| health.blocked);
        let qq_status = match (self.qq.enabled, reading, blocked) {
            (false, ..) => QQStatus::Disabled,
            (true, None, _) => QQStatus::Waiting,
            (true, Some(true), _) => QQStatus::Listening,
            (true, Some(false), true) => QQStatus::PermissionRequired,
            (true, Some(false), false) => QQStatus::Error,
        };
        let qq_error = if self.qq.enabled { error.clone() } else { None };
        let wechat_status = match (self.wechat.enabled, reading) {
            (false, _) => WeChatStatus::Disabled,
            (true, None) => WeChatStatus::Waiting,
            (true, Some(true)) => WeChatStatus::Listening,
            (true, Some(false)) => WeChatStatus::Error,
        };
        let wechat_error = if self.wechat.enabled { error } else { None };
        let preview_status = match (self.wechat.enabled && self.wechat.preview_enabled, reading) {
            (false, _) => PreviewStatus::Off,
            (true, None) => PreviewStatus::Waiting,
            (true, Some(true)) => PreviewStatus::Ready,
            (true, Some(false)) => PreviewStatus::Unavailable,
        };
        let changed = self.qq.status != qq_status
            || self.qq.error != qq_error
            || self.wechat.status != wechat_status
            || self.wechat.error != wechat_error
            || self.wechat.preview_status != preview_status;
        self.qq.status = qq_status;
        self.qq.error = qq_error;
        self.wechat.status = wechat_status;
        self.wechat.error = wechat_error;
        self.wechat.preview_status = preview_status;
        changed
    }
}

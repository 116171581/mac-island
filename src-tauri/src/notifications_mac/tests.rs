//! Unit tests for the macOS QQ / WeChat reminders: payload parsing and the snapshot state machine.

use super::{
    reader::{self, Record, Source},
    service::arrival_order,
    state::{Health, QQStatus, State, WeChatStatus},
};

fn payload(title: &str, body: &str) -> Vec<u8> {
    let mut request = plist::Dictionary::new();
    request.insert("titl".into(), plist::Value::String(title.into()));
    request.insert("body".into(), plist::Value::String(body.into()));
    let mut root = plist::Dictionary::new();
    root.insert("req".into(), plist::Value::Dictionary(request));
    let mut buffer = Vec::new();
    plist::Value::Dictionary(root)
        .to_writer_binary(&mut buffer)
        .expect("a binary property list");
    buffer
}

fn qq_record(id: i64, title: &str, body: &str, received_at: u64) -> Record {
    Record {
        id,
        source: Source::Qq,
        title: title.into(),
        body: body.into(),
        received_at,
    }
}

fn wechat_record(id: i64, contact: &str, body: &str, received_at: u64) -> Record {
    Record {
        id,
        source: Source::WeChat,
        title: contact.into(),
        body: body.into(),
        received_at,
    }
}

fn reading() -> Health {
    Health::ready()
}

#[test]
fn a_notification_payload_reads_its_title_and_body() {
    assert_eq!(
        reader::message_text(&payload("张三", "在吗")),
        Some(("张三".into(), "在吗".into()))
    );
}

#[test]
fn an_unreadable_payload_is_skipped() {
    assert_eq!(reader::message_text(b"not a property list"), None);
    assert_eq!(reader::message_text(&[]), None);
}

#[test]
fn delivery_dates_convert_from_core_data_seconds() {
    // 2026-11-28 06:50:10 UTC, the stamp of a real delivery in the Notification Center database.
    assert_eq!(reader::received_at(Some(817_483_810.431_709)), 1_795_791_010_432);
    // Undelivered or broken stamps fall back to the current time, never to the 2001 epoch.
    assert!(reader::received_at(None) > 1_700_000_000_000);
    assert!(reader::received_at(Some(0.0)) > 1_700_000_000_000);
}

#[test]
fn enabling_qq_waits_and_the_first_read_listens() {
    let mut state = State::default();
    assert_eq!(state.qq_snapshot().status, QQStatus::Disabled);
    assert!(state.set_qq_enabled(true));
    assert_eq!(state.qq_snapshot().status, QQStatus::Waiting);
    assert!(state.set_health(reading()));
    assert_eq!(state.qq_snapshot().status, QQStatus::Listening);
    assert!(state.set_health(Health::blocked("需要权限")));
    let snapshot = state.qq_snapshot();
    assert_eq!(snapshot.status, QQStatus::PermissionRequired);
    assert_eq!(snapshot.error.as_deref(), Some("需要权限"));
}

#[test]
fn enabling_with_a_known_failure_reports_it_without_waiting() {
    let mut state = State::default();
    state.set_health(Health::blocked("需要权限"));
    assert!(state.set_qq_enabled(true));
    assert_eq!(state.qq_snapshot().status, QQStatus::PermissionRequired);
    assert!(state.set_wechat_enabled(true));
    assert_eq!(state.wechat_snapshot().status, WeChatStatus::Error);
}

#[test]
fn qq_items_are_newest_first_capped_and_dismissable() {
    let mut state = State::default();
    state.set_qq_enabled(true);
    state.set_health(reading());
    for id in 1..=22 {
        let delivery = state.record(qq_record(id, if id == 22 { "前端群" } else { "同学" }, "消息", 1_000 + id as u64));
        assert_eq!(delivery.newest_qq, Some(id.to_string()));
    }
    let snapshot = state.qq_snapshot();
    assert_eq!(snapshot.items.len(), 20);
    assert_eq!(snapshot.items[0].id, "22");
    assert_eq!(snapshot.items[19].id, "3");

    assert!(state.dismiss_qq_contact("前端群"));
    let snapshot = state.qq_snapshot();
    assert_eq!(snapshot.items.len(), 19);
    assert!(snapshot.items.iter().all(|item| item.title == "同学"));
    assert!(!state.dismiss_qq_contact("不存在的群"));
}

#[test]
fn disabling_qq_drops_what_it_kept() {
    let mut state = State::default();
    state.set_qq_enabled(true);
    state.set_health(reading());
    state.record(qq_record(1, "同学", "消息", 1_000));
    assert!(state.set_qq_enabled(false));
    let snapshot = state.qq_snapshot();
    assert_eq!(snapshot.status, QQStatus::Disabled);
    assert!(snapshot.items.is_empty());
}

#[test]
fn wechat_previews_can_be_hidden_without_losing_the_reminder() {
    let mut state = State::default();
    state.set_wechat_enabled(true);
    state.set_health(reading());
    assert!(state.record(wechat_record(7, "李四", "晚上开会", 2_000)).wechat_changed);

    let hidden = state.wechat_snapshot();
    assert!(hidden.pending);
    assert!(hidden.messages.is_empty());
    assert_eq!(hidden.last_attention_at, Some(2_000));

    assert!(state.set_preview_enabled(true));
    let shown = state.wechat_snapshot();
    assert_eq!(shown.messages.len(), 1);
    assert_eq!(shown.messages[0].contact, "李四");
    assert_eq!(shown.messages[0].body, "晚上开会");
    assert_eq!(shown.last_attention_at, Some(2_000));
}

#[test]
fn wechat_attention_only_moves_forward() {
    let mut state = State::default();
    state.set_wechat_enabled(true);
    state.set_health(reading());
    assert!(state.set_preview_enabled(true));
    state.record(wechat_record(1, "李四", "一", 2_000));
    // Same millisecond, and even an older stamp, still count as a newer reminder.
    state.record(wechat_record(2, "李四", "二", 2_000));
    state.record(wechat_record(3, "王五", "三", 1_500));
    let snapshot = state.wechat_snapshot();
    assert_eq!(snapshot.messages.len(), 3);
    assert_eq!(snapshot.messages[0].received_at, 2_002);
    assert_eq!(snapshot.messages[1].received_at, 2_001);
    assert_eq!(snapshot.messages[2].received_at, 2_000);
    assert_eq!(snapshot.last_attention_at, Some(2_002));
}

/// The database lists rows by record id, and on macOS that is not the order they were delivered
/// in: the ten messages of one real burst (2026-11-29) came back by id as 6, 9, 2, 4, 7, 10, 5,
/// 3, 1, 8. Applying them as they came put "6" on top of the island's list and carried it in the
/// preview while "10" was the newest, which is what made the newest message look missing.
#[test]
fn a_burst_is_listed_newest_first_by_delivery_time() {
    let mut state = State::default();
    state.set_wechat_enabled(true);
    state.set_health(reading());
    assert!(state.set_preview_enabled(true));
    let mut burst = vec![
        wechat_record(9301, "李四", "6", 6_000),
        wechat_record(9300, "李四", "9", 9_000),
        wechat_record(9299, "李四", "2", 2_000),
        wechat_record(9298, "李四", "4", 4_000),
        wechat_record(9297, "李四", "7", 7_000),
        wechat_record(9295, "李四", "10", 10_000),
        wechat_record(9293, "李四", "5", 5_000),
        wechat_record(9292, "李四", "3", 3_000),
        wechat_record(9291, "李四", "1", 1_000),
        wechat_record(9290, "李四", "8", 8_000),
    ];
    arrival_order(&mut burst);
    for record in burst {
        state.record(record);
    }
    let snapshot = state.wechat_snapshot();
    let bodies = snapshot
        .messages
        .iter()
        .map(|message| message.body.as_str())
        .collect::<Vec<_>>();
    assert_eq!(bodies, ["10", "9", "8", "7", "6", "5", "4", "3", "2", "1"]);
    // What the preview carries: the newest by delivery time, which the frontend recognizes as the
    // reminder it has not seen yet.
    assert_eq!(snapshot.messages[0].received_at, snapshot.last_attention_at.expect("attention"));
}

/// QQ goes through the same read and the same ordering, so its list is newest first too: the
/// per-message notification ids macOS writes say nothing about arrival order either.
#[test]
fn a_qq_burst_is_listed_newest_first_by_delivery_time() {
    let mut state = State::default();
    state.set_qq_enabled(true);
    state.set_health(reading());
    let mut burst = vec![
        qq_record(41, "甲", "3", 3_000),
        qq_record(40, "乙", "1", 1_000),
        qq_record(42, "丙", "2", 2_000),
    ];
    arrival_order(&mut burst);
    let newest = burst.last().map(|record| record.id.to_string());
    for record in burst {
        state.record(record);
    }
    let items = state.qq_snapshot().items;
    let titles = items.iter().map(|item| item.title.as_str()).collect::<Vec<_>>();
    assert_eq!(titles, ["甲", "丙", "乙"]);
    assert_eq!(items[0].created_at, 3_000);
    // `publish` takes the last reminder applied in the batch as the one to preview.
    assert_eq!(newest, Some(items[0].id.clone()));
}

#[test]
fn opening_a_wechat_conversation_drops_that_contacts_messages_only() {
    let mut state = State::default();
    state.set_wechat_enabled(true);
    state.set_health(reading());
    assert!(state.set_preview_enabled(true));
    state.record(wechat_record(1, "李四", "一", 1_000));
    state.record(wechat_record(2, "王五", "二", 1_100));
    state.record(wechat_record(3, "李四", "三", 1_200));

    assert!(state.dismiss_wechat_conversation("3"));
    let snapshot = state.wechat_snapshot();
    assert_eq!(snapshot.messages.len(), 1);
    assert_eq!(snapshot.messages[0].contact, "王五");
    assert!(snapshot.pending);

    assert!(state.clear_wechat());
    let snapshot = state.wechat_snapshot();
    assert!(!snapshot.pending);
    assert!(snapshot.messages.is_empty());
    assert!(!state.clear_wechat());
}

#[test]
fn the_preview_status_follows_the_switch_and_the_database() {
    let mut state = State::default();
    state.set_wechat_enabled(true);
    assert!(state.set_preview_enabled(true));
    state.set_health(reading());
    assert_eq!(state.wechat_snapshot().preview_status, super::state::PreviewStatus::Ready);
    state.set_health(Health::blocked("需要权限"));
    assert_eq!(state.wechat_snapshot().preview_status, super::state::PreviewStatus::Unavailable);
    state.set_preview_enabled(false);
    assert_eq!(state.wechat_snapshot().preview_status, super::state::PreviewStatus::Off);
}

#[test]
fn an_unchanged_read_does_not_move_the_revision() {
    let mut state = State::default();
    state.set_qq_enabled(true);
    state.set_wechat_enabled(true);
    assert!(state.set_health(reading()));
    let revision = state.qq_snapshot().revision;
    assert!(!state.set_health(reading()));
    assert_eq!(state.qq_snapshot().revision, revision);
}

/// A database that is merely mid-write must not read as "grant Full Disk Access": that state parks
/// the listener for ten seconds and is what makes a delivery look several seconds late.
#[test]
fn only_a_database_that_cannot_be_opened_counts_as_a_permission_problem() {
    fn sqlite(code: rusqlite::ErrorCode) -> reader::Failure {
        reader::Failure::read(rusqlite::Error::SqliteFailure(
            rusqlite::ffi::Error { code, extended_code: 0 },
            None,
        ))
    }

    assert!(!sqlite(rusqlite::ErrorCode::DatabaseBusy).is_blocked());
    assert!(sqlite(rusqlite::ErrorCode::CannotOpen).is_blocked());
}

/// Reads the real Notification Center database. The app needs Full Disk Access, so this only runs
/// by hand (`cargo test --lib -- --ignored --nocapture`) on a machine whose shell has it.
#[test]
#[ignore = "reads the real macOS Notification Center database"]
fn the_real_database_decodes_delivered_notifications() {
    let (rows, scanned) = reader::rows_after(0, &["io.github.clash-verge-rev.clash-verge-rev"])
        .expect("the notification database is readable");
    let decoded = rows
        .iter()
        .filter_map(|row| Some((row.id, reader::message_text(row.data.as_deref()?)?)))
        .collect::<Vec<_>>();
    println!("scanned record id {scanned}, decoded {} notifications", decoded.len());
    for (id, (title, body)) in decoded.iter().rev().take(3) {
        println!("  {id} — {title}: {body}");
    }
    assert!(!decoded.is_empty(), "the sample app has delivered notifications");
}

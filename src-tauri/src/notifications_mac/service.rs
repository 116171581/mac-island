//! The listener: follows Notification Center, keeps the snapshots and pushes the events.

use std::{
    collections::HashMap,
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc, Arc, Mutex, OnceLock,
    },
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use tauri::{AppHandle, Emitter, Manager};

use super::{
    reader::{self, Failure, Record},
    state::{Health, QQSnapshot, State, WeChatSnapshot},
};

/// How often the database's files are looked at while a switch is on. macOS writes a delivery into
/// the database about five seconds after the banner (measured 2026-11-29: three notifications sent
/// two seconds apart all landed in one write five seconds after the last), and the write itself is
/// the only sign there is; this is how long the island takes to notice it. It is a quarter of a
/// second rather than the tenth it was: the system's own five seconds dominate the wait, so the
/// difference cannot be seen, while the file stamps are read two and a half times a second
/// instead of eight (measured 2026-11-29: the whole idle load is a few tenths of a percent).
const TOUCH_INTERVAL: Duration = Duration::from_millis(250);
/// How often the files are looked at while the console is quiet — the screen locked or the display
/// asleep. A delivery still lands within a second of the user coming back, and the machine is not
/// woken four times a second while nobody is there.
const QUIET_INTERVAL: Duration = Duration::from_secs(1);
/// How long a read waits while the files have not changed at all: the fallback behind the stamp, in
/// case a delivery ever lands without touching either file.
const IDLE_READ_INTERVAL: Duration = Duration::from_secs(5);
/// How soon a read is retried after a failure that is not a permission problem; a database that was
/// mid-write is readable moments later, and waiting seconds over that is what makes a delivery late.
const RETRY_INTERVAL: Duration = Duration::from_millis(400);
/// While the database cannot be read (Full Disk Access has not been granted). Granting it needs an
/// app restart, so this only picks up a database that becomes readable again on its own.
const BLOCKED_INTERVAL: Duration = Duration::from_secs(10);
/// How long the listener waits between wakes while both switches are off.
const IDLE_INTERVAL: Duration = Duration::from_secs(1);

const MAIN_WINDOW_LABEL: &str = "main";
const QQ_EVENT: &str = "qq-notifications-changed";
const WECHAT_EVENT: &str = "wechat-reminder-changed";

static SERVICE: OnceLock<Arc<Service>> = OnceLock::new();

pub(super) struct Service {
    app: AppHandle,
    state: Mutex<State>,
    wake: mpsc::SyncSender<()>,
    stopping: AtomicBool,
}

impl Service {
    pub(super) fn state(&self) -> Result<std::sync::MutexGuard<'_, State>, String> {
        self.state.lock().map_err(|_| "消息提醒状态不可用。".to_string())
    }

    fn wake(&self) {
        let _ = self.wake.try_send(());
    }

    /// Wakes the listener: a switch or a clear may need an immediate read.
    pub(super) fn request_wake(&self) {
        self.wake();
    }

    fn window_visible(&self) -> bool {
        self.app
            .get_webview_window(MAIN_WINDOW_LABEL)
            .is_some_and(|window| window.is_visible().unwrap_or(false))
    }

    pub(super) fn publish_qq(&self, snapshot: QQSnapshot, newest_id: Option<String>) {
        let event = serde_json::json!({
            "snapshot": snapshot,
            "newestId": newest_id,
            "windowVisible": self.window_visible(),
        });
        let _ = self.app.emit_to(crate::settings_window::WINDOW_LABEL, QQ_EVENT, event.clone());
        let _ = self.app.emit_to(MAIN_WINDOW_LABEL, QQ_EVENT, event);
    }

    /// The settings window never receives the messages themselves, like the Windows module.
    pub(super) fn publish_wechat(&self, snapshot: WeChatSnapshot) {
        let visible = self.window_visible();
        let mut preferences = snapshot.clone();
        preferences.clear_messages();
        let _ = self.app.emit_to(
            crate::settings_window::WINDOW_LABEL,
            WECHAT_EVENT,
            serde_json::json!({"snapshot": preferences, "windowVisible": visible}),
        );
        let _ = self.app.emit_to(
            MAIN_WINDOW_LABEL,
            WECHAT_EVENT,
            serde_json::json!({"snapshot": snapshot, "windowVisible": visible}),
        );
    }

}

pub(crate) fn init(app: &AppHandle) -> Result<(), String> {
    if SERVICE.get().is_some() {
        return Ok(());
    }
    let (wake, receiver) = mpsc::sync_channel(1);
    let service = Arc::new(Service {
        app: app.clone(),
        state: Mutex::new(State::default()),
        wake,
        stopping: AtomicBool::new(false),
    });
    SERVICE
        .set(service.clone())
        .map_err(|_| "macOS 消息提醒服务已启动。".to_string())?;
    thread::Builder::new()
        .name("mac-notifications".into())
        .spawn(move || monitor(service, receiver))
        .map(|_| ())
        .map_err(|error| format!("无法启动 macOS 消息提醒监听：{error}"))
}

pub(crate) fn shutdown() {
    if let Some(service) = SERVICE.get() {
        service.stopping.store(true, Ordering::Release);
        service.wake();
    }
}

pub(super) fn service() -> Result<&'static Arc<Service>, String> {
    SERVICE.get().ok_or_else(|| "消息提醒服务尚未就绪。".to_string())
}

/// Reads the database while either switch is on and publishes what changed. Both switches off
/// parks the thread on the wake channel so an idle island does not read anything at all.
fn monitor(service: Arc<Service>, receiver: mpsc::Receiver<()>) {
    let mut watch = Watch::default();
    loop {
        if service.stopping.load(Ordering::Acquire) {
            return;
        }
        let watching = service.state().is_ok_and(|state| state.watching());
        let interval = if watching { watch.poll(&service) } else { IDLE_INTERVAL };
        match receiver.recv_timeout(interval) {
            Err(mpsc::RecvTimeoutError::Disconnected) => return,
            Err(mpsc::RecvTimeoutError::Timeout) | Ok(()) => {}
        }
    }
}

/// What the listener remembers between two polls: how the database looked when it was last read and
/// when that was, so a database that changed is read at once and an unchanged one only now and then.
#[derive(Default)]
struct Watch {
    read_stamp: Option<reader::Stamp>,
    read_at: Option<Instant>,
    /// What each notification looked like when it was last reported, by record id.
    seen: Option<HashMap<i64, reader::Fingerprint>>,
    /// The last payload failure the log was told about, so one that keeps failing says so once.
    record_error: Option<String>,
}

impl Watch {
    /// One look at the database, publishing what the read changed. Returns how long to wait before
    /// looking again.
    fn poll(&mut self, service: &Service) -> Duration {
        // The stamp is read before the read itself: a delivery that lands in between is then still
        // waiting at the next look, instead of sitting unnoticed until the idle read comes around.
        let stamp = reader::stamp();
        if self.settled(stamp) {
            return touch_interval();
        }
        let entries = match reader::current() {
            Ok(entries) => entries,
            Err(failure) => return report_failure(service, failure),
        };
        self.settle(stamp);
        let mut records = self.changed(&entries);
        arrival_order(&mut records);
        publish(service, &records)
    }

    /// The notifications that are new or were replaced since the last look. The first look of a run
    /// adopts what the database already holds, so a launch never replays the history on screen.
    fn changed(&mut self, entries: &[reader::Entry]) -> Vec<Record> {
        let first = self.seen.is_none();
        let previous = self.seen.take().unwrap_or_default();
        let mut seen = HashMap::with_capacity(entries.len());
        let mut records = Vec::new();
        for entry in entries {
            if first || previous.get(&entry.id) == Some(&entry.fingerprint) {
                seen.insert(entry.id, entry.fingerprint);
                continue;
            }
            match reader::delivery(entry.id) {
                Ok(Some(record)) => {
                    seen.insert(entry.id, entry.fingerprint);
                    records.push(record);
                }
                // Cleared in between, or not a notification the island reports: nothing to show.
                Ok(None) => {
                    seen.insert(entry.id, entry.fingerprint);
                }
                // Left out of `seen` so the next look reads this one again instead of dropping it.
                Err(failure) => self.report_record_failure(&failure),
            }
        }
        self.seen = Some(seen);
        records
    }

    /// A payload that could not be read is left for the next look, and told to the log once so a
    /// message that never shows up can be explained afterwards.
    fn report_record_failure(&mut self, failure: &Failure) {
        let error = failure_report(failure);
        if self.record_error.as_deref() == Some(error.as_str()) {
            return;
        }
        crate::app_log::event(
            crate::app_log::Category::Messages,
            "read",
            &[("state", "record_failed"), ("error", &error)],
        );
        self.record_error = Some(error);
    }

    /// Whether the database can be left alone until the idle read: it was read from this same stamp
    /// moments ago, so nothing can have been delivered since.
    fn settled(&self, stamp: Option<reader::Stamp>) -> bool {
        self.read_stamp == stamp && self.read_at.is_some_and(|at| at.elapsed() < IDLE_READ_INTERVAL)
    }

    fn settle(&mut self, stamp: Option<reader::Stamp>) {
        self.read_stamp = stamp;
        self.read_at = Some(Instant::now());
    }
}

/// Puts one read into arrival order, oldest first. The database lists rows by record id, and on
/// macOS that is not the order the notifications were delivered in: one write can hold a burst
/// whose ids interleave freely (measured 2026-11-29: the ten messages of one burst came back by id
/// as 6, 9, 2, 4, 7, 10, 5, 3, 1, 8, which put "6" on top of the island's list and in the preview
/// while "10" was the newest). Every list is built by putting each applied record on top, so a
/// batch is applied oldest first; ties keep the database's own order.
pub(super) fn arrival_order(records: &mut [Record]) {
    records.sort_by_key(|record| record.received_at);
}

/// Publishes what a successful read changed. Returns how long to wait before the next read.
fn publish(service: &Service, records: &[Record]) -> Duration {
    let mut health_changed = false;
    let mut newest_qq = None;
    let mut qq_changed = false;
    let mut wechat_changed = false;
    if let Ok(mut state) = service.state() {
        health_changed |= state.set_health(Health::ready());
        for record in records {
            let delivery = state.record(record.clone());
            // The batch is applied oldest first, so the last reminder seen is the newest one.
            if let Some(id) = delivery.newest_qq {
                newest_qq = Some(id);
            }
            qq_changed |= delivery.qq_changed;
            wechat_changed |= delivery.wechat_changed;
        }
        if health_changed {
            drop(state);
            log_ready();
            publish_both(service);
        } else {
            let qq = qq_changed.then(|| state.qq_snapshot());
            let wechat = wechat_changed.then(|| state.wechat_snapshot());
            drop(state);
            if let Some(snapshot) = qq {
                service.publish_qq(snapshot, newest_qq);
            }
            if let Some(snapshot) = wechat {
                service.publish_wechat(snapshot);
            }
        }
    }
    records.iter().for_each(log_delivery);
    touch_interval()
}

/// How long to wait before looking at the database again. A locked screen or a sleeping display
/// means the user is not there to read the message: the island takes its time, and the answer is
/// cached, so asking costs nothing.
fn touch_interval() -> Duration {
    if crate::platform::power::console_quiet() {
        QUIET_INTERVAL
    } else {
        TOUCH_INTERVAL
    }
}

fn report_failure(service: &Service, failure: Failure) -> Duration {
    let error = failure_report(&failure);
    let changed = service
        .state()
        .is_ok_and(|mut state| state.set_health(failure_health(&failure, error.clone())));
    if changed {
        crate::app_log::event(
            crate::app_log::Category::Messages,
            "read",
            &[
                ("state", if failure.is_blocked() { "blocked" } else { "failed" }),
                ("error", &error),
            ],
        );
        publish_both(service);
    }
    if failure.is_blocked() { BLOCKED_INTERVAL } else { RETRY_INTERVAL }
}

fn log_ready() {
    crate::app_log::event(crate::app_log::Category::Messages, "read", &[("state", "allowed")]);
}

/// How long a delivery took to reach the island, counted from when the system delivered it. What
/// this code adds is a stamp check and a small query; the rest is Notification Center's own commit.
fn log_delivery(record: &Record) {
    let now = SystemTime::now().duration_since(UNIX_EPOCH).map(|since| since.as_millis() as u64).unwrap_or_default();
    let lag = now.saturating_sub(record.received_at);
    crate::app_log::event(
        crate::app_log::Category::Messages,
        "delivered",
        &[("source", record.source.name()), ("lag_ms", &lag.to_string())],
    );
}

/// Both snapshots changed together, so both events go out together.
pub(super) fn publish_both(service: &Service) {
    let Ok(state) = service.state() else {
        return;
    };
    let (qq, wechat) = (state.qq_snapshot(), state.wechat_snapshot());
    drop(state);
    service.publish_qq(qq, None);
    service.publish_wechat(wechat);
}

/// The health a failed read records: Full Disk Access is a permission the user can grant, anything
/// else is a plain failure.
pub(super) fn failure_health(failure: &Failure, error: String) -> Health {
    if failure.is_blocked() {
        Health::blocked(error)
    } else {
        Health::failed(error)
    }
}

/// What the settings page shows for a failed read: the hint plus the system's own reason.
pub(super) fn failure_report(failure: &Failure) -> String {
    let (summary, detail) = failure.message();
    if detail.is_empty() {
        summary.to_string()
    } else {
        format!("{summary}（{detail}）")
    }
}

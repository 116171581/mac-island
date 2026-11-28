//! The listener: follows Notification Center, keeps the snapshots and pushes the events.

use std::{
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc, Arc, Mutex, OnceLock,
    },
    thread,
    time::Duration,
};

use tauri::{AppHandle, Emitter, Manager};

use super::{
    reader::{self, Failure},
    state::{Health, QQSnapshot, State, WeChatSnapshot},
};

/// How often the database is looked at while a switch is on. Deliveries land in the database right
/// after the banner appears, so a second is quick enough to feel immediate.
const WATCH_INTERVAL: Duration = Duration::from_millis(1_000);
/// While the database cannot be read (Full Disk Access has not been granted). Granting it needs an
/// app restart, so this only picks up a database that becomes readable again on its own.
const BLOCKED_INTERVAL: Duration = Duration::from_secs(10);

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
    loop {
        if service.stopping.load(Ordering::Acquire) {
            return;
        }
        let watching = service.state().is_ok_and(|state| state.watching());
        let interval = if watching { poll(&service) } else { WATCH_INTERVAL };
        match receiver.recv_timeout(interval) {
            Err(mpsc::RecvTimeoutError::Disconnected) => return,
            Err(mpsc::RecvTimeoutError::Timeout) | Ok(()) => {}
        }
    }
}

/// One read, publishing whatever it changed. Returns how long to wait before the next one.
fn poll(service: &Service) -> Duration {
    let cursor = match service.state() {
        Ok(state) => state.cursor(),
        Err(_) => return BLOCKED_INTERVAL,
    };
    let Some(cursor) = cursor else {
        // First read: adopt the current head so a launch never replays the history.
        return match reader::latest_id() {
            Ok(newest) => {
                if let Ok(mut state) = service.state() {
                    state.set_cursor(newest);
                }
                WATCH_INTERVAL
            }
            Err(failure) => report_failure(service, failure),
        };
    };
    let (records, scanned) = match reader::after(cursor) {
        Ok(read) => read,
        Err(failure) => return report_failure(service, failure),
    };

    let mut health_changed = false;
    let mut newest_qq = None;
    let mut qq_changed = false;
    let mut wechat_changed = false;
    if let Ok(mut state) = service.state() {
        state.set_cursor(scanned);
        health_changed |= state.set_health(Health::ready());
        for record in records {
            let delivery = state.record(record);
            newest_qq = newest_qq.or(delivery.newest_qq);
            qq_changed |= delivery.qq_changed;
            wechat_changed |= delivery.wechat_changed;
        }
        if health_changed {
            drop(state);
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
    WATCH_INTERVAL
}

fn report_failure(service: &Service, failure: Failure) -> Duration {
    let error = failure_report(&failure);
    let changed = service
        .state()
        .is_ok_and(|mut state| state.set_health(failure_health(&failure, error)));
    if changed {
        publish_both(service);
    }
    BLOCKED_INTERVAL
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

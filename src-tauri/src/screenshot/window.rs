//! 截图覆盖层窗口：按下快捷键时铺满光标所在显示器。
//!
//! 一次截图的顺序：
//! 1. 快捷键线程立刻冻结整块显示器（`frame::freeze`，几十毫秒），此时覆盖层一定是隐藏的；
//! 2. UI 线程把常驻的隐藏覆盖层定位到这块显示器，发 `screenshot-arm`；
//! 3. 页面取走冻结帧画好，调 `screenshot_activate` 显示并抢焦点。
//!
//! macOS 的差异集中在「抢前台」：AppKit 只要 `NSApp` 激活、窗口 make key，
//! 没有 Windows 的 SetForegroundWindow 限制，所以这里直接用 Tauri 的聚焦路径。
//!
//! 覆盖层在插件启用后预先创建并一直保留：冷启动一个 WebView 要大半秒，
//! 每次截图都现建就做不到「按下即出」。空闲时它只是一个隐藏窗口，画面像素在页面里释放。

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager, WebviewUrl, WebviewWindow, WebviewWindowBuilder};

use super::frame::ArmPayload;

/// 窗口 label，同时也是 `?window=` 参数值（对外契约，不要改）。
pub(crate) const WINDOW_LABEL: &str = "screenshot";

/// 通知前端「冻结帧已就绪」的事件名，载荷是 [`ArmPayload`]。
pub const ARM_EVENT: &str = "screenshot-arm";
/// 截图期间按下 Esc（Windows 的原生热键转发；macOS 由页面自身的键盘事件处理）。
#[cfg(windows)]
pub const ESCAPE_EVENT: &str = "screenshot-escape";

static SESSION: super::session::CaptureSession = super::session::CaptureSession::new();
static RESTORE_MAIN: AtomicBool = AtomicBool::new(false);
static READY: AtomicBool = AtomicBool::new(false);
static SHOWN_ID: AtomicU64 = AtomicU64::new(0);
/// 页面还没加载完时先存着，`screenshot_ready` 取走。
static PENDING: Mutex<Option<ArmPayload>> = Mutex::new(None);

fn build(app: &AppHandle) -> Result<WebviewWindow, String> {
    READY.store(false, Ordering::Release);
    // 注意：URL 里只能有 window=screenshot 这一个查询参数。
    // 额外参数会让资产解析丢掉查询串，页面就会退化成小岛、收不到快捷键事件。
    let window = WebviewWindowBuilder::new(app, WINDOW_LABEL, WebviewUrl::App("index.html?window=screenshot".into()))
        .decorations(false)
        // 不透明：整屏画面由页面自己画，透明窗口在 WebKit 上不会合成点击区域。
        .transparent(false)
        .background_color(tauri::window::Color(0, 0, 0, 255))
        .always_on_top(true)
        .skip_taskbar(true)
        .resizable(false)
        .shadow(false)
        .focused(false)
        .visible(false)
        .build()
        .map_err(|error| format!("无法创建截图窗口：{error}"))?;
    if let Ok(handle) = crate::platform::window::handle(&window) {
        // 小岛玻璃背景用屏幕采集取画面，别把截图覆盖层也取进去。
        crate::platform::desktop_duplication::exclude_from_capture(handle, true);
        crate::platform::window::disable_show_animation(handle);
    }
    Ok(window)
}

/// 插件启用后在后台预建覆盖层，第一次截图也不用等 WebView 冷启动。
pub(crate) fn prewarm(app: &AppHandle) {
    let handle = app.clone();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(Duration::from_millis(1500)).await;
        let inner = handle.clone();
        let _ = handle.run_on_main_thread(move || {
            if super::runtime::enabled() && inner.get_webview_window(WINDOW_LABEL).is_none() {
                if let Err(error) = build(&inner) { eprintln!("failed to prewarm the screenshot window: {error}"); }
            }
        });
    });
}

/// 打开覆盖层。截图进行中或正在关闭时再按直接忽略，不排队。
pub(crate) fn show_overlay(app: &AppHandle) -> Result<(), String> {
    open(app)
}

/// 打开覆盖层并冻结屏幕。
fn open(app: &AppHandle) -> Result<(), String> {
    super::runtime::require_enabled()?;
    // macOS：没有「屏幕录制」权限时抓屏只会拿到壁纸，先要权限并把原因回给调用方。
    crate::platform::desktop_duplication::ensure_screen_capture_permission()?;
    let Some(id) = SESSION.open() else { return Ok(()) };
    // Freeze on this (hotkey) thread while the overlay is still hidden, so the frame
    // cannot contain the capture UI itself.
    let frozen = crate::platform::window::cursor_monitor_rect()
        .ok_or_else(|| "找不到可用的显示器".to_string())
        .and_then(|monitor| super::frame::freeze(id, (monitor.left, monitor.top, monitor.right, monitor.bottom)));
    let payload = match frozen {
        Ok(payload) => payload,
        Err(error) => {
            if SESSION.begin_close(id) { SESSION.finish_close(id); }
            return Err(error);
        }
    };
    if SESSION.active_id() != Some(id) {
        super::frame::discard(id);
        return Ok(());
    }
    let handle = app.clone();
    app.run_on_main_thread(move || {
        if let Err(error) = arm(&handle, payload) {
            abort(&handle, id);
            eprintln!("failed to prepare screenshot window: {error}");
        }
    }).map_err(|error| {
        super::frame::discard(id);
        if SESSION.begin_close(id) { SESSION.finish_close(id); }
        error.to_string()
    })?;
    watchdog(app, id);
    Ok(())
}

/// UI 线程：定位覆盖层并通知页面。页面还没加载好时由 `screenshot_ready` 补发。
fn arm(app: &AppHandle, mut payload: ArmPayload) -> Result<(), String> {
    super::runtime::require_enabled()?;
    if SESSION.active_id() != Some(payload.id) { return Ok(()); }
    let window = match app.get_webview_window(WINDOW_LABEL) {
        Some(window) => window,
        None => build(app)?,
    };
    position_on_monitor(&window, &payload)?;
    payload.scale = window.scale_factor().map_err(|error| error.to_string())?;
    if READY.load(Ordering::Acquire) {
        window.emit(ARM_EVENT, payload).map_err(|error| format!("无法通知截图窗口：{error}"))?;
    } else if let Ok(mut pending) = PENDING.lock() {
        *pending = Some(payload);
    }
    Ok(())
}

/// 页面必须很快显示出来；一直不显示（WebView 卡住、页面出错）就结束这次会话，
/// 否则后面的快捷键都会被当成「截图进行中」吞掉。
fn watchdog(app: &AppHandle, id: u64) {
    let handle = app.clone();
    tauri::async_runtime::spawn(async move {
        // 冷启动的 WebView 也要在这个时间内加载完。
        tokio::time::sleep(Duration::from_secs(6)).await;
        let inner = handle.clone();
        let _ = handle.run_on_main_thread(move || {
            if SESSION.active_id() == Some(id) && SHOWN_ID.load(Ordering::Acquire) != id {
                abort(&inner, id);
            }
        });
    });
}

/// 放弃这次会话：隐藏窗口、丢掉画面。UI 线程调用。
fn abort(app: &AppHandle, id: u64) {
    if !SESSION.begin_close(id) { return; }
    let overlay = app.get_webview_window(WINDOW_LABEL);
    let _ = hide_overlay(app, overlay.as_ref(), id);
    if !READY.load(Ordering::Acquire) {
        if let Some(window) = overlay { let _ = window.destroy(); }
    }
    SESSION.finish_close(id);
}

fn hide_overlay(app: &AppHandle, overlay: Option<&WebviewWindow>, _id: u64) -> Result<(), String> {
    super::frame::clear();
    if let Ok(mut pending) = PENDING.lock() { *pending = None; }
    restore_main(app);
    if let Some(view) = overlay {
        if let Err(error) = view.hide() {
            view.destroy().map_err(|destroy| format!("无法隐藏截图窗口：{error}；无法销毁窗口：{destroy}"))?;
        }
    }
    Ok(())
}

fn restore_main(app: &AppHandle) {
    if RESTORE_MAIN.swap(false, Ordering::AcqRel) {
        if let Some(main) = app.get_webview_window("main") { let _ = main.show(); }
    }
}

/// 页面加载完成的握手；返回页面加载期间到达的那次截图。
#[tauri::command]
pub(crate) fn screenshot_ready(window: WebviewWindow) -> Result<Option<ArmPayload>, String> {
    if window.label() != WINDOW_LABEL { return Err("无效的截图窗口。".into()); }
    READY.store(true, Ordering::Release);
    let pending = PENDING.lock().map_err(|error| error.to_string())?.take();
    Ok(pending.filter(|payload| super::runtime::enabled() && SESSION.active_id() == Some(payload.id)))
}

/// 取走冻结帧：`[宽 u32 LE][高 u32 LE][RGBA...]`。走 `ipc::Response` 直接回二进制。
#[tauri::command]
pub(crate) async fn screenshot_frame(id: u64) -> Result<tauri::ipc::Response, String> {
    tauri::async_runtime::spawn_blocking(move || super::frame::take(id))
        .await
        .map_err(|error| format!("读取截图画面失败：{error}"))?
        .map(tauri::ipc::Response::new)
}

pub(crate) fn destroyed() {
    READY.store(false, Ordering::Release);
    if let Ok(mut pending) = PENDING.lock() { *pending = None; }
    super::frame::clear();
    if let Some(id) = SESSION.active_id() {
        super::scroll_capture::cancel(id);
    }
    SESSION.invalidate();
}

pub(crate) async fn shutdown(app: &AppHandle) -> Result<(), String> {
    let handle = app.clone();
    let (sender, receiver) = std::sync::mpsc::channel();
    app.run_on_main_thread(move || {
        if let Some(id) = SESSION.active_id() {
            let _ = hide_overlay(&handle, handle.get_webview_window(WINDOW_LABEL).as_ref(), id);
        }
        destroyed();
        restore_main(&handle);
        let mut errors = Vec::new();
        for (label, window) in handle.webview_windows() {
            if label == WINDOW_LABEL || label.starts_with("pinned-image-") || super::scroll_capture::owns_window(&label) {
                if let Err(error) = window.destroy() { errors.push(error.to_string()); }
            }
        }
        let _ = sender.send(if errors.is_empty() { Ok(()) } else { Err(errors.join("; ")) });
    }).map_err(|error| error.to_string())?;
    tauri::async_runtime::spawn_blocking(move || receiver.recv_timeout(Duration::from_secs(5)))
        .await.map_err(|error| error.to_string())?.map_err(|error| error.to_string())?
}

/// 把窗口铺到冻结的那块显示器上。还在同一块屏上就什么都不做：
/// 进出全屏会恢复旧位置，可能露出一帧没画好的 WebView。
fn position_on_monitor(window: &WebviewWindow, payload: &ArmPayload) -> Result<(), String> {
    let position = tauri::PhysicalPosition::new(payload.x, payload.y);
    let size = tauri::PhysicalSize::new(payload.width, payload.height);
    if window.is_fullscreen().unwrap_or(false)
        && window.inner_position().ok() == Some(position)
        && window.inner_size().ok() == Some(size) {
        return Ok(());
    }
    window.set_fullscreen(false).map_err(|error| error.to_string())?;
    window.set_position(position).map_err(|error| error.to_string())?;
    window.set_size(size).map_err(|error| error.to_string())?;
    window.set_fullscreen(true).map_err(|error| error.to_string())?;
    // 切换全屏可能把窗口带出来；画面还没提交，先保持隐藏。
    window.hide().map_err(|error| error.to_string())?;
    Ok(())
}

/// 覆盖层所在显示器的物理矩形；长截图用它校验选区（Windows 构建使用）。
#[cfg(windows)]
pub(super) fn screen_bounds(window: &WebviewWindow) -> Result<[i64; 4], String> {
    let hwnd = crate::platform::window::handle(window)?;
    let rect = crate::platform::window::monitor_rect(hwnd).ok_or("找不到截图显示器")?;
    Ok([rect.left.into(), rect.top.into(), (rect.right - rect.left).into(), (rect.bottom - rect.top).into()])
}

/// 页面画好冻结帧后调用：显示覆盖层并抢到前台。
#[tauri::command]
pub async fn screenshot_activate(window: WebviewWindow, id: Option<u64>) -> Result<(), String> {
    if window.label() != WINDOW_LABEL { return Err("无效的截图窗口。".into()); }
    let Some(id) = id.or_else(|| SESSION.active_id()) else { return Ok(()) };
    activate(window, id).await
}

pub(super) async fn activate(window: WebviewWindow, id: u64) -> Result<(), String> {
    for attempt in 0..8 {
        let overlay = window.clone();
        let (sender, receiver) = std::sync::mpsc::channel();
        window.run_on_main_thread(move || {
            if SESSION.active_id() != Some(id) {
                let _ = sender.send(Ok(true));
                return;
            }
            let result = (|| {
                if attempt == 0 {
                    if let Some(main) = overlay.app_handle().get_webview_window("main") {
                        if main.is_visible().unwrap_or(false) { RESTORE_MAIN.store(true, Ordering::Release); let _ = main.hide(); }
                    }
                    overlay.show().map_err(|error| error.to_string())?;
                    let _ = overlay.set_always_on_top(true);
                    SHOWN_ID.store(id, Ordering::Release);
                }
                // AppKit 的聚焦就是 NSApp 激活加 make key：让 Tauri 走它自己的路径。
                let _ = crate::system::window_focus::focus_window(&overlay);
                let view: &tauri::Webview = overlay.as_ref();
                view.set_focus().map_err(|error| error.to_string())?;
                let reply = sender.clone();
                overlay.eval_with_callback(
                    "(() => { document.querySelector('.screenshot-overlay')?.focus({preventScroll:true}); return document.hasFocus(); })()",
                    move |result| { let _ = reply.send(Ok(result == "true")); },
                ).map_err(|error| error.to_string())?;
                Ok::<_, String>(None)
            })();
            match result {
                Ok(Some(focused)) => { let _ = sender.send(Ok(focused)); }
                Err(error) => { let _ = sender.send(Err(error)); }
                Ok(None) => {}
            }
        }).map_err(|error| error.to_string())?;
        let focused = tauri::async_runtime::spawn_blocking(move || receiver.recv_timeout(Duration::from_secs(2)))
            .await.map_err(|error| error.to_string())?.map_err(|error| error.to_string())??;
        if focused {
            return Ok(());
        }
        tokio::time::sleep(Duration::from_millis(30)).await;
    }
    Err("无法激活截图窗口，请重新触发截图。".into())
}

/// 抓完 / 取消后收起覆盖层（旧名字，和 `screenshot_dismiss` 相同）。
#[tauri::command]
pub async fn screenshot_close(window: WebviewWindow) -> Result<(), String> {
    screenshot_dismiss(window, None).await
}

/// 收起覆盖层并恢复小岛本体。无论会话处于什么状态都要收起，不能留下关不掉的全屏层。
#[tauri::command]
pub async fn screenshot_dismiss(window: WebviewWindow, id: Option<u64>) -> Result<(), String> {
    if window.label() != WINDOW_LABEL { return Err("无效的截图窗口。".into()); }
    let Some(id) = id.or_else(|| SESSION.active_id()) else { return Ok(()) };
    dismiss(window, id).await
}

/// 正在进行的截图会话；长截图（Windows）据此判断采集是否仍属于当前覆盖层。
#[cfg(windows)]
pub(super) fn active_capture() -> Option<u64> { SESSION.active_id() }

pub(super) async fn dismiss(window: WebviewWindow, id: u64) -> Result<(), String> {
    if !SESSION.begin_close(id) { return Ok(()); }
    let (sender, receiver) = std::sync::mpsc::channel();
    let overlay = window.clone();
    let dispatched = window.run_on_main_thread(move || {
        if !SESSION.is_closing(id) { let _ = sender.send(Ok(())); return; }
        let hidden = hide_overlay(overlay.app_handle(), Some(&overlay), id);
        let _ = sender.send(hidden);
    });
    let result = match dispatched {
        Ok(()) => tauri::async_runtime::spawn_blocking(move || {
            let hidden = receiver.recv_timeout(Duration::from_secs(2))
                .map_err(|error| format!("等待截图窗口隐藏失败：{error}"))?;
            // 等合成器把隐藏画上屏，下一次冻结帧里才不会残留覆盖层。
            crate::platform::desktop_duplication::wait_for_compositor();
            hidden
        }).await.map_err(|error| error.to_string()).and_then(|result| result),
        Err(error) => Err(error.to_string()),
    };
    SESSION.finish_close(id);
    result
}

#[tauri::command]
pub(crate) async fn screenshot_failed(window: WebviewWindow, id: u64, title: String, message: String) -> Result<(), String> {
    use tauri_plugin_dialog::DialogExt;
    if window.label() != WINDOW_LABEL { return Err("无效的截图窗口。".into()); }
    if SESSION.active_id() != Some(id) { return Ok(()); }
    let app = window.app_handle().clone();
    dismiss(window, id).await?;
    // A new capture can already be in progress when the old close finishes.
    if SESSION.active_id().is_none() {
        app.dialog().message(message.chars().take(2000).collect::<String>())
            .title(title.chars().take(100).collect::<String>()).kind(tauri_plugin_dialog::MessageDialogKind::Error).show(|_| {});
    }
    Ok(())
}

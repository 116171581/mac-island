//! 长截图（滚动拼接）在 macOS 上的桩实现。
//!
//! Windows 版靠窗口区域开洞（`screenshot_region`）让鼠标滚轮落到下面的窗口，
//! 再用低级钩子观察滚动量；macOS 没有等价的逐区域事件穿透，
//! 需要一套独立的 AppKit 方案（悬浮工具条窗口 + 忽略鼠标事件的采集层）。
//! 在那之前这里保留与 Windows 相同的命令与内部接口：
//! 命令一律返回「暂不支持」，前端在 macOS 上不显示长截图入口。

/// 与 Windows 版一致的进度载荷类型，命令返回 Err 前不会被构造。
#[derive(Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Progress {
    capture_id: u64,
    width: u32,
    height: u64,
    revision: u64,
    previews: Vec<super::document_store::Tile>,
}

#[derive(Clone, Copy, PartialEq, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Action { Edit, Save, Cancel, Complete }

const UNAVAILABLE: &str = "长截图暂不支持 macOS（Long capture is not supported on macOS yet）。";

/// 请求一次滚动采集；macOS 上直接说明不可用。
#[tauri::command]
pub(crate) async fn screenshot_scroll_start(
    overlay: tauri::WebviewWindow, capture_id: u64, rect: [i32; 4], annotations: String,
) -> Result<Progress, String> {
    let _ = (overlay, capture_id, rect, annotations);
    Err(UNAVAILABLE.to_string())
}

/// 处理采集中的完成/取消；macOS 上没有进行中的采集。
#[tauri::command]
pub(crate) fn screenshot_scroll_control(
    overlay: tauri::WebviewWindow, capture_id: u64, action: Action,
) -> Result<(), String> {
    let _ = (overlay, capture_id, action);
    Err(UNAVAILABLE.to_string())
}

/// 结束采集中的长截图；macOS 上不会有，返回 false。
pub(super) fn cancel(_capture_id: u64) -> bool {
    false
}

/// 当前长截图文档的 id；macOS 上不存在文档窗口。
pub(super) fn active_id() -> Result<String, String> {
    Err("采集已结束".to_string())
}

/// macOS 构建不会创建长截图文档窗口。
pub(super) fn owns_window(_label: &str) -> bool { false }

/// 文档窗口销毁时的清理；macOS 上没有文档窗口。
pub(crate) fn destroyed(_label: &str) {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn long_capture_reports_unavailable_and_keeps_the_session_idle() {
        assert!(!cancel(7), "there is never a live capture to cancel");
        assert!(active_id().is_err());
        assert!(!owns_window("screenshot-document-1"));
    }
}

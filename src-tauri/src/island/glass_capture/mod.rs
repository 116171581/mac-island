//! The glass materials' live backdrop: what is behind the island right now, blurred
//! (docs/investigations/glass-live-backdrop.md). Each platform answers with the way it can do
//! that, and `start_glass_capture` says which one the page got: Windows hands it a blurred picture
//! over a channel (`capture`, backdrop.rs), macOS blurs behind the window itself (`native`,
//! mac/vibrancy.rs) so the page only has to say where the island is. Where the window server
//! cannot leave our window out of a capture the material stays a tint (`unsupported`).

use serde::Deserialize;
use tauri::{
    ipc::{Channel, InvokeResponseBody},
    AppHandle,
};

/// The Windows capture engine. macOS blurs behind the window itself, so nothing here calls it
/// there: it is kept compiling, with its tests, as the one tree both platforms build from.
#[cfg_attr(target_os = "macos", allow(dead_code))]
mod backdrop;

/// What `start_glass_capture` answers with (`capture` and `unsupported` are the Windows answers;
/// macOS always has a native backdrop), named here because both platforms answer the same three.
const NATIVE: &str = "native";
#[cfg_attr(target_os = "macos", allow(dead_code))]
const CAPTURE: &str = "capture";
#[cfg_attr(target_os = "macos", allow(dead_code))]
const UNSUPPORTED: &str = "unsupported";

/// The region behind the island, in physical pixels from the window's top-left corner.
/// Matches GlassCaptureRegion in src/windows/island/api.ts.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct GlassCaptureRegion {
    left: i32,
    top: i32,
    width: i32,
    height: i32,
}

/// The island's own box in its window, in points from its top-left corner, with the island's corner
/// radii: what the native backdrop is sized and shaped by. Matches GlassBackdropRegion in
/// src/windows/island/api.ts.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct GlassBackdropRegion {
    left: f64,
    top: f64,
    width: f64,
    height: f64,
    radius_top: f64,
    radius_bottom: f64,
}

/// Starts the live backdrop. The answer says how the page gets it: `native` (the system blurs behind
/// the window; the page only sends the island's box, `set_glass_backdrop_region`) or `capture`
/// (frames arrive on `on_frame`, `set_glass_capture_region`). `unsupported`: neither is available,
/// the glass stays a tint.
#[tauri::command]
pub fn start_glass_capture(app: AppHandle, on_frame: Channel<InvokeResponseBody>) -> Result<String, String> {
    #[cfg(target_os = "macos")]
    {
        let _ = (app, on_frame);
        Ok(NATIVE.to_string())
    }
    #[cfg(not(target_os = "macos"))]
    {
        backdrop::start(app, on_frame).map(|supported| {
            let mode = if supported { CAPTURE } else { UNSUPPORTED };
            mode.to_string()
        })
    }
}

/// Where the island is in its window, and how strong the blur; `None` pauses (tucked). The capture
/// path only: the native backdrop takes the island's own box (`set_glass_backdrop_region`).
#[tauri::command]
pub fn set_glass_capture_region(region: Option<GlassCaptureRegion>, blur: u8) {
    #[cfg(not(target_os = "macos"))]
    backdrop::set_region(region, blur);
    #[cfg(target_os = "macos")]
    let _ = (region, blur);
}

/// Where the island's own box is, for the native backdrop: its frame, its corner radii and the blur
/// strength. `None` when there is nothing to blur behind (the island tucked away). False where the
/// platform has no native backdrop, so the page knows the box was not used.
#[tauri::command]
pub fn set_glass_backdrop_region(
    app: AppHandle,
    region: Option<GlassBackdropRegion>,
    strength: u8,
    light_tone: bool,
) -> Result<bool, String> {
    #[cfg(target_os = "macos")]
    {
        let window = super::main_window(&app)?;
        let box_ = region.map(|region| crate::platform::vibrancy::IslandBox {
            left: region.left,
            top: region.top,
            width: region.width,
            height: region.height,
            radius_top: region.radius_top,
            radius_bottom: region.radius_bottom,
        });
        crate::platform::vibrancy::apply(&window, box_, strength, light_tone)
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (app, region, strength, light_tone);
        Ok(false)
    }
}

#[tauri::command]
pub fn stop_glass_capture(app: AppHandle) {
    #[cfg(target_os = "macos")]
    if let Ok(window) = super::main_window(&app) {
        crate::platform::vibrancy::clear(&window);
    }
    #[cfg(not(target_os = "macos"))]
    backdrop::stop(app);
}

/// Whether the opened island is on screen, so its backdrop stays live even while the user sits still
/// (reading a page over a video). Collapsed, the capture stops when nothing is moving.
#[tauri::command]
pub fn set_glass_capture_attention(active: bool) {
    #[cfg(not(target_os = "macos"))]
    backdrop::set_attention(active);
    #[cfg(target_os = "macos")]
    let _ = active;
}

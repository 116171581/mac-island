//! Screen capture for the glass backdrop and the screenshot tool.
//!
//! The Windows build reads DXGI desktop duplication frames on the GPU. Here each
//! request is one `CGWindowListCreateImage` capture, and the glass keeps the last
//! picture so a region can be read again without capturing twice.

use std::{thread, time::Duration};

use super::{
    coords, ffi,
    ffi::ScreenPixels,
    types::HWND,
    window,
};

/// A rectangle in physical screen pixels: left, top, right, bottom.
pub(crate) type ScreenRect = (i32, i32, i32, i32);

/// Whether two rectangles meet.
pub(crate) fn intersects(a: ScreenRect, b: ScreenRect) -> bool {
    a.0 < b.2 && b.0 < a.2 && a.1 < b.3 && b.1 < a.3
}

/// What one wait for a frame found.
pub(crate) enum Frame {
    /// Nothing new within the timeout.
    Timeout,
    /// A new frame; `touches` says whether anything changed inside the given region.
    New { touches: bool },
}

/// The region behind the island at a quarter size, rows of BGRA with no padding.
pub(crate) struct Readback {
    pub(crate) rect: ScreenRect,
    pub(crate) width: u32,
    pub(crate) height: u32,
    pub(crate) bgra: Vec<u8>,
}

/// A full-resolution region read back for screenshots.
pub(crate) struct FullReadback {
    pub(crate) rect: ScreenRect,
    pub(crate) width: u32,
    pub(crate) height: u32,
    pub(crate) bgra: Vec<u8>,
}

/// The monitor the glass watches, and its last capture.
pub(crate) struct Duplication {
    /// The monitor in physical pixels.
    pub(crate) monitor: ScreenRect,
    /// The window left out of every capture, when the caller asked for one.
    pub(crate) excluded: u32,
    last: Option<(ScreenRect, ScreenPixels)>,
    last_hash: u64,
}

/// How long one wait for a new frame sleeps between captures.
const FRAME_STEP: Duration = Duration::from_millis(16);
/// The glass reads back a quarter of the physical pixels, like the Windows mip chain.
const READ_DIVISOR: i32 = 4;

fn scaled_size(rect: ScreenRect) -> (usize, usize) {
    let width = (rect.2 - rect.0).max(1) / READ_DIVISOR;
    let height = (rect.3 - rect.1).max(1) / READ_DIVISOR;
    (usize::try_from(width).unwrap_or(1).max(1), usize::try_from(height).unwrap_or(1).max(1))
}

fn digest(pixels: &ScreenPixels) -> u64 {
    // A cheap FNV-1a over a stride of the pixels: enough to notice a change, cheap
    // enough to run several times a second.
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in pixels.bgra.iter().step_by(16) {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash ^ (pixels.bgra.len() as u64)
}

impl Duplication {
    /// Starts watching the monitor that holds `point` (physical pixels).
    pub(crate) fn open(point: (i32, i32)) -> Result<Self, String> {
        let point_rect = coords::host_to_point_rect((point.0, point.1, point.0 + 1, point.1 + 1));
        let (display, bounds) = ffi::display_for_point(point_rect.origin.x, point_rect.origin.y)
            .ok_or_else(|| "找不到该位置所在的显示器".to_string())?;
        let converted = coords::rect_to_host(bounds);
        let _ = display;
        Ok(Self {
            monitor: (converted.left, converted.top, converted.right, converted.bottom),
            excluded: 0,
            last: None,
            last_hash: 0,
        })
    }

    /// Leaves `window` out of the capture, so the glass never blurs itself.
    pub(crate) fn exclude(&mut self, window: HWND) {
        self.excluded = window.number().unwrap_or(0);
    }

    fn capture(&self, region: ScreenRect, quarter: bool) -> Option<ScreenPixels> {
        let points = coords::host_to_point_rect(region);
        if quarter {
            let (width, height) = scaled_size(region);
            ffi::capture_rect_scaled(points, width, height, self.excluded)
        } else {
            let width = usize::try_from((region.2 - region.0).max(1)).unwrap_or(1);
            let height = usize::try_from((region.3 - region.1).max(1)).unwrap_or(1);
            ffi::capture_rect_scaled(points, width, height, self.excluded)
        }
    }

    /// Waits for anything behind the island to change.
    pub(crate) fn next_frame(&mut self, timeout_ms: u32, region: ScreenRect) -> Result<Frame, String> {
        let deadline = std::time::Instant::now() + Duration::from_millis(u64::from(timeout_ms));
        loop {
            if let Some(pixels) = self.capture(region, true) {
                let hash = digest(&pixels);
                if hash != self.last_hash {
                    self.last_hash = hash;
                    self.last = Some((region, pixels));
                    return Ok(Frame::New { touches: true });
                }
            }
            if std::time::Instant::now() >= deadline {
                return Ok(Frame::Timeout);
            }
            thread::sleep(FRAME_STEP);
        }
    }

    /// Reads the region behind the island at a quarter size.
    pub(crate) fn read_region(&mut self, region: ScreenRect) -> Result<Option<Readback>, String> {
        if let Some((captured, pixels)) = self.last.as_ref() {
            if *captured == region {
                return Ok(Some(Readback {
                    rect: region,
                    width: u32::try_from(pixels.width).unwrap_or(0),
                    height: u32::try_from(pixels.height).unwrap_or(0),
                    bgra: pixels.bgra.clone(),
                }));
            }
        }
        let Some(pixels) = self.capture(region, true) else {
            return Ok(None);
        };
        self.last_hash = digest(&pixels);
        let readback = Readback {
            rect: region,
            width: u32::try_from(pixels.width).unwrap_or(0),
            height: u32::try_from(pixels.height).unwrap_or(0),
            bgra: pixels.bgra.clone(),
        };
        self.last = Some((region, pixels));
        Ok(Some(readback))
    }

    /// Whether a frame has been captured at least once.
    pub(crate) fn has_captured_frame(&self) -> bool {
        self.last.is_some()
    }

    /// Reads the region at full resolution, for screenshots.
    pub(crate) fn read_region_full(&mut self, region: ScreenRect) -> Result<Option<FullReadback>, String> {
        let Some(pixels) = self.capture(region, false) else {
            return Ok(None);
        };
        Ok(Some(FullReadback {
            rect: region,
            width: u32::try_from(pixels.width).unwrap_or(0),
            height: u32::try_from(pixels.height).unwrap_or(0),
            bgra: pixels.bgra,
        }))
    }
}

/// Waits until the compositor can be asked for pixels.
pub(crate) fn wait_for_compositor() {
    thread::sleep(Duration::from_millis(8));
}

/// Whether this process may read other applications' pixels.
///
/// macOS asks for the screen-recording permission when a process first tries to capture;
/// until it is granted a capture only yields the wallpaper, so the screenshot and the glass
/// would silently come out wrong. Ask for it the first time a capture is wanted and report
/// the missing permission instead, with the place to grant it.
pub(crate) fn ensure_screen_capture_permission() -> Result<(), String> {
    if ffi::screen_capture_allowed() {
        return Ok(());
    }
    // Shows the system prompt once per launch; the switch itself lives in System Settings.
    let _ = ffi::request_screen_capture();
    Err("需要「屏幕录制」权限才能截图：系统设置 → 隐私与安全性 → 屏幕录制，打开 fly-island 后重新启动应用。 Screen Recording permission is required: System Settings → Privacy & Security → Screen Recording."
        .to_string())
}

/// Leaves `window` out of screen captures, or puts it back in.
pub(crate) fn exclude_from_capture(window: HWND, exclude: bool) -> bool {
    let Some(pointer) = window::native_pointer(window) else {
        return false;
    };
    // `NSWindowSharingNone` (0) hides the window from captures; `NSWindowSharingReadOnly`
    // (1) is the normal state.
    let sharing: isize = if exclude { 0 } else { 1 };
    // SAFETY: `pointer` is this process's live NSWindow and the call takes a plain value.
    let _: () = unsafe { objc2::msg_send![pointer, setSharingType: sharing] };
    true
}

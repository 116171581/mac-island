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

/// The part of `region` that lies inside `monitor`.
///
/// The glass asks for the island's box plus the margin its blur reads; on a display the island is
/// attached to, that margin reaches past the edge of the screen, where the window server hands back
/// black instead of pixels. The page lays the picture out by the rectangle that comes back, so the
/// smaller one follows on its own. A region outside the monitor altogether is left alone: it is
/// then the honest answer to "what is here", and the caller clamps nothing anyway.
pub(crate) fn clamped_to_monitor(region: ScreenRect, monitor: ScreenRect) -> ScreenRect {
    let clamped = (
        region.0.max(monitor.0),
        region.1.max(monitor.1),
        region.2.min(monitor.2),
        region.3.min(monitor.3),
    );
    if clamped.2 <= clamped.0 || clamped.3 <= clamped.1 { region } else { clamped }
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
    /// How long to wait before the next capture: [`FRAME_STEP`] while the picture keeps
    /// changing, doubling up to [`FRAME_STEP_MAX`] while it does not.
    step: Duration,
    /// When that capture is due. The caller asks again every few dozen milliseconds, so the
    /// wait lives here rather than in the caller's loop.
    next: std::time::Instant,
}

/// How long one wait for a new frame sleeps between captures while the picture behind the
/// island keeps changing. The page draws at most 30 frames a second, so looking more often
/// than this only spends power.
const FRAME_STEP: Duration = Duration::from_millis(33);
/// The gap a quiet picture grows to. A capture at the display's own scale over the island's
/// window is millions of pixels, so 30 of them a second cost a whole core of a laptop for a
/// backdrop that is not moving (measured 2026-11-29 at 32% CPU).
const FRAME_STEP_MAX: Duration = Duration::from_millis(250);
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

/// The gap after one capture: the fastest rate while the picture behind the island is
/// changing, doubling up to [`FRAME_STEP_MAX`] while it stays still.
fn gap_after(step: Duration, changed: bool) -> Duration {
    if changed { FRAME_STEP } else { (step * 2).min(FRAME_STEP_MAX) }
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
            step: FRAME_STEP,
            next: std::time::Instant::now(),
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
            // The glass shows a quarter of the pixels anyway, so the capture comes at the
            // display's nominal scale instead of its own: the window server converts a
            // quarter of the pixels, and this is the picture that would be scaled down next.
            ffi::capture_rect_scaled(points, width, height, self.excluded, true)
        } else {
            let width = usize::try_from((region.2 - region.0).max(1)).unwrap_or(1);
            let height = usize::try_from((region.3 - region.1).max(1)).unwrap_or(1);
            ffi::capture_rect_scaled(points, width, height, self.excluded, false)
        }
    }

    /// Waits for anything behind the island to change.
    pub(crate) fn next_frame(&mut self, timeout_ms: u32, region: ScreenRect) -> Result<Frame, String> {
        let region = clamped_to_monitor(region, self.monitor);
        let deadline = std::time::Instant::now() + Duration::from_millis(u64::from(timeout_ms));
        loop {
            let now = std::time::Instant::now();
            if now >= self.next {
                let mut changed = false;
                if let Some(pixels) = self.capture(region, true) {
                    let hash = digest(&pixels);
                    if hash != self.last_hash {
                        self.last_hash = hash;
                        self.last = Some((region, pixels));
                        changed = true;
                    }
                }
                self.step = gap_after(self.step, changed);
                self.next = std::time::Instant::now() + self.step;
                if changed {
                    return Ok(Frame::New { touches: true });
                }
            }
            let now = std::time::Instant::now();
            if now >= deadline {
                return Ok(Frame::Timeout);
            }
            // Sleep until the next capture or the caller's deadline, whichever comes first:
            // the caller watches the island's own state between waits.
            thread::sleep(self.next.saturating_duration_since(now).min(deadline - now));
        }
    }

    /// Reads the region behind the island at a quarter size.
    pub(crate) fn read_region(&mut self, region: ScreenRect) -> Result<Option<Readback>, String> {
        let region = clamped_to_monitor(region, self.monitor);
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_region_reaching_past_the_screen_is_kept_to_the_screen() {
        let monitor = (0, 0, 1512, 982);
        // The blur's margin above an island attached to the top edge reaches past the display.
        assert_eq!(clamped_to_monitor((-80, -80, 640, 156), monitor), (0, 0, 640, 156));
        // One inside the monitor is left alone, so a still island keeps the same rectangle.
        assert_eq!(clamped_to_monitor((100, 100, 500, 300), monitor), (100, 100, 500, 300));
        // A rectangle on another monitor is not trimmed away to nothing.
        assert_eq!(clamped_to_monitor((2000, 0, 2400, 300), monitor), (2000, 0, 2400, 300));
    }

    #[test]
    fn a_still_picture_is_looked_at_less_and_less_often() {
        let mut step = FRAME_STEP;
        let mut gaps = Vec::new();
        for _ in 0..5 {
            step = gap_after(step, false);
            gaps.push(step);
        }
        assert_eq!(gaps, [66, 132, 250, 250, 250].map(Duration::from_millis));
        assert_eq!(gap_after(step, true), FRAME_STEP, "a change is caught at the fastest rate again");
    }

    #[test]
    fn the_digest_notices_a_changed_pixel() {
        let picture = |byte: usize, value: u8| {
            let mut bgra = vec![0u8; 64];
            bgra[byte] = value;
            ScreenPixels { width: 4, height: 4, bgra }
        };
        assert_eq!(digest(&picture(0, 0)), digest(&picture(0, 0)));
        assert_ne!(digest(&picture(0, 0)), digest(&picture(0, 1)));
        assert_ne!(digest(&picture(16, 0)), digest(&picture(16, 1)));
    }
}

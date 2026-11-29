import type { GlassCaptureRegion } from "./api";

/**
 * The room the capture keeps around the island, in physical pixels: the blur's own reach
 * (MAX_RADIUS in src-tauri/src/island/glass_capture.rs is 20 pixels of a quarter-size picture).
 * Without it the blur reads the edge of a too-small picture as if the screen ended there.
 */
const MARGIN = 80;

/** How long the island has to hold still before a smaller region is sent (useGlassCapture.ts). */
export const SHRINK_DELAY = 600;

/**
 * The island's own box plus {@link MARGIN}, in physical pixels from the window's top-left corner:
 * what the capture actually has to cover. The stage window is 1100×460 whatever the island's size
 * (island/geometry.rs), so capturing all of it cost the window server, the capture daemon and the
 * page twelve times the collapsed island's pixels (2026-11-29, owner: 耗电).
 */
export function captureRegionFor(box: { left: number; top: number; right: number; bottom: number }, ratio: number) {
  const scale = ratio > 0 && Number.isFinite(ratio) ? ratio : 1;
  const left = Math.round(box.left * scale) - MARGIN;
  const top = Math.round(box.top * scale) - MARGIN;
  return {
    left,
    top,
    width: Math.round(box.right * scale) + MARGIN - left,
    height: Math.round(box.bottom * scale) + MARGIN - top,
  };
}

/** Whether a capture of `outer` already shows everything `inner` would. */
export function regionCovers(outer: GlassCaptureRegion, inner: GlassCaptureRegion) {
  return (
    outer.left <= inner.left &&
    outer.top <= inner.top &&
    outer.left + outer.width >= inner.left + inner.width &&
    outer.top + outer.height >= inner.top + inner.height
  );
}

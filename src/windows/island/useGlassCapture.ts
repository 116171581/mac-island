import { useEffect, useRef, useState } from "react";
import { Channel, isTauri } from "@tauri-apps/api/core";
import {
  setGlassBackdropRegion,
  setGlassCaptureAttention,
  setGlassCaptureRegion,
  startGlassCapture,
  stopGlassCapture,
} from "./api";
import type { GlassBackdropMode, GlassCaptureRegion } from "./api";
import { SHRINK_DELAY, captureRegionFor, regionCovers } from "./glassCaptureRegion";
import { backdropLuma, glassFramePlacement, parseGlassFrame } from "./glassFrame";

const PLACEMENT = ["--glass-frame-x", "--glass-frame-y", "--glass-frame-width", "--glass-frame-height", "--glass-backdrop-luma"];

function hideBackdrop(root: HTMLElement) {
  delete root.dataset.glassBackdrop;
}

/** Writes only a changed value: an unchanged frame then costs no style work at all. */
function writeVariable(element: HTMLElement, name: string, value: string) {
  if (element.style.getPropertyValue(name) !== value) element.style.setProperty(name, value);
}

/** The island's own box and its corner radii: what the native backdrop is sized and shaped by. */
function nativeBox(island: HTMLElement) {
  const box = island.getBoundingClientRect();
  const style = getComputedStyle(island);
  const radius = (name: string) => {
    const value = Number.parseFloat(style.getPropertyValue(name));
    return Number.isFinite(value) ? value : 0;
  };
  return {
    left: box.left,
    top: box.top,
    width: box.width,
    height: box.height,
    radiusTop: radius("border-top-left-radius"),
    radiusBottom: radius("border-bottom-left-radius"),
  };
}

/** Whether the island's own tone is the light one: it picks the system blur behind it. */
function islandIsLight(island: HTMLElement) {
  return getComputedStyle(island).getPropertyValue("--is-light").trim() === "1";
}

/**
 * The glass materials' live backdrop (src-tauri/src/island/glass_capture/): what is behind
 * the island, blurred by `blur` (0–100), drawn on a canvas under the pane. Rust sends frames only
 * when something behind the island changed, at most 30 a second; each one is put straight on the
 * canvas and its place written to the root as CSS variables, with no React render. Without a
 * frame (paused, unsupported, failed) `data-glass-backdrop` is absent and the glass is a tint.
 *
 * The capture covers the island's own box plus the margin its blur reads, and follows that box as
 * the island grows (a region cut to the open page's height left a bright untinted band under a
 * taller page or a grown message, and its bottom edge jumped as the height changed, 2026-11-19).
 * `--glass-backdrop-luma` (0–1) tells IslandGlass.css how bright the backdrop is, so the tint can
 * deepen until the text reads over it. These are written on the backdrop box itself, the only place
 * that reads them, and only when they change: written on the root at up to 30 frames a second, each
 * change restyled the whole window, which showed as stutter while a video played behind the island
 * (2026-11-18, owner).
 * `paused` (tucked) stops the capture without giving up the channel.
 *
 * `attention` says the island is open and being looked at: the capture then stays live even while
 * the user sits still. Collapsed, it stops once nothing behind the island has moved — the page keeps
 * the last frame, so a still screen looks the same, and macOS stops showing its screen-recording
 * indicator (2026-11-29, owner: 一直说在读屏).
 *
 * On macOS Rust answers `native` instead: the window server blurs behind the island itself
 * (mac/vibrancy.rs), so nothing is captured, no frames arrive, and the page only says where the
 * island is — `data-glass-backdrop="native"` (IslandGlass.css) then draws the tint, the wash and
 * the grain over that blur. `attention` and the capture region mean nothing there.
 */
export function useGlassCapture(enabled: boolean, paused: boolean, blur: number, attention: boolean) {
  // A frame already on its way when the island tucks is dropped, not shown misplaced.
  const pausedRef = useRef(paused);
  pausedRef.current = paused;
  // How the page gets the backdrop, as Rust answered start_glass_capture; null until it does.
  const [mode, setMode] = useState<GlassBackdropMode | null>(null);
  const modeRef = useRef<GlassBackdropMode | null>(null);
  modeRef.current = mode;
  useEffect(() => {
    const root = document.documentElement;
    if (!enabled || !isTauri()) {
      hideBackdrop(root);
      setMode(null);
      return;
    }
    let didCancel = false;
    const channel = new Channel<ArrayBuffer | number[]>();
    let canvas: HTMLCanvasElement | null = null;
    let host: HTMLElement | null = null;
    channel.onmessage = (data) => {
      if (didCancel || pausedRef.current || modeRef.current === "native") return;
      const frame = parseGlassFrame(data);
      if (!frame) {
        hideBackdrop(root);
        return;
      }
      canvas = canvas?.isConnected ? canvas : document.querySelector<HTMLCanvasElement>(".island__glass-backdrop canvas");
      const context = canvas?.getContext("2d");
      if (!canvas || !context) return;
      if (canvas.width !== frame.width) canvas.width = frame.width;
      if (canvas.height !== frame.height) canvas.height = frame.height;
      context.putImageData(new ImageData(frame.pixels, frame.width, frame.height), 0, 0);
      host = canvas.parentElement;
      if (host) {
        for (const [name, value] of Object.entries(glassFramePlacement(frame, window.devicePixelRatio))) writeVariable(host, name, value);
        writeVariable(host, "--glass-backdrop-luma", String(backdropLuma(frame)));
      }
      if (root.dataset.glassBackdrop !== "live") root.dataset.glassBackdrop = "live";
    };
    void startGlassCapture(channel)
      .then((answer) => {
        if (didCancel) return;
        // The native backdrop is behind the window, not on the canvas: the pane keeps its tint and
        // the window server keeps it live as windows move behind the island.
        if (answer === "native") root.dataset.glassBackdrop = "native";
        if (answer === "unsupported") console.warn("Glass backdrop unsupported: the island cannot be left out of a capture");
        setMode(answer);
      })
      .catch((error) => console.warn("Glass backdrop unavailable", error));
    return () => {
      didCancel = true;
      setMode(null);
      hideBackdrop(root);
      for (const name of PLACEMENT) host?.style.removeProperty(name);
      void stopGlassCapture().catch(() => {});
    };
  }, [enabled]);

  useEffect(() => {
    if (!enabled || !isTauri() || mode !== "capture") return;
    void setGlassCaptureAttention(attention && !paused).catch(() => {});
  }, [enabled, paused, attention, mode]);

  // Sent again whenever the island changes size or place: it covers the island's own box, so a
  // region kept from a smaller island left the part it grew into with no backdrop, only its rim
  // (2026-11-19, owner). A region that is still big enough stays until the island holds still.
  useEffect(() => {
    if (!enabled || !isTauri() || mode === null || mode === "unsupported") return;
    let sent: string | null = null;
    let sentRegion: GlassCaptureRegion | null = null;
    let shrink = 0;
    const key = (region: GlassCaptureRegion | null) => JSON.stringify(region);
    const push = (region: GlassCaptureRegion | null) => {
      if (key(region) === sent) return;
      sent = key(region);
      sentRegion = region;
      void setGlassCaptureRegion(region, blur).catch(() => {});
    };
    const island = document.querySelector<HTMLElement>(".island");
    const measure = () => (island ? captureRegionFor(island.getBoundingClientRect(), window.devicePixelRatio || 1) : null);
    const send = () => {
      window.clearTimeout(shrink);
      if (mode === "native") {
        // The blur follows the island's own box, exactly, wherever it grows to: every change is
        // sent, and hiding it (tucked, or no island yet) is an empty box.
        const box = paused || !island ? null : nativeBox(island);
        const next = JSON.stringify(box);
        if (next === sent) return;
        sent = next;
        void setGlassBackdropRegion(box, blur, island ? islandIsLight(island) : false).catch(() => {});
        return;
      }
      if (paused) {
        // Tucked, the window moves off its place, so the last picture no longer lines up with what
        // is behind it: the pane shows its tint until the first new frame (glass_capture.rs
        // resends one). The region itself goes with it.
        hideBackdrop(document.documentElement);
        push(null);
        return;
      }
      const region = measure();
      if (!region) {
        push(null);
        return;
      }
      if (sentRegion && regionCovers(sentRegion, region)) {
        // The capture already shows everything the island can: only a smaller one is a change, and
        // that waits for the island to settle, so opening never waits on two round trips.
        if (key(region) !== sent) shrink = window.setTimeout(send, SHRINK_DELAY);
        return;
      }
      push(region);
    };
    send();
    if (paused) return;
    window.addEventListener("resize", send);
    // The island changes size inside a window that keeps its own size (a taller page, a grown
    // message), and its place follows the stage: neither shows up as a window resize.
    const observer = new ResizeObserver(send);
    if (island) observer.observe(island);
    // The island's shape and place can also change without a resize (a floating capsule, another
    // monitor's scale), and once a second is quick enough for those.
    const watch = window.setInterval(send, 1000);
    return () => {
      window.clearTimeout(shrink);
      window.clearInterval(watch);
      observer.disconnect();
      window.removeEventListener("resize", send);
    };
  }, [enabled, paused, blur, mode]);
}

import type { IslandSettings } from "./types";

/**
 * The capsule is built but not offered yet (用户要求 2026-11-18：胶囊功能先关闭): the settings
 * row is hidden and a saved "capsule" reads as the notch. Flip this to ship it.
 *
 * macOS always draws the capsule (normalizeLayoutSettings): the island hangs below the menu bar,
 * and the notch look — a flat top whose shoulders flare into the screen edge — needs a real screen
 * edge to dock to. The menu bar is not one, so the island there floats instead of faking a dock.
 */
export const CAPSULE_SHAPE_ENABLED = false;

/**
 * Gap between the top of the work area and a capsule island, in logical px. Rust takes it as the
 * window's vertical margin (clamped there to 0..160), so tucks still slide to the screen edge.
 * On macOS this is the gap under the menu bar, which keeps the island clear of the notch.
 */
export const CAPSULE_TOP_GAP = 8;

/**
 * The settings as the island draws them. The notch keeps the user's own values (and the same
 * object). The capsule floats a little below the top edge, a full pill while collapsed: its
 * collapsed corner radius is half the bar's height, which Rust also uses to round the hit area.
 */
export function shapedSettings(settings: IslandSettings): IslandSettings {
  if (settings.islandShape !== "capsule") return settings;
  return {
    ...settings,
    marginY: Math.max(settings.marginY, CAPSULE_TOP_GAP),
    collapsedCornerRadius: settings.collapsedHeight / 2,
  };
}

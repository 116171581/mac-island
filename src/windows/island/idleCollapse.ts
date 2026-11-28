import type { IslandSettings } from "../../features/appearance/types";
import type { IslandMode } from "./types";
import { canAutoTuck } from "./tuckRules.ts";

/** What the idle timer does when it runs out: collapse the open island, or tuck the collapsed one into a line. */
export type IdleAction = "tuck" | "collapse";
export type IdlePlan = { seconds: number; action: IdleAction };

type IdleSettings = Pick<IslandSettings, "autoTuck" | "neverAutoTuck" | "gameAutoTuck" | "tuckDelaySeconds" | "autoCollapseSeconds">;

/**
 * The idle timer for the island as it is now, or null when it has none. Two separate timers:
 * (A) the open island collapses `autoCollapseSeconds` after the cursor leaves it (it waits while
 * the cursor is on it); (B) the collapsed island tucks into a line after `tuckDelaySeconds`
 * without use, when tucking is on and no message preview shows. (A) never tucks by itself.
 */
export function idlePlan(
  mode: IslandMode,
  settings: IdleSettings,
  hasMessagePreview: boolean,
  isHovering = false,
  keepVisible = false,
): IdlePlan | null {
  if (mode === "expanded") {
    const seconds = settings.autoCollapseSeconds;
    if (seconds <= 0 || isHovering) return null;
    return { seconds, action: "collapse" };
  }
  if (!canAutoTuck(settings, "idle_timer") || hasMessagePreview || keepVisible) return null;
  return { seconds: settings.tuckDelaySeconds, action: "tuck" };
}

/**
 * The same wait for the panel the cursor has just left, in ms, or null while it waits for the user
 * instead (the row's 0). Both ways of counting use this one number: the idle timer above covers an
 * island the cursor never entered, and the hover hook covers one it just walked away from — the
 * settings row says "鼠标离开展开的岛屿多少秒后收回成小岛" and used to be ignored by the second.
 */
export function autoCollapseDelayMs(settings: Pick<IslandSettings, "autoCollapseSeconds">): number | null {
  return settings.autoCollapseSeconds > 0 ? settings.autoCollapseSeconds * 1000 : null;
}

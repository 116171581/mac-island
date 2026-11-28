/**
 * The island handing the keyboard back to the window it took it from (useHoverFocus) is not the
 * user walking away. The blur that follows belongs to that hand-back, so the panel must not close
 * under the cursor's last position: its "展开后自动收起" delay closes it (idleCollapse.ts), or the
 * user does. useIslandWindow reads the mark to tell that blur from a real one.
 *
 * The mark lapses, so a blur that never came — nothing was handed back, or the island is gone —
 * cannot swallow a real one later.
 */

/** How long a blurred window counts as the island's own hand-back, in ms. */
const GRACE_MS = 1_000;
let handedBackAt = Number.NEGATIVE_INFINITY;

/** Notes that the island is about to hand the focus back. */
export function markHoverFocusHandBack(now = Date.now()): void {
  handedBackAt = now;
}

/** Whether the blur arriving now is the island's own hand-back rather than the user leaving. */
export function isHoverFocusHandBack(now = Date.now()): boolean {
  return now - handedBackAt < GRACE_MS;
}

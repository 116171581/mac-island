import {
  useCallback,
  useRef,
  type PointerEvent as ReactPointerEvent,
} from "react";

/** How far (px) the pointer moves before a press becomes a window drag. */
const DRAG_THRESHOLD = 3;

/** Editing surfaces keep their presses; a drag never starts inside one. */
const EDITABLE = "input, textarea, select, [contenteditable]:not([contenteditable='false'])";

/**
 * The buttons that are themselves handles: the collapsed bar's two, and the open panel's
 * collapse target (a press there collapses the island, a press that moves drags it).
 */
const DRAG_BUTTONS = ".island__open-button, .island__collapse-target, .island__agent-light";

/**
 * What a press may become. `free` drags the window in any direction, `vertical` only up and
 * down: the page buttons of the open panel's header reorder sideways on the same press.
 */
type DragIntent = "none" | "free" | "vertical";

function plainDragIntent(target: EventTarget | null): DragIntent {
  if (!(target instanceof Element)) {
    return "free";
  }
  if (target.closest(EDITABLE) || target.closest("a") || target.closest("[data-window-drag='false']")) {
    return "none";
  }
  const button = target.closest("button");
  if (!button) {
    return "free";
  }
  if (button.matches(DRAG_BUTTONS)) {
    return "free";
  }
  // A page button in the header's row: it drags the window when the pointer leaves sideways
  // travel behind, and reorders its row (dots.tsx) when the pointer travels sideways.
  return button.closest("[data-window-drag-vertical]") ? "vertical" : "none";
}

type ActiveDrag = {
  pointerId: number;
  /** The element the pointer is captured on; null while a button keeps its own moves. */
  captureTarget: Element | null;
  startX: number;
  startY: number;
  intent: DragIntent;
};

function releaseDragCapture(drag: ActiveDrag, pointerId: number) {
  if (drag.captureTarget?.hasPointerCapture(pointerId)) {
    drag.captureTarget.releasePointerCapture(pointerId);
  }
}

/**
 * Starts a native window drag once the primary pointer moves 3px from where it was pressed;
 * `didDragRef` lets the following click be ignored.
 *
 * `modifierDrag` arms the gesture only while the Command key (⌘) is held: the open panel
 * moves the island this way (the Windows build's Ctrl + drag — macOS maps Ctrl + click to the
 * right-click menu, so the port uses Command). It is listened for on the capture phase of the
 * island's root, so the armed drag wins over the page's own gestures while a released press
 * still reaches its control.
 */
export function useWindowDragGesture(
  disabled: boolean,
  onWindowDragStart: () => void,
  modifierDrag = false,
) {
  const didDragRef = useRef(false);
  const windowDragRef = useRef<ActiveDrag | null>(null);

  const prepareWindowDrag = useCallback(
    (event: ReactPointerEvent<HTMLElement>) => {
      didDragRef.current = false;
      windowDragRef.current = null;
      if (event.button !== 0 || disabled || (modifierDrag && !event.metaKey)) {
        return;
      }

      const target = event.target;
      let intent: DragIntent;
      let captureTarget: Element | null;
      if (modifierDrag) {
        if (!(target instanceof Element) || target.closest(EDITABLE)) {
          return;
        }
        // Keep the press out of the page's own gesture handlers while Command is held.
        event.stopPropagation();
        intent = "free";
        captureTarget = target;
      } else {
        intent = plainDragIntent(target);
        if (intent === "none") {
          return;
        }
        // A press that starts on a button reports its moves to the button, which is told apart
        // here by the travel direction; capturing it for the window would take those moves (and
        // the reorder they drive) away from the button.
        captureTarget =
          !(target instanceof Element) || !target.closest("button") || target === event.currentTarget
            ? event.currentTarget
            : null;
      }

      windowDragRef.current = {
        pointerId: event.pointerId,
        captureTarget,
        startX: event.clientX,
        startY: event.clientY,
        intent,
      };
      captureTarget?.setPointerCapture(event.pointerId);
    },
    [disabled, modifierDrag],
  );

  const handleWindowDragMove = useCallback(
    (event: ReactPointerEvent<HTMLElement>) => {
      const drag = windowDragRef.current;
      if (disabled) {
        windowDragRef.current = null;
        return;
      }
      if (!drag || drag.pointerId !== event.pointerId) {
        return;
      }
      if (event.buttons !== 1 || (modifierDrag && !event.metaKey)) {
        releaseDragCapture(drag, event.pointerId);
        windowDragRef.current = null;
        return;
      }

      if (
        drag.intent === "vertical"
          ? Math.abs(event.clientY - drag.startY) < DRAG_THRESHOLD
            || Math.abs(event.clientY - drag.startY) <= Math.abs(event.clientX - drag.startX)
          : Math.hypot(event.clientX - drag.startX, event.clientY - drag.startY) < DRAG_THRESHOLD
      ) {
        return;
      }

      windowDragRef.current = null;
      didDragRef.current = true;
      releaseDragCapture(drag, event.pointerId);
      if (modifierDrag) {
        event.stopPropagation();
      }
      event.preventDefault();
      onWindowDragStart();
    },
    [disabled, modifierDrag, onWindowDragStart],
  );

  const cancelWindowDrag = useCallback(() => {
    windowDragRef.current = null;
  }, []);

  return { didDragRef, prepareWindowDrag, handleWindowDragMove, cancelWindowDrag };
}

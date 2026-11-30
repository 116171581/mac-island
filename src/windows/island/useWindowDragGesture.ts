import {
  useCallback,
  useRef,
  type MouseEvent as ReactMouseEvent,
  type PointerEvent as ReactPointerEvent,
} from "react";

/** How far (px) the pointer moves before a press becomes a window drag. */
const DRAG_THRESHOLD = 3;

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

function dragIntent(target: EventTarget | null): DragIntent {
  if (!(target instanceof Element)) {
    return "free";
  }
  if (target.closest("input, textarea, select, a, [contenteditable='true'], [data-window-drag='false']")) {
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

/**
 * What a surface asks of the gesture. `requireMeta` arms the drag only while Command (⌘) is
 * held: the open panel's content moves the island this way (the Windows build's Ctrl + drag)
 * without taking plain presses away from the page below.
 */
export type WindowDragOptions = {
  requireMeta?: boolean;
};

/**
 * Starts a native window drag once the primary pointer moves 3px from where
 * it was pressed; `didDragRef` lets the following click be ignored.
 */
export function useWindowDragGesture(
  disabled: boolean,
  onWindowDragStart: () => void,
  { requireMeta = false }: WindowDragOptions = {},
) {
  const didDragRef = useRef(false);
  const windowDragRef = useRef<{
    pointerId: number;
    startX: number;
    startY: number;
    intent: DragIntent;
  } | null>(null);

  const prepareWindowDrag = useCallback(
    (event: ReactPointerEvent<HTMLElement>) => {
      didDragRef.current = false;
      windowDragRef.current = null;
      if (event.button !== 0 || disabled || (requireMeta && !event.metaKey)) {
        return;
      }

      const intent = dragIntent(event.target);
      if (intent === "none") {
        return;
      }

      windowDragRef.current = {
        pointerId: event.pointerId,
        startX: event.clientX,
        startY: event.clientY,
        intent,
      };
      // A press that starts on a button reports its moves to the button, which is told apart
      // here by the travel direction; capturing it for the window would take those moves (and
      // the reorder they drive) away from the button.
      if (!(event.target instanceof Element) || !event.target.closest("button") || event.target === event.currentTarget) {
        event.currentTarget.setPointerCapture(event.pointerId);
      }
    },
    [disabled, requireMeta],
  );

  const handleWindowDragMove = useCallback(
    (event: ReactPointerEvent<HTMLElement>) => {
      const drag = windowDragRef.current;
      if (disabled) {
        windowDragRef.current = null;
        return;
      }
      if (!drag || drag.pointerId !== event.pointerId || event.buttons !== 1) {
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
      if (event.currentTarget.hasPointerCapture(event.pointerId)) {
        event.currentTarget.releasePointerCapture(event.pointerId);
      }
      event.preventDefault();
      onWindowDragStart();
    },
    [disabled, onWindowDragStart],
  );

  const cancelWindowDrag = useCallback(() => {
    windowDragRef.current = null;
  }, []);

  /** Eats the click a finished drag would otherwise hand to whatever the pointer came up on. */
  const suppressClickAfterDrag = useCallback((event: ReactMouseEvent<HTMLElement>) => {
    if (!didDragRef.current) {
      return;
    }
    didDragRef.current = false;
    event.preventDefault();
    event.stopPropagation();
  }, []);

  // Ready to spread on a surface that drags the window itself (the open panel's content).
  const surfaceProps = {
    onPointerDown: prepareWindowDrag,
    onPointerMove: handleWindowDragMove,
    onPointerUp: cancelWindowDrag,
    onPointerCancel: cancelWindowDrag,
    onClickCapture: suppressClickAfterDrag,
  };

  return { didDragRef, prepareWindowDrag, handleWindowDragMove, cancelWindowDrag, suppressClickAfterDrag, surfaceProps };
}

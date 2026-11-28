import { useCallback, useEffect, useLayoutEffect, useRef, useState } from "react";
import { createPortal } from "react-dom";
import { isTauri } from "@tauri-apps/api/core";
import { getIslandCursorFrame, getIslandCursorPosition, listenIslandHover } from "./api";
import "./IslandTooltip.css";

/**
 * What a button does, in words, while the pointer rests on it: `data-tip` where the island writes
 * the name itself, and otherwise the accessible name of a button whose drawing is only an icon —
 * the panels' small toolbars are full of those, and a picture alone does not say what it does. The
 * Agent entry asks for its name below itself with `data-tip-placement="below"`, and so do the
 * panel's own buttons, which have the header above them.
 *
 * The names used to be `::after` boxes at the island's top edge. On macOS that edge is the
 * window's own edge, so a name one line taller than the space above the button was clipped away,
 * and WebKit's `:hover` only catches up when the pointer moves: a cursor that arrived and stopped
 * kept showing nothing. Here the name is a real element drawn outside the island's clipping, and
 * whichever comes first tells it which button is meant: the page's own pointer events, or — while
 * the cursor is inside the island — the cursor's place as the system reports it, which does not
 * wait for a move.
 */

/** How long the pointer rests on a button before its name appears, in ms. */
const REST_MS = 450;
/** How often the system is asked where the cursor is while it is inside the island, in ms. */
const CURSOR_POLL_MS = 240;
/** The gap between a button and its name, and the distance a name keeps from the island's edges. */
const TIP_GAP = 5;
const EDGE_INSET = 6;

type Named = { element: HTMLElement; text: string; below: boolean };

/** Buttons that know their own name and show only a picture: the island keeps the name aside. */
const NAMED_ICON_BUTTON = "button[aria-label], button[title]";

/** Whether a button's own drawing says what it does — a word does, a count or an icon does not. */
function showsItsName(element: HTMLElement): boolean {
  return /\p{L}/u.test(element.textContent ?? "");
}

/** The button the given node belongs to, if it belongs to one. */
function named(target: EventTarget | null): HTMLElement | null {
  if (!(target instanceof Element)) return null;
  const spoken = target.closest<HTMLElement>("[data-tip]");
  if (spoken) return spoken;
  const button = target.closest<HTMLElement>(NAMED_ICON_BUTTON);
  return button && !showsItsName(button) ? button : null;
}

/** The words for a button: what the island wrote for it, else the name it gives a screen reader. */
function textOf(element: HTMLElement): string {
  return (element.dataset.tip ?? element.getAttribute("aria-label") ?? element.getAttribute("title") ?? "").trim();
}

/**
 * macOS draws its own tag for a `title` after a second or so, outside the island and twice the
 * wait the island itself uses. Ours takes the attribute away so the same words cannot arrive
 * twice, and keeps them as the accessible name of a button that had no other.
 */
function takeOverNativeTitle(element: HTMLElement): void {
  const title = element.getAttribute("title");
  if (title === null || title.trim() === "") return;
  if (!element.hasAttribute("aria-label")) element.setAttribute("aria-label", title);
  element.removeAttribute("title");
}

function nameOf(element: HTMLElement, text: string): Named {
  // The panel sits under the header, so a name drawn above a panel button would land on the
  // header's own buttons and page dots.
  return { element, text, below: element.dataset.tipPlacement === "below" || element.closest(".island__content") !== null };
}

/** The names of the island's buttons; render one of these inside the island they name. */
export function IslandTooltips() {
  const [tip, setTip] = useState<Named | null>(null);
  const tipRef = useRef<HTMLDivElement>(null);
  /** The button the pointer is on; what the name belongs to while it is up. */
  const resting = useRef<HTMLElement | null>(null);
  const timer = useRef<number | undefined>(undefined);

  const hide = useCallback(() => {
    window.clearTimeout(timer.current);
    resting.current = null;
    setTip(null);
  }, []);

  const show = useCallback((element: HTMLElement, text: string) => {
    window.clearTimeout(timer.current);
    resting.current = element;
    setTip(nameOf(element, text));
  }, []);

  /** Puts the pointer on `element`: a new button restarts the wait, null takes the name away. */
  const rest = useCallback((element: HTMLElement | null) => {
    const text = element ? textOf(element) : "";
    const next = element && text ? element : null;
    if (next === resting.current) return;
    window.clearTimeout(timer.current);
    resting.current = next;
    setTip(null);
    if (!next) return;
    takeOverNativeTitle(next);
    // A button replaced mid-wait (another page drawn) must not show a name of its own.
    timer.current = window.setTimeout(() => {
      if (resting.current === next && next.isConnected) show(next, text);
    }, REST_MS);
  }, [show]);

  // The ordinary path, and the one the browser regression pages use; keyboard focus shows the
  // name at once, as the island did before.
  useEffect(() => {
    const over = (event: PointerEvent) => rest(named(event.target));
    const out = (event: PointerEvent) => {
      const leaving = named(event.target);
      if (leaving && named(event.relatedTarget) !== leaving) rest(null);
    };
    const focus = (event: FocusEvent) => {
      const element = named(event.target);
      const text = element ? textOf(element) : "";
      if (element && text && event.target instanceof Element && event.target.matches(":focus-visible")) {
        takeOverNativeTitle(element);
        show(element, text);
      }
    };
    document.addEventListener("pointerover", over);
    document.addEventListener("pointerout", out);
    document.addEventListener("pointerdown", hide, true);
    document.addEventListener("focusin", focus);
    document.addEventListener("focusout", hide);
    window.addEventListener("blur", hide);
    return () => {
      document.removeEventListener("pointerover", over);
      document.removeEventListener("pointerout", out);
      document.removeEventListener("pointerdown", hide, true);
      document.removeEventListener("focusin", focus);
      document.removeEventListener("focusout", hide);
      window.removeEventListener("blur", hide);
      window.clearTimeout(timer.current);
    };
  }, [hide, rest, show]);

  // While the cursor is inside the island's shape the system is asked where it is, and that point
  // is hit-tested in the page. The island window takes mouse events only while the cursor is on
  // its shape, so WebKit's pointer state can be a move behind; this catches the cursor that came
  // to rest on a button without one. Only while the cursor is inside: the island knows that
  // natively (island-hover-changed) even when the page never saw a pointer event.
  useEffect(() => {
    if (!isTauri()) return;
    let off: (() => void) | undefined;
    let disposed = false;
    let poll: number | undefined;
    let asking = false;
    const step = async () => {
      if (disposed || asking) return;
      asking = true;
      try {
        const [frame, cursor] = await Promise.all([getIslandCursorFrame(), getIslandCursorPosition()]);
        if (disposed) return;
        rest(named(document.elementFromPoint(
          (cursor.x - frame.left) / frame.scale,
          (cursor.y - frame.top) / frame.scale,
        )));
      } catch {
        // The window or the cursor is out of reach for a moment; the next tick asks again.
      } finally {
        asking = false;
      }
    };
    const start = () => {
      if (poll !== undefined) return;
      void step();
      poll = window.setInterval(() => { void step(); }, CURSOR_POLL_MS);
    };
    const stop = () => {
      window.clearInterval(poll);
      poll = undefined;
    };
    void listenIslandHover((inside) => {
      if (inside) start();
      else {
        stop();
        hide();
      }
    }).then((unlisten) => {
      if (disposed) unlisten();
      else off = unlisten;
    }).catch(() => {
      // No island-hover-changed here (a plain browser): the pointer events above do the job.
    });
    return () => {
      disposed = true;
      stop();
      off?.();
    };
  }, [hide, rest]);

  // The name rides the button every frame it is up: the island grows, changes page and is dragged
  // around while a name is showing. The writes go straight to the element; a re-render for every
  // frame of every open would cost the page around it.
  useLayoutEffect(() => {
    const node = tipRef.current;
    const element = tip?.element;
    if (!node || !element) return;
    let frame = 0;
    const place = () => {
      const anchor = element.getBoundingClientRect();
      const island = (document.querySelector(".island") ?? element).getBoundingClientRect();
      const size = node.getBoundingClientRect();
      const left = Math.min(
        Math.max(anchor.left + anchor.width / 2 - size.width / 2, island.left + EDGE_INSET),
        Math.max(island.left + EDGE_INSET, island.right - EDGE_INSET - size.width),
      );
      // The panel's buttons ask for their name below themselves, since the header is above them;
      // a button on the panel's last row would push the name out of the island, so that one gets
      // it above instead. Header buttons keep the island's top edge, where the name has always
      // been drawn.
      const above = anchor.top + TIP_GAP - size.height;
      const below = anchor.bottom + TIP_GAP;
      const roomAbove = above >= island.top + 2;
      const roomBelow = below + size.height <= island.bottom - 2;
      const belowIt = tip.below && (roomBelow || !roomAbove);
      node.style.left = `${left}px`;
      node.style.top = `${belowIt
        ? Math.min(below, Math.max(island.top + 2, island.bottom - 2 - size.height))
        : Math.max(island.top + 2, above)}px`;
      node.style.visibility = "visible";
      frame = requestAnimationFrame(place);
    };
    place();
    return () => cancelAnimationFrame(frame);
  }, [tip]);

  if (!tip) return null;
  // Inside .stage, whose variables (text, float, font scale) the name reads; the portal keeps the
  // island's own clipping and scale from touching it.
  return createPortal(
    <div ref={tipRef} className="island-tooltip" role="tooltip" style={{ visibility: "hidden" }}>
      {tip.text}
    </div>,
    document.querySelector(".stage") ?? document.body,
  );
}

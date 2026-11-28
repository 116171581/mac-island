// The names the island writes for its own buttons (IslandTooltip.tsx), for island-tour.tsx: the
// page dots that carry them, and the panels' icon toolbars, where a picture alone says nothing.
import { act } from "react";

type Tour = {
  /** Waits out the island's transitions, inside `act`. */
  settle: (ms: number) => Promise<void>;
  check: (condition: unknown, message: string) => void;
};

/** The name the island can write for a button: its own words, else the name it gives a reader. */
function theNameOf(element: HTMLElement): string {
  return (element.dataset.tip ?? element.getAttribute("aria-label") ?? element.getAttribute("title") ?? "").trim();
}

/** The island's one name layer: the page dots, the header's buttons and a resting pointer. */
export async function checkIslandTooltips({ settle, check }: Tour) {
  const island = () => document.querySelector<HTMLElement>(".island")!;
  // Short capsules have a stable hit area; only the coloured shape rises and grows.
  const dots = [...document.querySelectorAll<HTMLElement>(".dot-button")];
  check(dots.every((dot) => dot.offsetWidth === 24 && dot.offsetHeight === 34 && !dot.textContent && dot.dataset.tip
    && getComputedStyle(dot, "::before").width === "18px" && getComputedStyle(dot, "::before").height === "12px"
    && getComputedStyle(dot, "::after").content === "none"),
    "页面入口是短胶囊，点击区域固定，页面名交给岛自己画的浮层（data-tip）");
  const dot = dots[1];
  const dotBox = dot.getBoundingClientRect();
  await act(async () => { dot.focus(); });
  await settle(240);
  const dock = new DOMMatrixReadOnly(getComputedStyle(dot, "::before").transform);
  const reduceDockMotion = matchMedia("(prefers-reduced-motion: reduce)").matches;
  const dockMotionFitsPreference = reduceDockMotion ? dock.a === 1 && dock.f === 0 : dock.a > 1.3 && dock.f < -2;
  check(dockMotionFitsPreference && getComputedStyle(dot).transform === "none" && dot.getBoundingClientRect().width === dotBox.width,
    `键盘聚焦页面入口时命中区不动，只有里面的胶囊升起（${dock.a}, ${dock.f}）`);
  // The name is a real element outside the island's clipping (IslandTooltip.tsx), so the island's
  // top edge can no longer cut it off; it sits above the button it names.
  const tip = document.querySelector<HTMLElement>(".island-tooltip");
  const tipBox = tip?.getBoundingClientRect();
  const edge = island().getBoundingClientRect();
  check(tip !== null && tip.textContent === theNameOf(dot) && getComputedStyle(tip).visibility === "visible"
    && tip.getAttribute("role") === "tooltip" && tip.closest(".island__surface-contents") === null
    && tipBox !== undefined && tipBox.top >= edge.top - 0.5 && tipBox.left >= edge.left
    && tipBox.right <= edge.right && tipBox.bottom <= dotBox.bottom,
    `键盘聚焦显示按钮名字：画在岛自己的裁剪之外，不越过岛的上沿（${tipBox?.top.toFixed(1)}px）`);
  // The pointer path: a short rest on a button shows its name, leaving it takes the name away.
  await act(async () => { dot.blur(); dot.dispatchEvent(new PointerEvent("pointerover", { bubbles: true })); });
  await settle(700);
  check(document.querySelector(".island-tooltip")?.textContent === theNameOf(dot), "指针在按钮上停一会儿就显示名字");
  await act(async () => {
    dot.dispatchEvent(new PointerEvent("pointerout", { bubbles: true, relatedTarget: document.body }));
  });
  await settle(20);
  check(document.querySelector(".island-tooltip") === null, "指针离开按钮后名字收起");
  // The key buttons on the right are named too (设置 / 回到主屏顶部居中 / 收起). The reset button
  // only exists once the island has been moved away from its default place.
  const actions = [".island-settings-button", ".island-reset-button", ".window-actions button:last-child"]
    .flatMap((selector) => [...document.querySelectorAll<HTMLElement>(selector)]);
  check(actions.length >= 2 && actions.every((button) => button.dataset.tip),
    `顶栏右侧的设置、复位和收起按钮都有名字（${actions.length} 个）`);
}

/**
 * The open page's icon buttons: every button that draws no word of its own must carry one
 * elsewhere, and the island must be holding it ready — the panel toolbars are where a pointer
 * used to land on a picture with nothing to say what it did.
 */
export async function checkOpenPageButtonNames({ settle, check }: Tour) {
  const icons = [...document.querySelectorAll<HTMLElement>(".island__content button")]
    .filter((button) => !/\p{L}/u.test(button.textContent ?? ""));
  const nameless = icons.filter((button) => theNameOf(button) === "");
  check(nameless.length === 0, `面板上的图标按钮都有名字${nameless.length ? `（${nameless.map((button) => button.className).join("、")}）` : ""}`);
  const button = icons[0];
  if (!button) return;
  await act(async () => { button.dispatchEvent(new PointerEvent("pointerover", { bubbles: true })); });
  await settle(520);
  const tip = document.querySelector<HTMLElement>(".island-tooltip");
  const box = button.getBoundingClientRect();
  // The panel's buttons are named below themselves: the header is above them.
  check(tip !== null && tip.textContent === theNameOf(button) && tip.getBoundingClientRect().top >= box.bottom,
    `鼠标停在面板的图标按钮上会显示它的名字（${button.className} → ${tip?.textContent ?? "无"}）`);
  await act(async () => {
    button.dispatchEvent(new PointerEvent("pointerout", { bubbles: true, relatedTarget: document.body }));
  });
  await settle(20);
}

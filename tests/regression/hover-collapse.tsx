// pnpm dev, then open /tests/regression/hover-collapse.html?test=1.
// The real hover-open hook with the native hover event mocked: how long the panel the cursor has
// just left stays open, from the settings page's "展开后自动收起" (useHoverExpand.ts).
import { act, StrictMode, useState } from "react";
import { createRoot } from "react-dom/client";
import { mockIPC } from "@tauri-apps/api/mocks";
import { emit } from "@tauri-apps/api/event";
import { ISLAND_HOVER_CHANGED_EVENT } from "../../src/windows/island/api";
import { autoCollapseDelayMs } from "../../src/windows/island/idleCollapse";
import { useIslandNavigation } from "../../src/windows/island/useIslandNavigation";
import { useHoverExpand } from "../../src/windows/island/useHoverExpand";

Object.assign(globalThis, { isTauri: true, IS_REACT_ACT_ENVIRONMENT: true });
// The island's native side answers whatever it is asked here with nothing; the hover hook only
// needs the events it listens for.
mockIPC(() => null, { shouldMockEvents: true });

/** Changes the settings row while the page runs: 0 means the panel waits for the user. */
let setAutoCollapseSeconds!: (value: number) => void;
let island!: ReturnType<typeof useIslandNavigation>;

function Harness() {
  const navigation = useIslandNavigation();
  const [autoCollapseSeconds, changeAutoCollapseSeconds] = useState(2);
  island = navigation;
  setAutoCollapseSeconds = changeAutoCollapseSeconds;
  useHoverExpand({
    enabled: true,
    delayMs: 0,
    paused: false,
    // Straight from the setting, as useIslandHover wires it.
    collapseAfterMs: autoCollapseDelayMs({ autoCollapseSeconds }),
    mode: navigation.mode,
    isTucked: navigation.isTucked,
    onExpand: () => navigation.openIslandPage("todo", "hover"),
    onCollapse: () => navigation.collapseIsland("hover_leave"),
  });
  return <p className="island">mode {navigation.mode}</p>;
}

createRoot(document.getElementById("fixture")!).render(<StrictMode><Harness /></StrictMode>);

const results = document.getElementById("results")!;
const messages: string[] = [];
const check = (condition: unknown, message: string) => {
  if (!condition) throw new Error(message);
  messages.push(`PASS ${message}`);
};
const wait = (ms: number) => act(async () => { await new Promise((resolve) => setTimeout(resolve, ms)); });
const hover = async (inside: boolean) => {
  await act(async () => { await emit(ISLAND_HOVER_CHANGED_EVENT, inside); });
};

async function runChecks() {
  try {
    await wait(50);
    setAutoCollapseSeconds(2);
    await wait(20);

    // The cursor rests on the island: it opens.
    await hover(true);
    await wait(60);
    check(island.mode === "expanded", "光标停在岛上，面板打开");

    // Leaving it waits the seconds the settings row asks for, not "at once".
    await hover(false);
    await wait(900);
    check(island.mode === "expanded", "鼠标移开后 0.9 秒仍展开（设置是 2 秒）");
    await wait(1_400);
    check(island.mode === "collapsed", "鼠标移开后按设置的 2 秒收起");

    // 0 means the row's "不自动收起": the panel waits for the user.
    setAutoCollapseSeconds(0);
    await wait(20);
    await hover(true);
    await wait(60);
    check(island.mode === "expanded", "填 0 后再悬停仍会打开");
    await hover(false);
    await wait(2_400);
    check(island.mode === "expanded", "填 0 时鼠标移开也不自动收起");

    // A second value keeps following the row.
    await act(async () => { island.collapseIsland("click"); });
    setAutoCollapseSeconds(1);
    await wait(20);
    await hover(true);
    await wait(60);
    await hover(false);
    await wait(600);
    check(island.mode === "expanded", "改成 1 秒后，0.6 秒时仍展开");
    await wait(800);
    check(island.mode === "collapsed", "改成 1 秒后按 1 秒收起");

    results.textContent = `${messages.join("\n")}\n\n全部 ${messages.length} 项检查通过。`;
    results.dataset.result = "passed";
  } catch (error) {
    results.textContent = `${messages.join("\n")}\nFAIL ${String(error)}`;
    results.dataset.result = "failed";
  }
}

void runChecks();

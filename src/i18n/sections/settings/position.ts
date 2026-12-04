export type SettingsPositionText = {
  title: string;
  moveHint: string;
  /** Row that switches the open panel's modifier drag on and off. */
  expandedCtrlDrag: string;
  expandedCtrlDragHint: string;
  lock: string;
  lockHint: string;
  /** Row that puts the island back where it starts. */
  resetRow: string;
  reset: string;
};

export const zhCN: SettingsPositionText = {
  title: "位置",
  lock: "锁定小岛位置",
  lockHint: "开启后无法通过拖动移动小岛，仍可使用复位。",
  moveHint: "收起时直接拖动小岛。拖到屏幕顶部附近会自动贴齐。",
  expandedCtrlDrag: "展开时按住 Command（⌘）拖动",
  expandedCtrlDragHint: "小岛展开后，按住 Command（⌘）并在面板任意空白处按住鼠标左键，就能拖动小岛。",
  resetRow: "回到默认位置",
  reset: "复位",
};

export const en: SettingsPositionText = {
  title: "Position",
  lock: "Lock island position",
  lockHint: "Prevent moving the island by dragging. Reset remains available.",
  moveHint: "Drag the collapsed island to move it. Drop it near the top of the screen to snap it into place.",
  expandedCtrlDrag: "Command-drag the expanded island",
  expandedCtrlDragHint: "When the island is open, hold Command (⌘) and drag with the left mouse button from any blank spot on the panel.",
  resetRow: "Back to the default position",
  reset: "Reset",
};

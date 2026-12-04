import type { Material, IslandShape } from "../../features/appearance/types";
import type { IslandMode, IslandPage, NativeGlassState } from "./types";
import { isPluginPage } from "./features";
import type { NoticeSize } from "./noticeLayout";

export type IslandShellClassNameInput = {
  mode: IslandMode;
  page: IslandPage;
  material: Material;
  isPreparing: boolean;
  isExpanded: boolean;
  isDetached: boolean;
  islandShape: IslandShape;
  isTucked: boolean;
  tuckMorphClass: string;
  topEdgeShoulders: boolean;
  glass: boolean;
  nativeGlassState: NativeGlassState;
  showTitle: boolean;
  notice: NoticeSize | null;
  widthMoving: boolean;
};

/** The island's class list, split out of IslandShell to keep that file inside the size budget. */
export function islandShellClassName(value: IslandShellClassNameInput): string {
  return [
    "island",
    `island--${value.mode}`,
    `island--${isPluginPage(value.page) ? "plugin" : value.page}`,
    `island--material-${value.material}`,
    value.isPreparing && !value.isExpanded ? "island--preparing" : "",
    value.isDetached || value.islandShape === "capsule" ? "island--detached" : "island--docked",
    value.islandShape === "capsule" ? "island--capsule" : "",
    value.isTucked ? "island--tucked" : "",
    value.tuckMorphClass,
    value.topEdgeShoulders && value.islandShape !== "capsule" ? "island--shoulders" : "",
    value.glass ? `island--glass-${value.nativeGlassState}` : "",
    value.showTitle ? "" : "island--title-hidden",
    value.notice && !value.isExpanded ? "island--notice" : "",
    value.widthMoving && !value.isExpanded ? "island--width-motion" : "",
  ].filter(Boolean).join(" ");
}

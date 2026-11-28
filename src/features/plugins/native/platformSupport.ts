// 哪些内置插件在本平台有原生实现。
//
// 消息类插件（QQ、微信、钉钉、飞书、企业微信、Telegram）监听的是 Windows 的窗口与
// 通知接口，对应的 Rust 模块只在 Windows 编译（见 src-tauri/src/windows_only_stubs.rs）；
// 设备电量插件走一个 Windows 的桥接程序。macOS 构建里这些插件的入口一律不显示，
// 已经记在 localStorage 里的状态也当作未安装，避免出现装得上、用不了的卡片。

import { IS_MACOS } from "../../platform.ts";
import type { MarketPluginId, NativePluginId } from "./catalog.ts";

/** 只有 Windows 原生实现的插件。 */
const WINDOWS_ONLY_PLUGINS: readonly MarketPluginId[] = ["dingtalk", "feishu", "wecom", "telegram", "device-battery"];

export function isPluginAvailableOnThisPlatform(id: MarketPluginId): boolean {
  return !IS_MACOS || !WINDOWS_ONLY_PLUGINS.includes(id);
}

/** 内置插件：不可用时按未安装处理。 */
export function isNativePluginAvailable(id: NativePluginId): boolean {
  return isPluginAvailableOnThisPlatform(id);
}

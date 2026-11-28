/**
 * 原生构建面向哪个平台。
 *
 * Tauri CLI 在 `tauri dev` / `tauri build` 时把 `TAURI_ENV_PLATFORM` 交给 Vite；单独跑
 * `vite build` 构建官网演示时这个变量不存在，按 Windows 处理，因为演示展示的是原始界面。
 * 单元测试直接用 Node 载入本文件，那里没有 `import.meta.env`，同样按 Windows 处理。
 *
 * macOS 的值是 Rust 的目标三元组写法 `darwin`（实测 `tauri build` 在 macOS 上给的就是它），
 * 早期移植里只判断 `macos`，于是 macOS 构建一直走 Windows 分支：平台专属入口全部显示、
 * 设置页里的 QQ / 微信开关直接报「command not found」。
 */
const env = (import.meta as ImportMeta & { env?: ImportMetaEnv }).env;
const target = env?.TAURI_ENV_PLATFORM ?? "windows";

/** 打包成 macOS 应用时为 true：只有 Windows 才有的入口据此隐藏。 */
export const IS_MACOS: boolean = target === "darwin" || target === "macos";

/** 打包成 Windows 应用（含官网演示）时为 true。 */
export const IS_WINDOWS: boolean = !IS_MACOS;

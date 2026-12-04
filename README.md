<div align="center">
  <img src="src-tauri/icons/mark.svg" alt="Fly Island logo" width="96" height="96">

  <h1>mac-island</h1>

  <p>把 Windows 上的 Fly Island 灵动岛搬到了 macOS：微信、QQ、邮箱消息，AI Agent 会话与额度环，音乐歌词、待办、剪贴板、快捷翻译、文件中转——需要时展开，用完收起。</p>

  <p>
    <img alt="Platform" src="https://img.shields.io/badge/platform-macOS-000000">
    <img alt="Tauri" src="https://img.shields.io/badge/Tauri-2-24C8DB">
    <img alt="React" src="https://img.shields.io/badge/React-19-61DAFB">
    <img alt="License" src="https://img.shields.io/badge/license-GPL--3.0-blue">
  </p>

  <img src="docs/assets/macos-island.png" alt="macOS 上的小岛：收起态贴在菜单栏下方" width="830">

  <p>中文 · <a href="README.en.md">English</a></p>
</div>

## 这是什么

mac-island 是 [fly-island](https://github.com/flyl1u/fly-island) 的非官方 macOS 移植版。
同一套前端（React 19 + Vite）与 Tauri 2 外壳，原生层从 Win32 / WinRT 换成 macOS 系统 API，
其余模块通过平台适配层复用，主要功能与原版保持一致：

- **消息提醒**：微信、QQ、QQ 邮箱的新消息弹到岛上，谁发的、说了什么一眼看完
- **AI Agent**：Claude Code、Codex 等工具的任务状态（进行中 / 已完成 / 等待审批）与额度环
- **音乐**：网易云音乐、Apple Music 等播放状态与歌词，收起态可直接显示歌名 / 歌词
- **效率工具**：待办、每日笔记、剪贴板历史、快捷翻译、文件中转
- **外观**：玻璃材质、主题预设、折叠态显示优先级；岛可以拖到任意位置，贴回顶部会回到默认落点
- **截图**：截图工具（需要屏幕录制权限）

微信 / QQ 提醒读取的是 macOS 通知中心里已经送达的通知（只读打开系统数据库），不注入、
不修改微信 / QQ 进程，也不接触它们的文件和账号，没有封号风险；实现细节与限制见
[`docs/macos.md`](docs/macos.md)。

## 安装

### 下载安装

在 [Releases](https://github.com/116171581/mac-island/releases) 下载最新的 `.dmg`，双击打开，
把 `fly-island` 拖进「应用程序」。

应用使用本机自签名（未走 Apple 公证），首次打开会被 Gatekeeper 拦一次：在「应用程序」里
右键 → 打开，确认即可。

### 自己构建

需要 Node.js、pnpm 与 Rust 工具链（版本见 `rust-toolchain.toml`）：

```bash
pnpm install
pnpm check                                     # 类型检查 + ESLint + 行数 + 单元测试
cargo test --manifest-path src-tauri/Cargo.toml
pnpm tauri build                               # 生成 .app 与 .dmg
```

产物在 `src-tauri/target/release/bundle/`：`macos/fly-island.app` 与
`dmg/fly-island_<版本>_<架构>.dmg`。打包使用登录钥匙串里的自签名证书
（`Fly Island Local Signing`），这样重建之后「完全磁盘访问」「屏幕录制」的授权不会失效；
证书的生成方法和 DMG 打包细节见 [`docs/macos.md`](docs/macos.md)。

## 系统权限

| 权限 | 用途 |
|---|---|
| 完全磁盘访问权限 | 读取通知中心数据库，实现微信 / QQ 消息提醒（只读） |
| 屏幕录制 | 截图功能；玻璃材质不需要它 |
| 辅助功能 | 键盘上的媒体键（播放 / 上一首 / 下一首） |
| Apple 事件 | 读取 Apple Music 歌词 |

首次用到对应功能时系统会弹窗；也可以到「系统设置 → 隐私与安全性」里手动勾选，然后重启应用。

## 与官方仓库的关系

本仓库从官方 v3.4.3 的提交 `f486962`（2026-11-28）移植而来，移植提交是本地历史的根
`33f5b536`。原生层是替换实现（`src-tauri/src/win32/` → `src-tauri/src/mac/`），与官方历史
没有共同祖先，不能直接 merge 或 rebase。仓库配置了只读的 `upstream` 指向官方仓库；
**当前基线是官方 v3.6.1 的提交 `0fa15d81`**（2026-12-04 完成同步），
同步官方更新的方法写在
[`docs/macos.md`](docs/macos.md#官方基线与同步--upstream-baseline-and-syncing)。

## 许可

[GPL-3.0](LICENSE)。本项目源自 [fly-island](https://github.com/flyl1u/fly-island)
（作者 [flyl1u](https://github.com/flyl1u)）及它的贡献者，在此致谢。

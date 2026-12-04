<div align="center">
  <img src="src-tauri/icons/mark.svg" alt="Fly Island logo" width="96" height="96">

  <h1>mac-island</h1>

  <p>Fly Island, the Dynamic Island for Windows, ported to macOS: WeChat / QQ / mail messages, AI agent sessions and quota rings, music lyrics, todos, clipboard history, quick translation and a file shelf — expand when needed, tuck away when done.</p>

  <p>
    <img alt="Platform" src="https://img.shields.io/badge/platform-macOS-000000">
    <img alt="Tauri" src="https://img.shields.io/badge/Tauri-2-24C8DB">
    <img alt="React" src="https://img.shields.io/badge/React-19-61DAFB">
    <img alt="License" src="https://img.shields.io/badge/license-GPL--3.0-blue">
  </p>

  <img src="docs/assets/macos-island.png" alt="The island on macOS, collapsed below the menu bar" width="830">

  <p><a href="README.md">中文</a> · English</p>
</div>

## What is this

mac-island is an unofficial macOS port of [fly-island](https://github.com/flyl1u/fly-island).
The frontend (React 19 + Vite) and the Tauri 2 shell are the same; the native layer swaps Win32 /
WinRT for macOS system APIs, and every other module goes through the platform layer, so the
feature set stays close to the original:

- **Message alerts**: WeChat, QQ and QQ mail messages pop up on the island
- **AI agents**: session status (running / done / waiting for approval) and quota rings for
  Claude Code, Codex and friends
- **Music**: now-playing state and lyrics from NetEase Cloud Music, Apple Music and more; the
  collapsed island can show the song title / lyrics
- **Productivity**: todos, daily notes, clipboard history, quick translation, file shelf
- **Appearance**: glass materials, themes, collapsed-priority rules; drag the island anywhere,
  snapping back to the top restores the default spot
- **Screenshots**: the capture tool (needs Screen Recording)

WeChat / QQ alerts read the notifications macOS has already delivered (the Notification Center
database, opened read-only). Nothing is injected into WeChat or QQ, and neither app nor its files
are touched — there is no account risk. Details in [`docs/macos.md`](docs/macos.md).

## Install

### Download

Grab the latest `.dmg` from [Releases](https://github.com/116171581/mac-island/releases), open it
and drag `fly-island` into Applications.

The app is signed with a local self-signed certificate (not notarized), so the first launch is
blocked by Gatekeeper: right-click → Open in Applications and confirm once.

### Build from source

Requires Node.js, pnpm and a Rust toolchain (see `rust-toolchain.toml`):

```bash
pnpm install
pnpm check
cargo test --manifest-path src-tauri/Cargo.toml
pnpm tauri build
```

Artifacts land in `src-tauri/target/release/bundle/` (`macos/fly-island.app` and
`dmg/fly-island_<version>_<arch>.dmg`). The bundle is signed with the local
`Fly Island Local Signing` identity so Full Disk Access and Screen Recording survive rebuilds —
see [`docs/macos.md`](docs/macos.md) for the certificate and DMG details.

## Permissions

| Permission | Used for |
|---|---|
| Full Disk Access | Reading the Notification Center database for WeChat / QQ alerts (read-only) |
| Screen Recording | The capture tool; the glass material does not need it |
| Accessibility | The keyboard's media keys |
| Apple Events | Reading Apple Music lyrics |

macOS asks on first use; you can also grant them in System Settings → Privacy & Security and
restart the app.

## Relationship to the official repository

This port started from the official v3.4.3 commit `f486962` (2026-11-28) and landed as the local
root commit `33f5b536`. The native layer is a replacement (`src-tauri/src/win32/` →
`src-tauri/src/mac/`), so the histories share no ancestor and cannot be merged or rebased. The
read-only `upstream` remote points at the official repository, and **the current baseline is the
official v3.6.1 commit `0fa15d81`** (synced on 2026-12-04); how to sync is documented in
[`docs/macos.md`](docs/macos.md#官方基线与同步--upstream-baseline-and-syncing).

## License

[GPL-3.0](LICENSE). Ported from [fly-island](https://github.com/flyl1u/fly-island) by
[flyl1u](https://github.com/flyl1u) and its contributors. Thanks to the original project.

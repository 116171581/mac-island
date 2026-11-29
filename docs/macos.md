# macOS 支持 / macOS Support

同一套代码在 macOS 上构建运行：前端（React 19 + Vite）与 Tauri 2 外壳不变，原生层从
`src-tauri/src/win32/` 换成 `src-tauri/src/mac/`，其余模块只通过 `crate::platform::*`
调用系统能力，因此功能与设置项保持原样。

![macOS 上的小岛：折叠态贴在屏幕顶部，显示 Agent 会话标题、图标与未读角标](assets/macos-island.png)

The same codebase builds and runs on macOS. The frontend (React 19 + Vite) and the Tauri 2
shell are unchanged; the native layer swaps `src-tauri/src/win32/` for
`src-tauri/src/mac/`, and every other module reaches the system only through
`crate::platform::*`, so features and settings stay as they are.

## 构建与安装 / Build and install

```bash
pnpm install
pnpm check                                  # 类型检查 + ESLint + 行数 + 单元测试
cargo test --manifest-path src-tauri/Cargo.toml
pnpm tauri build                            # 生成 .app 与 .dmg
```

产物在 `src-tauri/target/release/bundle/`：`macos/fly-island.app` 与
`dmg/fly-island_<版本>_<架构>.dmg`。

The bundles land in `src-tauri/target/release/bundle/`: `macos/fly-island.app` and
`dmg/fly-island_<version>_<arch>.dmg`.

`src-tauri/examples/` 里那四个 QQ / 微信探测程序直接用 `windows` crate 的 WinRT 与
Accessibility API，别的平台编不过；`cargo test` 默认会构建示例，所以它们挂在
`windows-probes` feature 后面（Cargo.toml 的 `[[example]] required-features`），macOS 上
`cargo test` 会跳过、只在 Windows 上按需构建：
`cargo run --example qq_notification_probe --features windows-probes`。

The four QQ / WeChat probes under `src-tauri/examples/` talk to the `windows` crate
directly, so they sit behind the `windows-probes` feature and `cargo test` skips them off
Windows; build one on Windows with `cargo run --example <name> --features windows-probes`.

`bundle.macOS.signingIdentity` 配成本机登录钥匙串里的自签名身份 **Fly Island Local
Signing**（2026-11-29 前是 `-` 的 ad-hoc 签名）。这样签出来的要求是
`identifier "com.flyisland.app" and certificate root = H"…"`，只跟这张证书有关：重新构建、
重新安装之后，「完全磁盘访问权限」「屏幕录制」的授权继续有效。ad-hoc 签名相反，要求里写的是
那一份二进制的 cdhash，所以每次重打包授权都会失效——哪怕系统设置里的开关看起来一直开着，
App 实际读通知中心时仍会被拒（用户反馈过两次「微信 QQ 提醒又没了」）。

The bundle is signed with the local self-signed identity **Fly Island Local Signing** (it was
ad-hoc, `"-"`, before 2026-11-29). The resulting requirement names the certificate instead of a
binary hash, so Full Disk Access and Screen Recording survive a rebuild; with an ad-hoc signature
every reinstall silently invalidated them even though the switches still looked on.

证书和私钥都在登录钥匙串里，第一次打包时 codesign 会弹一次钥匙串授权，输入登录密码并点
「始终允许」即可。换机器或钥匙串被清空时，用同样的名字重新生成一张：

```bash
openssl req -x509 -newkey rsa:2048 -keyout /tmp/fi-key.pem -out /tmp/fi-cert.pem -days 3650 \
  -nodes -subj "/CN=Fly Island Local Signing" \
  -addext "extendedKeyUsage=critical,codeSigning" -addext "basicConstraints=critical,CA:false" \
  -addext "keyUsage=critical,digitalSignature"
openssl pkcs12 -export -out /tmp/fi.p12 -inkey /tmp/fi-key.pem -in /tmp/fi-cert.pem -passout pass:flyisland
security import /tmp/fi.p12 -k ~/Library/Keychains/login.keychain-db -P flyisland -T /usr/bin/codesign -A
```

证书不用标成「信任」：codesign 要的是私钥，TCC 读的是签名里内嵌的那张证书
（`security find-identity -v -p codesigning` 会把它列为 `CSSMERR_TP_NOT_TRUSTED`，属正常）。
没有这张证书的机器上打包会失败，临时用 `signingIdentity` 改回 `"-"` 即可，只是那种包每次
重装都要重新授权一次。

The certificate does not have to be trusted — codesign only needs the private key, and TCC reads
the certificate embedded in the signature. On a machine without it, the build fails until the
commands above recreate it (or `signingIdentity` goes back to `"-"`, which needs a re-grant after
every reinstall).

`pnpm tauri build` 打包 DMG 时会用 AppleScript 让 Finder 摆好图标；脚本环境里没有
Finder 自动化权限时这一步会失败，改用仓库里生成的脚本跳过即可（`--skip-jenkins`，
DMG 内容与可用性不受影响）：

The DMG step resizes the Finder window through AppleScript. Where Finder automation is not
available it fails; rerun the generated script with `--skip-jenkins`, which produces the
same usable image:

```bash
cd src-tauri/target/release/bundle/dmg
./bundle_dmg.sh --skip-jenkins --volname "fly-island" --icon "fly-island.app" 180 210 \
  --app-drop-link 480 210 --window-size 660 420 --hide-extension "fly-island.app" \
  "fly-island_3.4.3_aarch64.dmg" "../macos/fly-island.app"
```

## 权限 / Permissions

- **屏幕录制（必须，仅截图与玻璃材质需要）**：抓屏走 `CGWindowListCreateImage`，
  没有这项权限时只能拿到壁纸。第一次点「立即截图」时系统会弹窗，允许后在
  系统设置 → 隐私与安全性 → 屏幕录制里打开 fly-island 并重启应用即可；也可以在那里
  用「+」手动添加 `/Applications/fly-island.app`。
- **辅助功能（媒体键需要）**：键盘上的播放 / 上一首 / 下一首发的是系统媒体键，
  没有这一项时系统会直接丢掉这些按键（岛自己的快捷键走 Carbon，不需要它）。应用每次启动
  最多询问一次，日志里是 `[media] media_keys reason=prompted|trusted`。
- **Apple 事件**：读取 Apple Music 歌词时系统会询问，按提示允许。

Screen Recording is required for screenshots and the glass material; macOS asks for it on
the first capture (allow it, then restart the app). Accessibility is needed for the keyboard's
media keys, which the system drops without it (the island's own hotkeys use Carbon and do not
need it); the app asks once per launch. Apple Events are requested when Apple Music lyrics are
read.

## 与 Windows 版的差异 / Differences from the Windows build

以下 Windows 原生集成没有 macOS 实现，插件市场与设置页里对应入口会自动隐藏
（`src-tauri/src/windows_only_stubs.rs` 与 `src/features/plugins/native/platformSupport.ts`）：

- Telegram 桌面端通知
- 钉钉 / 飞书 / 企业微信的窗口提醒与专注状态
- 网易云音乐进度插件（InfLink / BetterNCM 注入式插件）、设备电量插件（Windows 桥接程序）
- 截图插件的可选识别模型包（macOS 用系统 Vision 识别，无需下载）

The Windows-only integrations above have no macOS counterpart, so their market cards and
settings entries hide themselves. Everything else — 待办、笔记、剪贴板历史、文件中转、
待办计时、AI 会话状态与额度、邮件（IMAP）、翻译、外观与预设、托盘、开机自启、配置导入导出、
音乐控制与歌词、天气时钟、截图与贴纸、护眼提醒、Agent 审批 — runs on macOS.

### QQ 通知与微信提醒 / QQ and WeChat reminders

macOS 上这两个功能读的是 **系统通知中心**：QQ 和微信自己把通知交给 macOS，岛再读一份
已经送达的记录（`~/Library/Group Containers/group.com.apple.usernoted/db2/db`，只读打开、
只解码系统写的二进制 plist）。岛不注入、不读写微信或 QQ 进程，也不碰它们的文件与账号，
所以没有账号风险；代价是首次使用需要在 **系统设置 → 隐私与安全性 → 完全磁盘访问权限** 里
勾选 Fly Island 并重新启动应用（授权前设置页会给出提示和直达按钮）。命令名、事件名和快照
字段与 Windows 版完全一致，前端不需要平台分支；「最小化时隐藏微信任务栏图标」是 Windows
专有项，macOS 上不显示，岛内点「打开会话」只是把微信切到前台（不驱动微信界面）。

On macOS both integrations read the notifications macOS itself already delivered, from the
Notification Center database, opened read-only. Nothing is injected into QQ or WeChat and neither
app nor its files are touched, so there is no account risk; the app needs Full Disk Access (System
Settings → Privacy & Security) and a restart before messages can be read. Commands, events and
snapshot fields match the Windows build, so the frontend has no platform branch.

监听线程每 120 ms 只看一遍数据库和它的 `-wal` 的大小与修改时间，文件变了才真的查询。QQ 和微信
对同一个会话复用同一条通知，系统重写它时可能换一个记录编号、也可能就地改写，所以「有没有新消
息」看的是每条记录的内容指纹（送达时间 + 数据长度），不是记录编号。读库失败分两类：系统拒绝
（没有完全磁盘访问）退避 10 秒并提示授权，数据库正被写入之类的临时失败 0.4 秒后重试（先前一律
退避 10 秒，提醒会因此晚几秒甚至丢掉）。日志里 `[messages] read state=…` 记读取结果与系统给出
的原因，`[messages] delivered source=qq lag_ms=…` 记从系统送达算起的延迟。

提醒的延迟几乎全在 macOS 那一侧：实测（2026-11-29）三条相隔 2 秒的通知是在最后一条之后 5.1 秒
一次性写进数据库的，落库时间记的仍是原本的送达时刻——横幅出现后的这 5 秒里，读数据库拿不到任何
内容，岛自己做的那一段现在是 0.1 秒上下。

要绕开这 5 秒只有一条路：用辅助功能读屏幕上的横幅（`NotificationCenter` 的 AX 元素），横幅一出现
就能拿到标题与正文，约 0.2 秒。代价是它依赖辅助功能权限，而且「勿扰」时横幅不出现就什么都读不到
——那条路径必须保留读数据库作为兜底、并和数据库的结果去重，否则同一条消息会弹两次。目前没做，
先留着这个选项（2026-11-29）。

The listener looks at the size and modification time of the database and its write-ahead log every
120 ms and queries only when either changed. QQ and WeChat reuse one notification per conversation,
and the system may rewrite it as another row or in place, so a message is recognized by a fingerprint
of the record's contents — delivery time and payload length — rather than its record id. A refused
database backs off ten seconds and asks for Full Disk Access, while a failure such as a database
mid-write retries after 0.4 s. `[messages] read state=…` and `[messages] delivered source=qq
lag_ms=…` in the app log tell what a read did and how late it was.

The delay is almost entirely macOS's own: measured on 2026-11-29, three notifications two seconds
apart reached the database in one write 5.1 s after the last one, still carrying their original
delivery times — for those five seconds behind a banner there is nothing to read. The island's own
share is now about a tenth of a second.

### 玻璃材质的开销 / What the glass costs

玻璃材质要抓下岛后面的画面再模糊（`src-tauri/src/island/glass_capture.rs`）。macOS 上一次采集就是
一次 `CGWindowListCreateImage`，窗口服务器和采集守护进程要为它合成并交出范围内的每一个像素，所以
要的范围就是这次开销：先前按整个舞台窗口（1100×460）采集，而收起态的药丸只有 280×38，等于多花
十来倍。现在页面交的是岛自己的框加上 80 物理像素——也就是模糊自己的半径——超过屏幕的部分由原生侧
裁掉（岛贴在屏幕上沿时那圈留白本来就在屏幕外，抓回来只会是黑的）。

抓取还按显示器的 **1x** 尺寸返回（`kCGWindowImageNominalResolution`）：玻璃读回的是四分之一物理
像素，2x 的原始画面只会被立刻缩小，白付一次色彩管理的钱。岛后面什么都没变时，两次抓取的间隔从
33 ms 逐级放大到 250 ms，画面一变立刻回到最快。

实测（2026-11-29，1512×982 @2x，岛后面是一个持续重绘的窗口）：进程 CPU 从 32% 降到 1.9%；同一台
机器上桌面静止时是 0.3–0.7%。日志里 `[island] glass_region region=…` 记页面要的范围，`[island]
glass_frame reason=region size=… place=…` 记换范围之后抓到的第一帧。

Each capture on macOS is one `CGWindowListCreateImage`, and the window server and the capture
daemon composite and hand over every pixel of it, so the area asked for is the cost: covering the
whole 1100×460 stage for a 280×38 capsule spent about twelve times its pixels. The page now sends
the island's own box plus 80 physical pixels — the blur's own reach — and the native side trims
what is off screen. The capture also comes back at the display's nominal scale, since the glass
reads back a quarter of the physical pixels either way, and a picture that is not changing is
looked at every 250 ms instead of every 33 ms. Measured on 2026-11-29 with a repainting window
behind the island: 32% → 1.9% of one core, and 0.3–0.7% on a still desktop.

### 岛的落点 / Where the island sits

macOS 的岛固定在菜单栏下方 8px，收起态是一颗完整的药丸（`islandShape` 在 macOS 上按胶囊
读取，见 `docs/design/island.md`）。菜单栏和刘海不是可以贴合的窗口边：以前按 Windows 的
「刘海」外形画，会在刘海下面多出一条更宽的深色横条，看起来像第二个刘海。岛仍然可以拖动，
松手会记住位置，贴回顶部 16px 以内会回到默认落点；设置 → 位置里的「上边距」和 8px 取较大者。

上沿来自 `mac/taskbar_edge.rs` 找到的菜单栏矩形：`CGWindowListCopyWindowInfo` 给的是点，
`mac/coords.rs` 先换算成物理像素再交给岛的位置计算（`CGDisplayPixelsWide` 报的是点，用它算
缩放会一直得到 1，2x 屏上上沿会少一半高度，8px 留白落进菜单栏后又被 AppKit 顶回菜单栏下沿，
看上去就像没有留白）。

The island floats 8px below the macOS menu bar as a capsule. Dragging it still works and the
position sticks; dropping it within 16px of the top returns it to the default spot.

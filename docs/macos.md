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
  "fly-island_3.6.1_aarch64.dmg" "../macos/fly-island.app"
```

## 权限 / Permissions

- **屏幕录制（仅截图需要）**：抓屏走 `CGWindowListCreateImage`，
  没有这项权限时只能拿到壁纸。第一次点「立即截图」时系统会弹窗，允许后在
  系统设置 → 隐私与安全性 → 屏幕录制里打开 fly-island 并重启应用即可；也可以在那里
  用「+」手动添加 `/Applications/fly-island.app`。玻璃材质不需要它：那里的模糊由窗口服务器
  自己画在窗口后面（见「玻璃材质的开销」）。
- **辅助功能（媒体键需要）**：键盘上的播放 / 上一首 / 下一首发的是系统媒体键，
  没有这一项时系统会直接丢掉这些按键（岛自己的快捷键走 Carbon，不需要它）。应用每次启动
  最多询问一次，日志里是 `[media] media_keys reason=prompted|trusted`。
- **Apple 事件**：读取 Apple Music 歌词时系统会询问，按提示允许。

Screen Recording is needed for the screenshot tool only; macOS asks for it on
the first capture (allow it, then restart the app). The glass material does not need it: the
window server blurs behind the window itself (see "What the glass costs"). Accessibility is
needed for the keyboard's media keys, which the system drops without it (the island's own
hotkeys use Carbon and do not need it); the app asks once per launch. Apple Events are requested
when Apple Music lyrics are read.

## 与 Windows 版的差异 / Differences from the Windows build

以下 Windows 原生集成没有 macOS 实现，插件市场与设置页里对应入口会自动隐藏
（`src-tauri/src/windows_only_stubs.rs` 与 `src/features/plugins/native/platformSupport.ts`）：

- Telegram 桌面端通知
- 钉钉 / 飞书 / 企业微信的窗口提醒与专注状态
- 任意应用通知捕获（设置里的「Windows 通知捕获」与岛上的「通知历史」页）：Windows 版监听系统
  通知（Toast）并按应用过滤保存本机历史；macOS 没有对应实现、入口不显示，微信 / QQ 提醒仍从
  系统通知中心读取，不受影响（`src-tauri/src/windows_only_stubs.rs`）。
- 网易云音乐进度插件（InfLink / BetterNCM 注入式插件）、设备电量插件（Windows 桥接程序）
- 截图插件的可选识别模型包（macOS 用系统 Vision 识别，无需下载）
- 截图插件的**长截图（滚动拼接）**：Windows 版靠窗口区域开洞让滚轮落到下面的窗口，再用
  低级钩子观察滚动量；macOS 没有等价的逐区域事件穿透，需要独立的 AppKit 方案。在它落地前
  设置页和工具栏不显示入口，命令返回「暂不支持」（`src-tauri/src/screenshot/scroll_capture_mac.rs`）。

另外，把文件 / 图片从文件中转或剪贴板历史拖到其他应用用的是 Windows 的 OLE 拖放
（`src-tauri/src/win32/ole.rs`）；macOS 的 AppKit 拖拽会话尚未接入（`src-tauri/src/mac/ole.rs`），
文件中转拖动会显示「暂不支持」提示，剪贴板历史里的文件 / 图片拖动没有效果。

The Windows-only integrations above have no macOS counterpart, so their market cards and
settings entries hide themselves. The same applies to any-app notification capture (the "Windows
通知捕获" block in the settings and the island's notification-history page): it listens to Windows
toasts, while the macOS build keeps the WeChat / QQ reminders read from Notification Center.
One more interaction difference: dragging files or images out to other apps (file shelf, clipboard
history) relies on Windows OLE drag-and-drop, and the AppKit drag session is not wired up on macOS
yet (`src-tauri/src/mac/ole.rs`) — the shelf reports it as unsupported and file/image drags from
clipboard history do nothing. Everything else — 待办、笔记、剪贴板历史、文件中转、
待办计时、AI 会话状态与额度、邮件（IMAP）、翻译、外观与预设、托盘、开机自启、配置导入导出、
音乐控制与歌词、天气时钟、截图与贴纸、护眼提醒、Agent 审批 — runs on macOS.

Long capture (scroll stitching) is the one screenshot-plugin mode still Windows-only: it needs a
Win32 window region plus a scroll hook, and macOS has no per-region event pass-through, so it
would take a separate AppKit implementation. Until then the entry points stay hidden and the
commands answer "not supported" (`src-tauri/src/screenshot/scroll_capture_mac.rs`).

### 菜单栏应用，没有程序坞图标 / Menu bar accessory, no Dock icon

岛在 macOS 上是**配件（accessory）应用**：`LSUIElement` 写在 `src-tauri/Info.plist`
（由 `bundle.macOS.infoPlist` 合并进包的 Info.plist），`lib.rs` 的 setup 里再对
`tauri dev` 这种无包运行的裸二进制调一次 `set_activation_policy(Accessory)`。所以程序坞里
不会出现它的图标，Command-Tab 也切不到它；入口只有菜单栏图标和岛自己（`tray.rs`）。

The island is an accessory application on macOS: `LSUIElement` lives in
`src-tauri/Info.plist` and is merged into the bundle, while setup calls
`set_activation_policy(Accessory)` so a bare `tauri dev` binary behaves the same. It therefore
has no Dock icon and never shows up in Command-Tab; the menu bar item and the island itself
are the only entry points.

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

监听线程每 250 ms 只看一遍数据库和它的 `-wal` 的大小与修改时间（屏幕锁着或显示器睡着时降到 1 秒），
文件变了才真的查询。QQ 和微信
对同一个会话复用同一条通知，系统重写它时可能换一个记录编号、也可能就地改写，所以「有没有新消
息」看的是每条记录的内容指纹（送达时间 + 数据长度），不是记录编号。记录编号也不代表送达先后
（实测同一次写入里的十条消息，编号顺序是 6、9、2、4、7、10、5、3、1、8），所以一次读到的多条
先按送达时间排一遍再应用：列表和收起态预览里的「最新一条」都按送达时间算。读库失败分两类：系统拒绝
（没有完全磁盘访问）退避 10 秒并提示授权，数据库正被写入之类的临时失败 0.4 秒后重试（先前一律
退避 10 秒，提醒会因此晚几秒甚至丢掉）。日志里 `[messages] read state=…` 记读取结果与系统给出
的原因，`[messages] delivered source=qq lag_ms=…` 记从系统送达算起的延迟。

提醒的延迟几乎全在 macOS 那一侧：实测（2026-11-29）三条相隔 2 秒的通知是在最后一条之后 5.1 秒
一次性写进数据库的，落库时间记的仍是原本的送达时刻——横幅出现后的这 5 秒里，读数据库拿不到任何
内容，岛自己做的那一段现在是 0.3 秒上下（其中文件被看一眼的间隔占 0.25 秒，当初的 0.12 秒省下来的
那一点点延迟在 5 秒面前看不出来，而每秒被唤醒的次数少了七成）。

要绕开这 5 秒只有一条路：用辅助功能读屏幕上的横幅（`NotificationCenter` 的 AX 元素），横幅一出现
就能拿到标题与正文，约 0.2 秒。代价是它依赖辅助功能权限，而且「勿扰」时横幅不出现就什么都读不到
——那条路径必须保留读数据库作为兜底、并和数据库的结果去重，否则同一条消息会弹两次。目前没做，
先留着这个选项（2026-11-29）。

The listener looks at the size and modification time of the database and its write-ahead log every
250 ms — once a second while the screen is locked or the display is asleep — and queries only when
either changed. QQ and WeChat reuse one notification per conversation,
and the system may rewrite it as another row or in place, so a message is recognized by a fingerprint
of the record's contents — delivery time and payload length — rather than its record id, and the id
does not follow delivery order either (measured: the ten messages of one write came back by id as
6, 9, 2, 4, 7, 10, 5, 3, 1, 8), so one read is sorted by delivery time before it is applied: the
lists and the collapsed preview take the newest delivery time as the newest message. A refused
database backs off ten seconds and asks for Full Disk Access, while a failure such as a database
mid-write retries after 0.4 s. `[messages] read state=…` and `[messages] delivered source=qq
lag_ms=…` in the app log tell what a read did and how late it was.

The delay is almost entirely macOS's own: measured on 2026-11-29, three notifications two seconds
apart reached the database in one write 5.1 s after the last one, still carrying their original
delivery times — for those five seconds behind a banner there is nothing to read. The island's own
share is now about a third of a second, most of it the quarter-second between two looks at the files.

### Claude Desktop 的会话 / Claude Desktop sessions

Claude Desktop 在 macOS 上跑「本地代理模式」时，每个会话有自己的沙盒：
`~/Library/Application Support/Claude*/local-agent-mode-sessions/<账号>/<组织>/<沙盒>/`，
转录与活动登记表就在沙盒自己的 `.claude/projects`、`.claude/sessions` 里（`Claude-3p`、
`Claude-Magpie-3p` 这类第三方部署各有一份）。岛的会话列表除了 CLI 的 `~/.claude`，也扫这些
沙盒：桌面里的对话会像 Claude Code 会话一样出现在 Agent 页，带标题与运行状态，点开时尝试用
桌面应用自己的链接（`claude://code/continue?session=local_…`，会话记录取自同目录的
`local_*.json`）跳回那条对话。不装钩子也能看到这些会话；状态灯和完成提醒仍然只认钩子，
而桌面应用没有钩子入口，所以它们只影响 Agent 页的会话列表。

On macOS the Claude desktop app runs local agent mode as Claude Code: each conversation gets a
sandbox under `~/Library/Application Support/Claude*/local-agent-mode-sessions/<account>/<org>/`,
with its transcript and live-session registry inside that sandbox's own `.claude` (third-party
profiles such as `Claude-3p` and `Claude-Magpie-3p` keep one each). Besides the CLI's `~/.claude`,
the island's session list scans those sandboxes, so desktop conversations show up on the Agent page
like any Claude Code session — title, phase, and a click that tries the app's own link back into the
conversation. No hooks are needed to list them; the status light and completion notices stay
hook-driven, and the desktop app has no hooks of its own, so they keep covering the CLI only.

### 玻璃材质的开销 / What the glass costs

macOS 的玻璃不抓屏：`NSVisualEffectView` 放在页面下面，窗口服务器把岛后面的桌面**直接**模糊
（`src-tauri/src/mac/vibrancy.rs`）。没有采集、没有屏幕录制权限，菜单栏不会出现「正在读取屏幕」
的紫点，也没有逐帧的解码与色彩管理开销。页面只报告岛自己的框——位置、两个圆角、模糊强度、
浅色还是深色材质（`set_glass_backdrop_region`），`start_glass_capture` 回答回退是怎么拿到的：
`native`（macOS 的原生模糊）、`capture`（Windows 的抓屏通道，`glass_capture/backdrop.rs`，
帧经 channel 送回页面）、`unsupported`（两者都没有，玻璃只剩底色）。强度映射到原生模糊的
浓度：`opacity = 0.35 + 0.65 × strength / 100`；岛的 tint、wash、grain 仍画在模糊上面，观感与
Windows 一致。日志里 `[island] glass_backdrop state=shown size=192x24 radius=9` 记一次应用
（尺寸与圆角来自页面），`state=hidden` 记贴边收起时的隐藏。

Windows 侧仍是抓屏：一次采集是 Desktop Duplication 交出范围内每个像素，所以范围就是开销，
页面只交岛自己的框加上模糊半径，贴边收起或窗口不可见时整条通道停下，岛后面没有变化、也没有
输入时（`seconds_since_input`，2 秒）采集先停，一有输入或岛被打开就恢复。日志里 `[island]
glass_region region=…` 记页面要的范围，`glass_frame reason=region size=… place=…` 记换范围之后
抓到的第一帧，`glass_idle` / `glass_resume` 记停机与恢复。

抓屏之外，静止开销也顺带查了一遍（2026-11-29，1512×982 @2x，岛收起、音乐在播放）：音乐波形
按钮每 100 ms 改一次自定义属性，过渡永远来不及结束，WebKit 于是每帧重启动画、在主线程重绘整座
岛；收起后的展开面板只是 `opacity: 0`，里面的动画也照跑。前者的修法是过渡只留给真有输出音量的
平台（Windows；macOS 读不到系统音量，波形本来只是呼吸），后者是收起时把面板动画
`animation-play-state: paused`。改完同一场景：主进程 ~1.5%、渲染进程 ~1.0%、GPU ~0%（改之前是
5% / 8% / 2%）。旧的抓屏通道则是在主进程里烧 32%（岛后面是持续重绘的窗口时），而且指示灯亮着；
改系统原生模糊之后，同样的悬停 12 秒里菜单栏紫点检出 0 像素（对照：手动截一次图能检出 112 像素）。

第二轮静止开销（2026-11-29 晚，装机之后）：光标不在岛上时穿透循环从每 12 ms 一次放到每 40 ms 一次
（在岛上仍是 12 ms，悬停、点击与拖动的手感不变；第四轮又改成按距离分档）；「显示器跟随」关闭（默认的主屏）时不再每 300 ms
读一次显示器列表，改成 1.5 s；全屏检测从 800 ms 放到 1.5 s；AI 状态轮询从固定 5 Hz 改成「有任务在跑
5 Hz、空闲 1 Hz」——前端每一次轮询都要过一次 WebKit IPC，5 Hz 与 1 Hz 的差别整个白天都在累积。
同一台机器、都是屏幕已熄灭并锁定的条件，两份构建实测：主进程 0.15% → 0.10%。当天早些时候桌面亮着、
岛收起时旧构建约 1.0–1.4%（渲染进程约 0.8%），这一轮之后亮屏的数值只会更低。

第四轮静止开销（还是同一晚）：穿透循环按光标离岛多远分档——在岛上仍是 12 ms，离岛 120 逻辑像素以内
40 ms，更远 250 ms。光标停在屏幕别处时这条线程从 25 次/秒降到 4 次/秒；往岛上移的途中会先穿过那
120 像素的近区，一进近区就回到 40 ms，所以悬停手感不变。同一台机器实测（1512×982 @2x，岛收起，
光标停在岛右下约 400 / 640 像素处，`top` 的 idlew、30 秒窗口）：改之前 14 次/秒，改之后 6 次/秒，
把光标放进近区再移到岛上则是 14 次/秒（那一档还是 40 ms）。延迟用 `[island] hover` 的时间戳量：
光标从近区移到岛上，`cursor_enter` 比落点晚 27–39 ms；从远处直接把光标瞬移到岛上最坏等一次
250 ms 的睡眠，而那是程序才做得到的跳变——手移过去要先穿过近区。

同一版还修了一个落点问题：应用在显示器睡着时启动（这次装机正好碰上），菜单栏的窗口列表是空的，
岛被放进菜单栏里（`top_inset=0`）。现在顶边距直接取工作区自己的保留高度（macOS 上那就是菜单栏），
而且显示器拓扑一变（睡醒、插拔、改缩放）就重新摆一次；日志里 `topology` 行多了 `work=` 字段。

On macOS the glass no longer captures anything: an `NSVisualEffectView` under the page has the
window server blur the desktop behind the window itself (`src-tauri/src/mac/vibrancy.rs`), so there
is no capture, no Screen Recording permission, no menu-bar indicator, and no per-frame decode or
colour management. The page only reports the island's own box — position, both corner radii, blur
strength and whether the island is light or dark (`set_glass_backdrop_region`), and
`start_glass_capture` answers how the backdrop is obtained: `native` (macOS), `capture` (the
Windows capture channel, `glass_capture/backdrop.rs`, frames over a channel), `unsupported`. The
strength maps onto the native blur: `opacity = 0.35 + 0.65 × strength / 100`, and the island's
tint, wash and grain still draw over it, so the material looks the same as on Windows.
`[island] glass_backdrop state=shown size=192x24 radius=9` in the log records one application;
`state=hidden` records the tucked island.

Windows still captures: one readback hands over every pixel of the region, so the area asked for is
the cost — the page sends the island's own box plus the blur's reach, and the whole channel stops
when the island is tucked away or its window is hidden, as it does once nothing behind the island
has changed and the user has been still for two seconds (`seconds_since_input`), resuming on the
next input or opened island. Measured on 2026-11-29 on the same still desktop: the old capture path
burnt 32% of a core in the main process with a repainting window behind the island and kept the
indicator lit; after the native change a 12-second hover leaves zero indicator pixels in the menu
bar (a manual screenshot, for comparison, shows 112).

The idle bill was looked at as well (2026-11-29, 1512×982 @2x, island collapsed, music playing):
the music wave button changed a custom property every 100 ms, so its transition never finished and
WebKit restarted the animation and repainted the whole island on the main thread on every frame,
while the collapsed panel — hidden with `opacity: 0` — kept its own animations running. The
transition now exists only where there is a real output level (Windows; macOS cannot read one, so
the wave there only breathes), and a collapsed island pauses the panel's animations
(`animation-play-state: paused`). The same scene afterwards: ~1.5% of a core in the main process,
~1.0% in the renderer, ~0% on the GPU, against 5% / 8% / 2% before.

A second pass followed the same evening (2026-11-29, after the install): the pass-through loop
now sleeps 40 ms per look while the cursor is off the island (still 12 ms on it, so hover, clicks
and dragging feel the same; the fourth pass below paces it by distance instead); the monitor-follow
loop reads the display list every 1.5 s instead of
every 300 ms while following is off (the default primary monitor); full-screen detection runs every
1.5 s instead of 800 ms; and the agent-status light polls at 5 Hz only while a task is running and
at 1 Hz when idle — every poll is one WebKit IPC round trip, and that difference ran all day.
Measured on two builds of the same machine, both with the display asleep and locked: 0.15% → 0.10%
of a core in the main process. Earlier that day, with the desktop on and the island collapsed, the
previous build measured ~1.0–1.4% in the main process and ~0.8% in the renderer.

A fourth pass, the same evening, paced that loop by how far the cursor is from the island: 12 ms on
it, 40 ms within 120 logical px of it, 250 ms beyond that. A cursor parked elsewhere on the screen
costs 4 wakes a second instead of 25, and any approach crosses the 120 px band first, so the loop is
already back on its quick cadence by the time the cursor arrives — hover feels the same. Measured on
the same machine (1512×982 @2x, island collapsed, cursor parked ~400 / 640 px away, `top`'s idlew
over 30 s windows): 14 wakes a second before, 6 after, and 14 again with the cursor inside the band
(that step is still 40 ms). Latency, read off the `[island] hover` timestamps: moving the cursor from
inside the band onto the island puts `cursor_enter` 27–39 ms behind it; teleporting it there from far
away waits out at most one 250 ms sleep, which is a jump only a program makes.

The same build also fixes where the island lands when the app starts while the display is asleep
(which is what happened during this install): the menu bar's window list is empty then, and the
island was placed inside the menu bar (`top_inset=0`). The top margin now comes from the work
area's own reservation — the menu bar on macOS — and any display-topology change (waking,
plugging, rescaling) re-places the island; the topology log line carries a `work=` field now.

第三轮在同一天晚上专查后台，把「没人用的时候到底谁在动」逐个列了出来：

- **音乐状态是最大的一笔**：每次读「系统在播什么」都要新起一个 `/usr/bin/perl`，实测一次约
  10 ms CPU，收起态每 6 秒一次、播放中每 1.5 秒一次，一天下来是几万次进程创建。
  `bridge.pl` 现在有 `--serve` 模式（stdin 一行请求、stdout 一行回答、`--FI-END--` 收尾），
  解释器与 dylib 只加载一次：常驻进程物理占用 4.0 MB、空闲 0.0% CPU，一次请求只剩管道往返。
- **剪贴板轮询**（`src-tauri/src/mac/clipboard.rs`）：macOS 没有粘贴板变更通知，原来固定
  300 ms 读一次 `NSPasteboard` 的 changeCount。现在空闲 1 秒一次，检测到一次复制后 3 秒内回到
  250 ms，连续复制不会各等一秒。
- **通知库轮询**：250 ms 看一次文件戳（见上），不再 120 ms。
- **全屏检测**（`system/fullscreen.rs`）：1.5 秒走一遍窗口列表，是岛上最重的一支定时器，只对
  「有人看着屏幕」有意义。

屏幕锁定或显示器休眠时（`src-tauri/src/mac/power.rs`：`CGDisplayIsAsleep` 加会话字典里的
`CGSSessionScreenIsLocked`，答案缓存 1 秒）后三支一起停手：剪贴板 2 秒醒一次但不读粘贴板，
通知库 1 秒看一次戳，全屏检测整圈跳过；用户回来最迟一秒内恢复。实测同一台机器、同一个
「锁屏 + 显示器休眠」场景，60 秒里主进程用掉 0.08 秒 CPU（0.13% 单核，改之前是 0.13 秒 /
0.22%），WebKit 的 GPU、网络与两个 WebContent 进程都是 0.00 秒，常驻的媒体桥进程 0.00 秒。

The third pass, the same evening, listed what actually wakes up while nobody is there. The bridge
behind the music state — one `/usr/bin/perl` per read, about 10 ms of CPU, every 6 s collapsed and
every 1.5 s while playing — now runs once in `--serve` mode and answers over a pipe (4.0 MB
physical footprint, 0.0% CPU idle). The clipboard watch reads the pasteboard once a second instead
of every 300 ms, and bursts at 250 ms for three seconds after a change; the notification database
is looked at every 250 ms instead of 120 ms. While the screen is locked or the display is asleep
(`mac/power.rs`: `CGDisplayIsAsleep` plus `CGSSessionScreenIsLocked`, cached for a second) the
clipboard, the notification database and the full-screen check all stand down. Measured on the same
machine, locked with the display asleep: 0.08 s of CPU per minute in the main process, 0.00 s in
every WebKit process.

### 岛的落点 / Where the island sits

macOS 的岛固定在菜单栏下方 8px，收起态是一颗完整的药丸（`islandShape` 在 macOS 上按胶囊
读取，见 `docs/design/island.md`）。菜单栏和刘海不是可以贴合的窗口边：以前按 Windows 的
「刘海」外形画，会在刘海下面多出一条更宽的深色横条，看起来像第二个刘海。岛仍然可以拖动，
松手会记住位置，贴回顶部 16px 以内会回到默认落点；设置 → 位置里的「上边距」和 8px 取较大者。
展开时按住 Command（⌘）点住面板的任意空白处同样可以拖动（Windows 版是 Ctrl + 拖；macOS 上
Ctrl + 左键是右键菜单，所以换成 Command）。

上沿来自 `mac/taskbar_edge.rs` 找到的菜单栏矩形：`CGWindowListCopyWindowInfo` 给的是点，
`mac/coords.rs` 先换算成物理像素再交给岛的位置计算（`CGDisplayPixelsWide` 报的是点，用它算
缩放会一直得到 1，2x 屏上上沿会少一半高度，8px 留白落进菜单栏后又被 AppKit 顶回菜单栏下沿，
看上去就像没有留白）。

The island floats 8px below the macOS menu bar as a capsule. Dragging it still works and the
position sticks; dropping it within 16px of the top returns it to the default spot. With the
panel open, holding Command (⌘) and dragging any blank spot moves it too — the Windows build's
Ctrl + drag, which macOS maps to right click instead.

## 官方基线与同步 / Upstream baseline and syncing

本仓库从官方 v3.4.3 的提交 `f486962`（2026-11-28，社区插件适配 #146）复制而来，移植提交
`33f5b536` 是本地历史的根。**当前基线是官方 v3.6.1 的提交 `0fa15d81`**（2026-12-04，
183 个提交之后）：这一轮同步把截图标注插件（冻结帧 + 贴图 + OCR 结果窗口）、长截图的数据
管线（macOS 下为桩实现）、代理会话与用量、剪贴板历史、翻译、音乐与歌词模块的官方改动逐
文件落到本仓库，mac 特有能力（⌘ 拖动、Claude Desktop 会话、菜单栏 Accessory、分档穿透
轮询、通知中心读取）保持不动。仓库的 `upstream` 远程指向官方
`https://github.com/flyl1u/fly-island`，只用于拉取，push 地址已禁用。

```bash
git fetch --no-tags upstream main          # 拉官方更新；直连 github.com 慢时先用代理
git log 0fa15d81..upstream/main --oneline  # 官方基线之后新增的提交
git diff 0fa15d81..upstream/main -- src/   # 官方改了什么，按路径查看
```

移植里原生层是替换实现（`win32/` → `mac/`），两个历史没有共同祖先，不能 merge 或 rebase；
同步时按文件把官方改动人工落到本仓库对应模块，再照常跑验证。桌面上的 `fly-island-main`
文件夹是官方仓库的完整镜像（含全部历史），也可以先在那里 `git pull` 再对照。

The port started from the official v3.4.3 commit `f486962` (2026-11-28) and its root commit is
`33f5b536`. **The current baseline is the official v3.6.1 commit `0fa15d81`** (2026-12-04, 183
commits later): that sync landed the screenshot-annotation plugin (frozen frame + pinning + OCR
result window), the long-capture data pipeline (stubbed on macOS), agent sessions and quota,
clipboard history, translation and the music/lyrics changes file by file, while keeping the
mac-specific work (Command-drag, Claude Desktop sessions, menu bar accessory, tiered pass-through
polling, Notification Center reads). The `upstream` remote points at the official repository for
fetching only; its push URL is disabled. The native layer is a replacement implementation
(`win32/` → `mac/`), so the two histories share no ancestor and cannot be merged or rebased —
port the relevant official changes file by file, then run the usual verification. The
`fly-island-main` folder on the Desktop is a full mirror of the official repository, so pulling
there first and comparing is also fine.

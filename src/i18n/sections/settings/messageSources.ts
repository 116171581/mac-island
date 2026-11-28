export type SettingsMessageSourcesText = {
  previewTitle: string;
  previewSeconds: string;
  sound: string;
  soundHint: string;
  soundTest: string;
  autoExpand: string;
  autoExpandHint: string;
  expandMaxWidth: string;
  expandMaxHeight: string;
  expandSeconds: string;
  gameNotices: string;
  gameNoticesHint: string;
  gameNoticeSeconds: string;
  qqTitle: string;
  qqHint: string;
  /** macOS reads the notifications macOS delivered, instead of the Windows toast listener. */
  qqHintMac: string;
  telegramReceive: string;
  telegramHint: string;
  telegramAccess: string;
  wechatTitle: string;
  wechatHint: string;
  /** macOS reads the notifications macOS delivered, instead of the WeChat window. */
  wechatHintMac: string;
  autoCopyOtp: string;
};

export const zhCN: SettingsMessageSourcesText = {
  previewTitle: "岛上通知",
  previewSeconds: "停留时长",
  sound: "消息提示音",
  soundHint: "岛上弹出新消息时响一声；关掉后只留画面提醒。",
  soundTest: "试听",
  autoExpand: "长消息自动展开",
  autoExpandHint: "收到较长的通知时，岛屿随文字变宽变高，直接在岛上读完、选中复制；超过上限后可滚动阅读。",
  expandMaxWidth: "最大宽度",
  expandMaxHeight: "最大高度",
  expandSeconds: "展开时停留",
  gameNotices: "仍显示通知",
  gameNoticesHint: "全屏游戏时也在岛上显示通知，只做显示：不抢焦点，鼠标点击会穿过岛屿落到游戏里。",
  gameNoticeSeconds: "通知停留时长",
  autoCopyOtp: "自动复制验证码",
  qqTitle: "QQ 通知",
  qqHint: "通过 Windows 通知读取 QQ 消息的标题和预览，只保留在本次运行的内存中。需要 QQ 已登录并开启系统通知。",
  qqHintMac: "读取 macOS 通知中心里 QQ 已经送达的通知，只保留在本次运行的内存中。需要 QQ 已登录并开启系统通知，并给 Fly Island 授予「完全磁盘访问权限」。",
  telegramReceive: "接收 TG 通知",
  telegramHint: "在 Telegram Desktop 的「通知和声音」中开启桌面通知并使用 Windows 通知。点击小岛里的消息可打开对应对话，通知内容只保留在内存中。",
  telegramAccess: "Windows 通知访问权限",
  wechatTitle: "微信提醒",
  wechatHint: "监听电脑版微信任务栏提醒；开启消息摘要后只读取普通联系人、群聊和文件传输助手，不展示公众号、订阅号、服务号等官方账号。需要微信保持登录。",
  wechatHintMac: "读取 macOS 通知中心里微信已经送达的通知，只保留在本机内存中：不读取、也不修改微信进程。需要微信保持登录并开启系统通知。",
};

export const en: SettingsMessageSourcesText = {
  previewTitle: "Island notifications",
  previewSeconds: "Display duration",
  sound: "Message sound",
  soundHint: "Plays a short chime when a new message pops up on the island; off leaves the picture alone.",
  soundTest: "Play",
  autoExpand: "Expand long messages",
  autoExpandHint: "A longer notification grows the island with its text, so you can read and copy it right there; past the limit it scrolls.",
  expandMaxWidth: "Maximum width",
  expandMaxHeight: "Maximum height",
  expandSeconds: "Expanded duration",
  gameNotices: "Still show notifications",
  gameNoticesHint: "Shows notifications on the island during full-screen games, for display only: it never takes the focus, and clicks pass through to the game.",
  gameNoticeSeconds: "Notification duration",
  autoCopyOtp: "Auto-copy verification codes",
  qqTitle: "QQ notifications",
  qqHint: "Reads the title and preview of QQ messages from Windows notifications and keeps them in memory for this run only. QQ must be signed in with system notifications on.",
  qqHintMac: "Reads the QQ notifications macOS already delivered in Notification Center and keeps them in memory for this run only. QQ must be signed in with system notifications on, and Fly Island needs Full Disk Access.",
  telegramReceive: "Receive TG notifications",
  telegramHint: "In Telegram Desktop under Notifications and Sounds, enable desktop notifications and use Windows notifications. Click an island notification to open its chat. Previews are kept in memory.",
  telegramAccess: "Windows notification access",
  wechatTitle: "WeChat reminders",
  wechatHint: "Watches WeChat desktop taskbar reminders; with message previews on, it reads only contacts, group chats and File Transfer Assistant and hides official accounts such as public and service accounts. WeChat must stay signed in.",
  wechatHintMac: "Reads the WeChat notifications macOS already delivered in Notification Center, in memory for this run only: nothing is read from or written to WeChat itself. WeChat must stay signed in with system notifications on.",
};

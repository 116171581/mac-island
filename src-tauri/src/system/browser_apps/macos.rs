//! Which foreground programs count as a web browser, for "tuck while a browser is in front".
//!
//! A program counts when the system offers it for `http` links, or when its bundle
//! executable carries one of the names below — a browser started from a DMG or a
//! folder of its own is still a browser.

use std::{collections::HashSet, path::Path, time::{Duration, Instant}};

const REFRESH_INTERVAL: Duration = Duration::from_secs(60);

const BROWSER_EXECUTABLES: &[&str] = &[
    // International
    "Safari", "SafariTechnologyPreview", "Google Chrome", "Google Chrome Canary", "Chromium",
    "Firefox", "Firefox Developer Edition", "Brave Browser", "Microsoft Edge", "Arc", "Vivaldi",
    "Opera", "Opera GX", "Zen Browser", "Yandex", "LibreWolf", "Waterfox", "floorp", "Tor Browser",
    "Orion", "Dia", "qutebrowser", "DuckDuckGo", "Sidekick", "Ulaa", "Island",
    // China
    "360Chrome", "360browser", "QQBrowser", "SogouExplorer", "BaiduBrowser", "UCBrowser",
    "Maxthon", "2345Explorer", "HuaweiBrowser", "Quark", "Liebao",
];

/// Applications that embed a web view but are not browsers the user browses with.
const EMBEDDED_BROWSERS: &[&str] = &[
    "Electron", "Claude", "ChatGPT", "Slack", "Discord", "Notion", "Code Helper", "Cursor",
    "WeChat", "QQ", "com.apple.WebKit.WebContent",
];

#[derive(Default)]
pub(super) struct RegisteredBrowsers {
    paths: HashSet<String>,
    refreshed_at: Option<Instant>,
}

impl RegisteredBrowsers {
    pub(super) fn refresh_if_due(&mut self) {
        let now = Instant::now();
        if self.refreshed_at.is_some_and(|last| now.duration_since(last) < REFRESH_INTERVAL) {
            return;
        }
        self.refreshed_at = Some(now);
        self.paths = crate::platform::browser_apps::registered_browser_executables()
            .into_iter()
            .collect();
    }

    pub(super) fn contains(&self, image_path: Option<&str>) -> bool {
        let Some(path) = image_path else {
            return false;
        };
        if path.is_empty() {
            return false;
        }
        let name = Path::new(path).file_name().and_then(|name| name.to_str()).unwrap_or_default();
        if EMBEDDED_BROWSERS.iter().any(|embedded| embedded.eq_ignore_ascii_case(name)) {
            return false;
        }
        BROWSER_EXECUTABLES.iter().any(|known| known.eq_ignore_ascii_case(name)) || self.paths.contains(path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognizes_common_browsers_by_executable_name() {
        for path in [
            "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
            "/Applications/Safari.app/Contents/MacOS/Safari",
            "/Applications/Firefox.app/Contents/MacOS/firefox",
            "/Applications/Brave Browser.app/Contents/MacOS/Brave Browser",
            "/Applications/Microsoft Edge.app/Contents/MacOS/Microsoft Edge",
            "/System/Applications/Safari.app/Contents/MacOS/Safari",
            "/Users/user/Applications/Arc.app/Contents/MacOS/Arc",
            "/Applications/QQBrowser.app/Contents/MacOS/QQBrowser",
        ] {
            assert!(RegisteredBrowsers::default().contains(Some(path)), "{path}");
        }
    }

    #[test]
    fn embedded_browsers_and_other_apps_do_not_count() {
        let browsers = RegisteredBrowsers::default();
        for path in [
            "/Applications/Slack.app/Contents/Frameworks/Electron Framework.framework/Helpers/chrome_crashpad_handler",
            "/Applications/Claude.app/Contents/MacOS/Claude",
            "/System/Library/Frameworks/WebKit.framework/Versions/A/XPCServices/com.apple.WebKit.WebContent.xpc/Contents/MacOS/com.apple.WebKit.WebContent",
            "/usr/bin/true",
        ] {
            assert!(!browsers.contains(Some(path)), "{path}");
        }
        assert!(!browsers.contains(None));
        assert!(!browsers.contains(Some("")));
    }

    #[test]
    fn a_system_registered_browser_matches_by_full_path() {
        let mut browsers = RegisteredBrowsers::default();
        browsers.paths.insert("/opt/homebrew/Caskroom/chromium/Chromium.app/Contents/MacOS/Chromium".to_string());
        assert!(browsers.contains(Some("/opt/homebrew/Caskroom/chromium/Chromium.app/Contents/MacOS/Chromium")));
        assert!(!browsers.contains(Some("/opt/homebrew/Caskroom/chromium/Chromium.app/Contents/MacOS/Other")));
    }
}

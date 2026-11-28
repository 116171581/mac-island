//! 繁转简：Core Foundation 里 ICU 的 `Hant-Hans` 转换，对位 Windows 侧的
//! `LCMapStringEx(LCMAP_SIMPLIFIED_CHINESE)`。

use super::ffi;

/// `text` 的简体形式；系统无法转换时返回 `None`。
pub(crate) fn to_simplified(text: &str) -> Option<String> {
    if text.is_empty() {
        return Some(String::new());
    }
    ffi::string_transform(text, "Hant-Hans")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn traditional_text_becomes_simplified_and_the_rest_stays() {
        assert_eq!(to_simplified("[00:31.50] 劃一根火柴 將慵倦的夜點亮").as_deref(), Some("[00:31.50] 划一根火柴 将慵倦的夜点亮"));
        assert_eq!(to_simplified("Yesterday 晴天").as_deref(), Some("Yesterday 晴天"));
        assert_eq!(to_simplified("臺灣省").as_deref(), Some("台湾省"));
        assert_eq!(to_simplified("").as_deref(), Some(""));
    }
}

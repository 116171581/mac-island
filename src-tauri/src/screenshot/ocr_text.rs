//! 识别结果的空格清理：系统 OCR 会在汉字/假名/韩文之间夹空格，这里按同一规则还原。
//!
//! 两个平台都会用到它：Windows 的系统 OCR（`ocr.rs`）、内置模型与 macOS 的
//! Vision（`ocr_engine.rs` / `mac/ocr.rs`），所以单独放在共享模块里。

/// 汉字（含扩展/兼容区）、全角/中文标点、日文假名、韩文：两侧不留空格。
fn is_cjk_no_space(ch: char) -> bool {
    matches!(
        ch as u32,
        0x1100..=0x11FF   // Hangul Jamo
        | 0x2E80..=0x2FDF // CJK Radicals Supplement & Kangxi Radicals
        | 0x3001..=0x303F // CJK Symbols and Punctuation (excluding U+3000 space)
        | 0x3040..=0x309F // Hiragana
        | 0x30A0..=0x30FF // Katakana
        | 0x3100..=0x312F // Bopomofo
        | 0x3130..=0x318F // Hangul Compatibility Jamo
        | 0x31A0..=0x31FF // Bopomofo Extended, CJK Strokes, Katakana Phonetic Ext
        | 0x3400..=0x4DBF // CJK Unified Ideographs Extension A
        | 0x4E00..=0x9FFF // CJK Unified Ideographs
        | 0xA960..=0xA97F // Hangul Jamo Extended-A
        | 0xAC00..=0xD7FF // Hangul Syllables & Jamo Extended-B
        | 0xF900..=0xFAFF // CJK Compatibility Ideographs
        | 0xFE10..=0xFE1F // Vertical Forms
        | 0xFE30..=0xFE6F // CJK Compatibility Forms & Small Form Variants
        | 0xFF01..=0xFF9F // Fullwidth ASCII/punctuation & Halfwidth CJK/Katakana
        | 0xFFE0..=0xFFEE // Fullwidth symbol variants
        | 0x20000..=0x323AF // CJK Extensions B-I & Compatibility Supplement
    )
}

/// 统一的单行 OCR 空格清理：CJK/假名/韩文/全角标点相邻处去空格，其余空白折叠为单个空格。
pub(crate) fn normalize_ocr_line(text: &str) -> String {
    let mut output = String::with_capacity(text.len());
    let mut prev: Option<char> = None;
    let mut pending_space = false;
    for ch in text.chars() {
        if ch.is_whitespace() {
            if prev.is_some() {
                pending_space = true;
            }
            continue;
        }
        if pending_space {
            if let Some(left) = prev {
                if !is_cjk_no_space(left) && !is_cjk_no_space(ch) {
                    output.push(' ');
                }
            }
            pending_space = false;
        }
        output.push(ch);
        prev = Some(ch);
    }
    output
}

/// 保留换行的多行 OCR 空格清理。
pub(crate) fn normalize_ocr_text(text: &str) -> String {
    text.replace("\r\n", "\n")
        .replace('\r', "\n")
        .split('\n')
        .map(normalize_ocr_line)
        .collect::<Vec<_>>()
        .join("\n")
        .trim()
        .to_string()
}

/// 按同一规则拼接同一视觉行的多个片段。
pub(crate) fn join_ocr_fragments(fragments: &[&str]) -> String {
    normalize_ocr_line(&fragments.join(" "))
}

#[cfg(test)]
mod tests {
    use super::{join_ocr_fragments, normalize_ocr_line, normalize_ocr_text};

    #[test]
    fn normalize_and_join_ocr_spacing_matches_spec() {
        assert_eq!(normalize_ocr_line("微 信 电 脑 端"), "微信电脑端");
        assert_eq!(normalize_ocr_line("Hello world"), "Hello world");
        assert_eq!(normalize_ocr_line("Hello   world"), "Hello world");
        assert_eq!(normalize_ocr_line("使用 Windows 系统"), "使用Windows系统");
        assert_eq!(normalize_ocr_line("第 1 章 2026 年"), "第1章2026年");
        assert_eq!(join_ocr_fragments(&["电脑端", "截图"]), "电脑端截图");
        assert_eq!(join_ocr_fragments(&["Hello", "world"]), "Hello world");
        assert_eq!(join_ocr_fragments(&["使用", "Windows", "系统"]), "使用Windows系统");
        // 扩展区与兼容区汉字
        assert_eq!(normalize_ocr_line("㐀 㐁 𠀀 𠀁 豈 更"), "㐀㐁𠀀𠀁豈更");
        // 日文假名、韩文、全角/中文标点与全角空格
        assert_eq!(normalize_ocr_line("こ ん に ち は 世 界"), "こんにちは世界");
        assert_eq!(normalize_ocr_line("テ ス ト 123"), "テスト123");
        assert_eq!(normalize_ocr_line("한 글 테 스 트"), "한글테스트");
        assert_eq!(normalize_ocr_line("你好 ， 世界 ！ （ 测 试 ）"), "你好，世界！（测试）");
        assert_eq!(normalize_ocr_line("Hello ， 世界"), "Hello，世界");
        assert_eq!(normalize_ocr_line("微\u{3000}信 Hello\u{3000}world"), "微信Hello world");
        assert_eq!(normalize_ocr_text("微 信\r\nHello  world"), "微信\nHello world");
    }
}

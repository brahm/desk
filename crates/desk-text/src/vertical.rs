// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Which characters stand upright in vertical lines (W071).

/// Whether a character stands upright in a vertical line, as the letters
/// of Chinese, Japanese and Korean do, rather than turned a quarter turn
/// clockwise with the line, as Latin letters and digits are. It follows
/// the `U` and `Tu` values of the vertical orientation of Unicode
/// (UAX #50) over the blocks of these scripts and their punctuation,
/// whose upright forms the font gives through its `vert` feature.
pub fn upright_in_vertical(c: char) -> bool {
    matches!(
        u32::from(c),
        0x1100..=0x11FF // Hangul Jamo
            | 0x2E80..=0x2FFF // CJK radicals, Kangxi radicals, description
            | 0x3000..=0x303F // CJK symbols and punctuation
            | 0x3040..=0x30FF // Hiragana and katakana
            | 0x3100..=0x31FF // Bopomofo, Hangul compatibility, kanbun
            | 0x3200..=0x4DBF // Enclosed CJK, compatibility, extension A
            | 0x4E00..=0x9FFF // CJK unified ideographs
            | 0xA960..=0xA97F // Hangul Jamo extended A
            | 0xAC00..=0xD7FF // Hangul syllables and Jamo extended B
            | 0xF900..=0xFAFF // CJK compatibility ideographs
            | 0xFE10..=0xFE1F // Vertical forms
            | 0xFE30..=0xFE4F // CJK compatibility forms
            | 0xFF01..=0xFF60 // Fullwidth forms
            | 0xFFE0..=0xFFE6 // Fullwidth signs
            | 0x1F000..=0x1FAFF // Emoji and other pictographs
            | 0x20000..=0x3FFFF // CJK extensions B and beyond
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn w071_kanji_kana_and_their_punctuation_stand_and_latin_turns() {
        for c in ['漢', 'か', 'カ', '。', '「', '한', '！', 'ー'] {
            assert!(upright_in_vertical(c), "{c}");
        }
        for c in ['a', 'Z', '1', ' ', '.', 'ש', 'α'] {
            assert!(!upright_in_vertical(c), "{c}");
        }
    }
}

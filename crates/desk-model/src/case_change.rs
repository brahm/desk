// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Changing the characters themselves, as Edit > Transformations does in
//! Pages 15.4 (W054): their case, which unlike capitalization (FMT-07) is
//! not a matter of how the text is drawn, and the forms of whole and of
//! half width of Chinese, Japanese and Korean text (W071).

use crate::{Edit, ModelError, Op, Position, Run};

/// A change of the characters: of their case, or of the room they take.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CaseChange {
    /// Make Upper Case: every letter in upper case.
    Upper,
    /// Make Lower Case: every letter in lower case.
    Lower,
    /// Capitalize: the first letter of every word in upper case and the
    /// others in lower case, a word being what lies between spaces, tabs
    /// and line breaks, as in macOS.
    Capitalize,
    /// Make Characters Full Width: the letters, digits, signs and spaces of
    /// ASCII and the katakana of half a width in the forms as wide as a
    /// Chinese character (PXV-43).
    FullWidth,
    /// Make Characters Half Width: those forms, and katakana, in the ones
    /// of half that width.
    HalfWidth,
}

/// The katakana and the signs of Japanese that have a form of half a width,
/// in the order of those forms, which start at U+FF61.
const KANA: &str = "。「」、・ヲァィゥェォャュョッーアイウエオカキクケコサシスセソタチツテトナニヌネノハヒフヘホマミムメモヤユヨラリルレロワン゛゜";

/// The marks of half a width that voice the kana before them.
const VOICED: char = '\u{ff9e}';
const HALF_VOICED: char = '\u{ff9f}';

/// The character `by` places after another.
fn after(c: char, by: u32) -> char {
    char::from_u32(c as u32 + by).unwrap_or(c)
}

/// The form of half a width of a kana or a sign of Japanese.
fn half_kana(c: char) -> Option<char> {
    if !('、'..='ー').contains(&c) {
        return None;
    }
    let place = KANA.chars().position(|kana| kana == c)?;
    char::from_u32(0xff61 + place as u32)
}

/// Adds a character in its form as wide as a Chinese character.
fn widen(c: char, out: &mut String) {
    // A mark that voices joins the kana before it, which it follows in the
    // forms of half a width.
    let voiced = out.chars().next_back().and_then(|kana| match (c, kana) {
        (VOICED, 'ウ') => Some('ヴ'),
        (VOICED, 'カ'..='ト' | 'ハ'..='ホ') if half_kana(kana).is_some() && kana != 'ッ' => {
            Some(after(kana, 1))
        }
        (HALF_VOICED, 'ハ' | 'ヒ' | 'フ' | 'ヘ' | 'ホ') => Some(after(kana, 2)),
        _ => None,
    });
    if let Some(voiced) = voiced {
        out.pop();
        out.push(voiced);
        return;
    }
    out.push(match c {
        ' ' => '\u{3000}',
        '!'..='~' => after(c, 0xfee0),
        '\u{ff61}'..='\u{ff9f}' => KANA.chars().nth(c as usize - 0xff61).unwrap_or(c),
        _ => c,
    });
}

/// Adds a character in its form of half the width of a Chinese character.
fn narrow(c: char, out: &mut String) {
    let voiced = |by: u32, mark: char| {
        let kana = char::from_u32(c as u32 - by).and_then(half_kana)?;
        Some([kana, mark])
    };
    let half = match c {
        '\u{3000}' => Some(' '),
        '！'..='～' => char::from_u32(c as u32 - 0xfee0),
        _ => half_kana(c),
    };
    let pair = match c {
        _ if half.is_some() => None,
        'ヴ' => half_kana('ウ').map(|kana| [kana, VOICED]),
        'カ'..='ポ' => voiced(1, VOICED).or_else(|| voiced(2, HALF_VOICED)),
        _ => None,
    };
    match pair {
        Some(pair) => out.extend(pair),
        None => out.push(half.unwrap_or(c)),
    }
}

impl CaseChange {
    /// The text changed, given whether the character before it ends a
    /// word; and whether its last character ends one.
    pub fn apply(self, text: &str, after_space: bool) -> (String, bool) {
        let mut out = String::with_capacity(text.len());
        let mut word_start = after_space;
        for c in text.chars() {
            match self {
                Self::Upper => out.extend(c.to_uppercase()),
                Self::Lower => out.extend(c.to_lowercase()),
                Self::FullWidth => widen(c, &mut out),
                Self::HalfWidth => narrow(c, &mut out),
                Self::Capitalize if word_start => out.extend(c.to_uppercase()),
                Self::Capitalize => out.extend(c.to_lowercase()),
            }
            word_start = c.is_whitespace();
        }
        (out, word_start)
    }

    /// Whether a text has a character with a form of the other width, for a
    /// change of the width; the changes of the case say yes to any text.
    pub fn changes(self, text: &str) -> bool {
        let mut out = String::new();
        text.chars().any(|c| {
            out.clear();
            match self {
                Self::FullWidth => widen(c, &mut out),
                Self::HalfWidth => narrow(c, &mut out),
                Self::Upper | Self::Lower | Self::Capitalize => return true,
            }
            !out.chars().eq([c])
        })
    }
}

impl Edit {
    /// Changes the characters of the text between two positions, keeping its
    /// formatting, and gives the position where the changed text now ends,
    /// which moves when a letter changes length (ß becomes SS). Fields,
    /// such as page numbers and the marks of notes, stay as they are.
    pub fn change_case(
        &mut self,
        start: Position,
        end: Position,
        case: CaseChange,
    ) -> Result<Position, ModelError> {
        let mut end = end;
        for (id, range) in self.document().paragraph_ranges(start, end)? {
            let paragraph = self.document().paragraph(id)?;
            let text = paragraph.text();
            let mut after_space = text
                .get(..range.start)
                .and_then(|t| t.chars().next_back())
                .is_none_or(char::is_whitespace);
            let old = paragraph.slice(range.clone())?;
            let runs: Vec<Run> = old
                .iter()
                .map(|run| {
                    if matches!(run.attrs.field, Some(Some(_))) {
                        after_space = false;
                        return run.clone();
                    }
                    let (changed, space) = case.apply(run.text(), after_space);
                    after_space = space;
                    Run::with_attrs(&changed, run.style, run.attrs.clone())
                })
                .collect();
            if runs == old {
                continue;
            }
            let length: usize = runs.iter().map(Run::len).sum();
            if id == end.paragraph {
                end.offset = range.start + length;
            }
            self.apply(Op::ReplaceText {
                paragraph: id,
                range,
                runs,
            })?;
        }
        Ok(end)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{CharAttrs, Document, Editor, FontWeight};

    /// PXV-43, NXVI-63: the forms of a whole and of half the width of a
    /// Chinese character, there and back.
    #[test]
    fn pxv_43_characters_take_the_forms_of_another_width() {
        let full = |text: &str| CaseChange::FullWidth.apply(text, true).0;
        let half = |text: &str| CaseChange::HalfWidth.apply(text, true).0;
        assert_eq!(full("Desk 2.0~"), "Ｄｅｓｋ　２．０～");
        assert_eq!(half("Ｄｅｓｋ　２．０～"), "Desk 2.0~");
        assert_eq!(half("カタカナ、ガパヴー。"), "ｶﾀｶﾅ､ｶﾞﾊﾟｳﾞｰ｡");
        assert_eq!(full("ｶﾀｶﾅ､ｶﾞﾊﾟｳﾞｰ｡"), "カタカナ、ガパヴー。");
        for kana in KANA.chars().chain('ガ'..='ポ') {
            let kana = kana.to_string();
            assert_eq!(full(&half(&kana)), kana);
        }
        // What has one form stays, and so does a mark after no kana of its
        // own.
        for same in ["漢字", "ひらがな", "çã", "ヮ"] {
            assert_eq!((full(same), half(same)), (same.into(), same.into()));
        }
        assert_eq!(full("ﾅﾞ"), "ナ゛");
        let on = |text: &str| {
            (
                CaseChange::FullWidth.changes(text),
                CaseChange::HalfWidth.changes(text),
            )
        };
        assert_eq!(on("Desk 漢字"), (true, false));
        assert_eq!(on("Ｄｅｓｋ　漢字"), (false, true));
        assert_eq!(on("漢字"), (false, false));
    }

    #[test]
    fn pxv_05_the_case_of_the_characters_changes() {
        let (text, end) = CaseChange::Upper.apply("straße", true);
        assert_eq!(text, "STRASSE");
        assert!(!end);
        assert_eq!(CaseChange::Lower.apply("São PAULO", true).0, "são paulo");
        assert_eq!(
            CaseChange::Capitalize
                .apply("the qUICK brown\tfox's den", true)
                .0,
            "The Quick Brown\tFox's Den"
        );
        // Inside a word, the first letter stays small.
        assert_eq!(CaseChange::Capitalize.apply("ORLD", false).0, "orld");
    }

    #[test]
    fn pxv_05_changing_case_keeps_the_formatting_and_moves_the_end() {
        let mut editor = Editor::new(Document::new_word_processing());
        let paragraph = editor.document().start().paragraph;
        let bold = CharAttrs {
            weight: Some(FontWeight::BOLD),
            ..CharAttrs::default()
        };
        editor
            .edit("Typing", |edit| {
                edit.insert_text(Position::new(paragraph, 0), "große Straße")
            })
            .unwrap();
        editor
            .edit("Bold", |edit| {
                edit.set_character_attrs(
                    Position::new(paragraph, 7),
                    Position::new(paragraph, 14),
                    &bold,
                )
            })
            .unwrap();
        let end = editor
            .edit("Make Upper Case", |edit| {
                edit.change_case(
                    Position::new(paragraph, 0),
                    Position::new(paragraph, 14),
                    CaseChange::Upper,
                )
            })
            .unwrap();
        let p = editor.document().paragraph(paragraph).unwrap();
        assert_eq!(p.text(), "GROSSE STRASSE");
        assert_eq!(end, Position::new(paragraph, 14));
        let runs: Vec<&Run> = p.runs().collect();
        assert_eq!(runs.len(), 2);
        assert_eq!(runs[0].text(), "GROSSE ");
        assert_eq!(runs[1].text(), "STRASSE");
        assert_eq!(runs[1].attrs.weight, Some(FontWeight::BOLD));
        editor.undo().unwrap();
        assert_eq!(
            editor.document().paragraph(paragraph).unwrap().text(),
            "große Straße"
        );
    }
}

// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The reading over the characters of a word (W071).

use std::sync::Arc;

use crate::text_nav::Spot;

use super::{TextEditor, at_spot};

/// The run of characters of one script of Chinese and Japanese around an
/// offset of a text: kanji, hiragana or katakana (W071).
fn cjk_run(text: &str, offset: usize) -> Option<std::ops::Range<usize>> {
    fn script(c: char) -> Option<u8> {
        match c {
            '\u{3400}'..='\u{4DBF}'
            | '\u{4E00}'..='\u{9FFF}'
            | '\u{F900}'..='\u{FAFF}'
            | '\u{3005}' => Some(0),
            '\u{3040}'..='\u{309F}' => Some(1),
            '\u{30A0}'..='\u{30FF}' | '\u{31F0}'..='\u{31FF}' => Some(2),
            _ => None,
        }
    }
    // The character after the offset, or before it at the end of a run;
    // kanji first, which readings go over.
    let after = text.get(offset..)?.chars().next().and_then(script);
    let before = text.get(..offset)?.chars().next_back().and_then(script);
    let kind = if before == Some(0) {
        0
    } else {
        after.or(before)?
    };
    let start = text[..offset]
        .char_indices()
        .rev()
        .take_while(|(_, c)| script(*c) == Some(kind))
        .last()
        .map_or(offset, |(i, _)| i);
    let end = text[offset..]
        .char_indices()
        .find(|(_, c)| script(*c) != Some(kind))
        .map_or(text.len(), |(i, _)| offset + i);
    (start < end).then_some(start..end)
}

impl TextEditor {
    /// The selection, or the word at the cursor when nothing is
    /// selected: for Chinese and Japanese, whose words the rules of
    /// Unicode split into single characters, the run of kanji, or of
    /// kana, around it.
    fn selection_or_word(&self) -> (Spot, Spot) {
        let (mut start, mut end) = self.selection().ordered();
        if start == end {
            let state = self.state.borrow();
            if let Some(paragraph) = state.editor.document().body().get(start.paragraph) {
                let text = paragraph.text();
                if let Some(word) = cjk_run(&text, start.offset).or_else(|| {
                    desk_lang::words(&text)
                        .into_iter()
                        .find(|r| r.start <= start.offset && start.offset <= r.end)
                }) {
                    start.offset = word.start;
                    end.offset = word.end;
                }
            }
        }
        (start, end)
    }

    /// The reading over the text at the start of the selection, its
    /// phonetic guide (W071).
    pub fn phonetic_guide(&self) -> Option<String> {
        let (start, _) = self.selection_or_word();
        let state = self.state.borrow();
        let paragraph = state.editor.document().body().get(start.paragraph)?;
        let mut at = 0;
        for run in paragraph.runs() {
            let end = at + run.len();
            if start.offset < end || (start.offset == end && end == paragraph.text().len()) {
                return run.attrs.ruby.clone().flatten().map(|r| r.to_string());
            }
            at = end;
        }
        None
    }

    /// Puts a reading over the selected text, or over the word at the
    /// cursor, as Phonetic Guide Text of Pages 15.4 does; none, or an
    /// empty one, takes it away (W071).
    pub fn set_phonetic_guide(&self, reading: Option<&str>) {
        let (start, end) = self.selection_or_word();
        if start == end {
            return;
        }
        let reading: Option<Arc<str>> = reading
            .map(str::trim)
            .filter(|r| !r.is_empty())
            .map(Arc::from);
        let name = if reading.is_some() {
            "Phonetic Guide Text"
        } else {
            "Remove Phonetic Guide Text"
        };
        self.format_edit(name, move |edit| {
            let document = edit.document();
            let from = at_spot(document, start)?;
            let to = at_spot(document, end)?;
            edit.set_ruby(from, to, reading)
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn w071_a_reading_goes_over_the_kanji_around_the_cursor() {
        let text = "東京へ行く";
        assert_eq!(cjk_run(text, 3), Some(0..6));
        assert_eq!(cjk_run(text, 6), Some(0..6));
        assert_eq!(cjk_run(text, 9), Some(9..12));
        assert_eq!(cjk_run("abc", 1), None);
    }
}

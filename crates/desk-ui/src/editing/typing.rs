// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Typing: the text that takes the place of the selection, its correction
//! as it is typed, deleting, and the breaks (TXT-04, TXT-07, EST-04).

use std::sync::Arc;

use desk_model::{CharAttrs, ModelError, ParaAttrs, Position, Section, Start};

use crate::text_nav::{self, Selection, Spot};

use super::{TextEditor, at_spot, detect_link, in_list};

/// A break that Insert puts at the cursor (EST-04, EST-08, EST-09,
/// EST-16).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BreakKind {
    /// The text after it starts a new page.
    Page,
    /// The text after it starts the next column.
    Column,
    /// The text after it starts a new layout, with the columns of the one
    /// it is in.
    Layout,
    /// The text after it starts a new section on a new page.
    Section,
}

/// Makes the corrections of the word that ends at a position, as typing
/// a space or a punctuation mark after it does (TXT-07), and gives where
/// the position is after them.
pub(super) fn autocorrect(
    edit: &mut desk_model::Edit,
    at: desk_model::Position,
    options: &desk_model::AutoCorrect,
) -> Result<desk_model::Position, ModelError> {
    let text = edit.document().paragraph(at.paragraph)?.text();
    let Some(correction) = options.correct(text.get(..at.offset).unwrap_or_default()) else {
        return Ok(at);
    };
    let found = desk_model::Found {
        paragraph: at.paragraph,
        index: 0,
        range: correction.range.clone(),
        story: None,
    };
    let end = edit.replace_found(&found, &correction.text)?;
    if let Some(raised) = &correction.superscript {
        let start = correction.range.start;
        edit.set_character_attrs(
            desk_model::Position::new(at.paragraph, start + raised.start),
            desk_model::Position::new(at.paragraph, start + raised.end),
            &CharAttrs {
                baseline: Some(desk_model::Baseline::Superscript),
                ..CharAttrs::default()
            },
        )?;
    }
    Ok(desk_model::Position::new(
        at.paragraph,
        at.offset + end.offset - correction.range.end,
    ))
}

/// Corrects the misspelled word that ends at `at` when the dictionary has
/// one suggestion for it (TXT-07), and returns where `at` moved.
fn accept_single_suggestion(
    edit: &mut desk_model::Edit,
    at: desk_model::Position,
) -> Result<desk_model::Position, ModelError> {
    let document = edit.document();
    let paragraph = document.paragraph(at.paragraph)?;
    let text = paragraph.text();
    let mistakes = crate::spelling::mistakes(document.styles(), paragraph, true, false);
    let Some(mistake) = mistakes.iter().find(|m| m.range.end == at.offset) else {
        return Ok(at);
    };
    if crate::spelling::is_left_as_typed(&text[mistake.range.clone()]) {
        return Ok(at);
    }
    let suggestions = mistake.suggestions(&text);
    let [suggestion] = suggestions.as_slice() else {
        return Ok(at);
    };
    let found = desk_model::Found {
        paragraph: at.paragraph,
        index: 0,
        range: mistake.range.clone(),
        story: None,
    };
    let end = edit.replace_found(&found, suggestion)?;
    Ok(desk_model::Position::new(at.paragraph, end.offset))
}

impl TextEditor {
    /// Replaces the selection with text, as one action of the history.
    pub fn replace_selection(&self, name: &str, text: &str) {
        if self.refuse_if_locked() {
            return;
        }
        let before = self.selection();
        let (start, end) = before.ordered();
        if self.toc_refuses(start, end) {
            return;
        }
        let typing = name == "Typing" && start == end;
        // An edit that changes nothing enters no history, joined or not.
        let recorded = self.state.borrow().editor.recorded();
        let result = {
            let mut state = self.state.borrow_mut();
            let continuing = typing && state.typing;
            let pending = if start == end {
                state.pending.take()
            } else {
                None
            };
            let preferences = crate::preferences::get();
            let edits = |edit: &mut desk_model::Edit| {
                let document = edit.document();
                let from = at_spot(document, start)?;
                let to = at_spot(document, end)?;
                let (at, replaced) = if start == end {
                    (from, None)
                } else {
                    let look = document.run_at(from)?;
                    (edit.delete(from, to)?, Some(look))
                };
                let mut chars = text.chars();
                let typed = match (chars.next(), chars.next()) {
                    (Some(c), None) if name == "Typing" => Some(c),
                    _ => None,
                };
                let before = edit.document().paragraph(at.paragraph)?.text();
                let before = before.get(..at.offset).unwrap_or_default();
                // Smart quotes and dashes (TXT-06, PXV-08).
                let mut at = at;
                let quoted;
                let text = match typed {
                    Some(c @ ('"' | '\'')) if preferences.smart_quotes => {
                        quoted = preferences.quotes.smart_quote(before, c);
                        quoted.as_str()
                    }
                    Some(c) if preferences.smart_dashes && desk_model::smart_dash(before, c) => {
                        let hyphen = desk_model::Position::new(at.paragraph, at.offset - 1);
                        at = edit.delete(hyphen, at)?;
                        "\u{2014}"
                    }
                    _ => text,
                };
                let after = edit.insert_text_like(at, text, replaced.as_ref())?;
                if let Some(pending) = &pending {
                    edit.set_character_attrs(at, after, pending)?;
                }
                // The corrections of the word that the character ends
                // (TXT-07).
                if let Some(c) = typed
                    && c.is_whitespace()
                {
                    detect_link(edit, at, &preferences)?;
                }
                // The corrections of the word come after, as an action of
                // their own (PXV-07).
                let word_end = typed.filter(|&c| desk_model::ends_word(c)).map(|_| at);
                Ok((Spot::of(edit.document(), after), word_end))
            };
            if continuing {
                state.editor.edit_continuing(name, edits)
            } else {
                state.editor.edit(name, edits).map(|spot| (spot, false))
            }
        };
        let (result, word_end) = match result {
            Ok(((spot, word_end), joined)) => (Ok((spot, joined)), word_end),
            Err(error) => (Err(error), None),
        };
        match result {
            // The letter joins the typing before it: Undo goes back to
            // where that started.
            Ok((Some(spot), true)) => {
                let after = Selection::cursor(spot);
                if let Some(last) = self.state.borrow_mut().undo.last_mut() {
                    last.1 = after;
                }
                self.after_change(after);
            }
            Ok((spot, false)) => {
                let entered = self.state.borrow().editor.recorded() > recorded;
                self.finish_edit(before, Ok(spot.filter(|_| entered)));
            }
            Ok((None, true)) => {}
            Err(error) => self.finish_edit(before, Err(error)),
        }
        if let Some(at) = word_end {
            self.correct_word(at);
        }
        self.state.borrow_mut().typing = typing;
    }

    /// Makes the corrections of the word that ends at a position, after
    /// the character that ends it was typed, as an action of its own: as
    /// in Pages '09 and 15.4, the first Undo brings back what was typed,
    /// as "1/2 " for "½ ", and the next one takes back the typing (TXT-07,
    /// PXV-07).
    fn correct_word(&self, at: desk_model::Position) {
        let before = self.selection();
        let text = |state: &super::State| {
            let paragraph = state.editor.document().paragraph(at.paragraph);
            paragraph.map(|p| p.text()).unwrap_or_default()
        };
        let result = {
            let mut state = self.state.borrow_mut();
            let preferences = crate::preferences::get();
            let depth = state.editor.recorded();
            let typed = text(&state);
            let word = typed.get(..at.offset).unwrap_or_default();
            if super::spelling::never_corrected(word) {
                return;
            }
            let corrected = state.editor.edit("Replace", |edit| {
                let typed_end = desk_model::Position::new(at.paragraph, at.offset);
                let cursor = at_spot(edit.document(), before.focus)?;
                let mut corrected = autocorrect(edit, typed_end, &preferences.autocorrect)?;
                if preferences.accept_single_suggestion {
                    corrected = accept_single_suggestion(edit, corrected)?;
                }
                let mut after = cursor;
                if after.paragraph == at.paragraph && after.offset >= at.offset {
                    after.offset = after.offset + corrected.offset - at.offset;
                }
                Ok(Spot::of(edit.document(), after))
            });
            match corrected {
                Ok(spot) if state.editor.recorded() > depth => {
                    let now = text(&state);
                    state.keep_correction(at, &typed, &now);
                    Ok(spot)
                }
                Ok(_) => return,
                Err(error) => Err(error),
            }
        };
        self.finish_edit(before, result);
    }

    /// Deletes the selection, or what a key deletes next to the cursor.
    pub(super) fn delete(&self, forward: bool, word: bool) {
        let before = self.selection();
        let (start, end) = if before.is_empty() {
            let document = self.state.borrow().editor.snapshot();
            // From where the cursor shows, past text the view hides
            // (REV-04).
            let from = text_nav::skip_hidden(&document, before.focus, forward);
            let other = if word {
                text_nav::move_word(&document, from, forward)
            } else {
                text_nav::move_char(&document, from, forward)
            };
            if other == from {
                return;
            }
            Selection {
                anchor: from,
                focus: other,
            }
            .ordered()
        } else {
            before.ordered()
        };
        if self.toc_refuses(start, end) {
            return;
        }
        let result = {
            let mut state = self.state.borrow_mut();
            state.editor.edit("Delete", |edit| {
                let document = edit.document();
                let from = at_spot(document, start)?;
                let to = at_spot(document, end)?;
                // Tracked, the Delete key goes past the text it deletes,
                // which stays (W148).
                let at = if forward && before.is_empty() {
                    edit.delete_forward(from, to)?
                } else {
                    edit.delete(from, to)?
                };
                Ok(Spot::of(edit.document(), at))
            })
        };
        self.finish_edit(before, result);
    }

    /// Splits the paragraph at the cursor, as Return does. A paragraph
    /// that starts with a marker such as "1. " becomes an item of a list
    /// first, when automatic lists are on (LST-01), and Return in an
    /// empty item ends the list instead (LST-02).
    pub(crate) fn split(&self) {
        let before = self.selection();
        let (start, end) = before.ordered();
        if self.toc_refuses(start, end) {
            return;
        }
        let preferences = crate::preferences::get();
        let automatic = preferences.automatic_lists;
        let result = {
            let mut state = self.state.borrow_mut();
            state.editor.edit("Typing", |edit| {
                let document = edit.document();
                let from = at_spot(document, start)?;
                let to = at_spot(document, end)?;
                if start == end && in_list(document, from.paragraph) {
                    let paragraph = document.paragraph(from.paragraph)?;
                    if paragraph.is_empty() {
                        edit.set_list_style(from, from, None)?;
                        return Ok((Spot::of(edit.document(), from), None));
                    }
                }
                let mut at = if start == end {
                    detect_link(edit, from, &preferences)?;
                    from
                } else {
                    edit.delete(from, to)?
                };
                if automatic && let Some(len) = edit.list_from_marker(at.paragraph)? {
                    at.offset = at.offset.saturating_sub(len);
                }
                let after = edit.split_paragraph(at)?;
                Ok((
                    Spot::of(edit.document(), after),
                    (start == end).then_some(at),
                ))
            })
        };
        let (result, word_end) = match result {
            Ok((spot, word_end)) => (Ok(spot), word_end),
            Err(error) => (Err(error), None),
        };
        self.finish_edit(before, result);
        // Return ends a word too, and its corrections are an action of
        // their own, as after a space (W064).
        if let Some(at) = word_end {
            self.correct_word(at);
        }
    }

    /// Puts a break at the cursor, or in place of the selection: the
    /// paragraph splits there, and the text after the break starts a
    /// page, a column, a layout or a section.
    pub fn insert_break(&self, kind: BreakKind) {
        // The text of a box has columns to break, and no pages.
        let in_box = matches!(self.story(), Some(desk_model::Story::TextBox(_)));
        let in_columns = in_box && kind == BreakKind::Column;
        if self.is_page_layout() && !in_columns {
            // A page layout document has pages, not text to break: a
            // page break adds a page (INT-03).
            if kind == BreakKind::Page {
                self.add_layout_page();
            }
            return;
        }
        if self.story().is_some() && !in_columns {
            // Not in headers, footers and notes, as in Pages.
            return;
        }
        let before = self.selection();
        let (start, end) = before.ordered();
        if self.toc_refuses(start, end) {
            return;
        }
        let result = {
            let mut state = self.state.borrow_mut();
            state.editor.edit("Insert Break", |edit| {
                let document = edit.document();
                let from = at_spot(document, start)?;
                let to = at_spot(document, end)?;
                let at = edit.delete(from, to)?;
                let index = edit.document().body().index_of(at.paragraph).unwrap_or(0);
                let (_, layout) = edit.document().layout_at(index);
                let after = edit.split_paragraph(at)?;
                let attrs = match kind {
                    BreakKind::Page => ParaAttrs {
                        page_break_before: Some(true),
                        ..ParaAttrs::default()
                    },
                    BreakKind::Column => ParaAttrs {
                        column_break_before: Some(true),
                        ..ParaAttrs::default()
                    },
                    BreakKind::Layout => ParaAttrs {
                        start: Some(Some(Arc::new(Start::Layout(layout)))),
                        ..ParaAttrs::default()
                    },
                    BreakKind::Section => ParaAttrs {
                        start: Some(Some(Arc::new(Start::Section(Section::default(), layout)))),
                        ..ParaAttrs::default()
                    },
                };
                edit.set_paragraph_attrs(after, after, &attrs)?;
                Ok(Spot::of(edit.document(), after))
            })
        };
        self.finish_edit(before, result);
    }

    /// Adds an empty page after the one of the cursor and puts the cursor
    /// there (PS-2566). What followed starts the page after it.
    pub fn add_page(&self) {
        if self.is_page_layout() {
            self.add_layout_page();
            return;
        }
        self.leave_story(None);
        let before = self.selection();
        let page = self.cursor_page().unwrap_or(0);
        let Some((_, end)) = self.page_text_range(page) else {
            return;
        };
        if self.toc_refuses(end, end) {
            return;
        }
        let result = {
            let mut state = self.state.borrow_mut();
            state.editor.edit("Add Page", |edit| {
                let breaks = ParaAttrs {
                    page_break_before: Some(true),
                    ..ParaAttrs::default()
                };
                let blank = edit.split_paragraph(at_spot(edit.document(), end)?)?;
                edit.set_paragraph_attrs(blank, blank, &breaks)?;
                let body = edit.document().body();
                let index = body.index_of(blank.paragraph).unwrap_or(0);
                // The rest of a paragraph that went on to the next page, or
                // the paragraph that began it.
                let rest = match body.get(index).is_some_and(|p| !p.is_empty()) {
                    true => Some(edit.split_paragraph(blank)?),
                    false => body.get(index + 1).map(|next| Position::new(next.id(), 0)),
                };
                if let Some(rest) = rest {
                    edit.set_paragraph_attrs(rest, rest, &breaks)?;
                }
                Ok(Spot::of(edit.document(), blank))
            })
        };
        self.finish_edit(before, result);
    }
}

#[cfg(test)]
mod tests {
    use desk_model::{Document, Editor, Language};

    use super::*;

    #[test]
    fn txt_07_a_misspelling_with_one_suggestion_is_corrected() {
        if desk_lang::speller("en-US").is_none() {
            return;
        }
        let english = CharAttrs {
            language: Some(Language::new("en-US")),
            ..CharAttrs::default()
        };
        let correct = |text: &str| {
            let mut editor = Editor::new(Document::new_word_processing());
            let start = editor.document().start();
            editor
                .edit("Typing", |edit| {
                    let end = edit.insert_text(start, text)?;
                    edit.set_character_attrs(start, end, &english)?;
                    accept_single_suggestion(edit, end)
                })
                .unwrap();
            editor.document().body().get(0).unwrap().text().to_string()
        };
        // The dictionary has one suggestion for "acheive", and three for
        // "recieve".
        assert_eq!(correct("We acheive"), "We achieve");
        assert_eq!(correct("We recieve"), "We recieve");
        assert_eq!(correct("We achieve"), "We achieve");
    }
}

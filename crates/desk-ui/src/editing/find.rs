// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Find and Replace, and the counts of the text (TXT-09, DOC-20).

use desk_model::{Story, StyleId};

use crate::text_nav::{self, Selection, Spot};

use super::{TextEditor, Unit, stories};

impl TextEditor {
    /// The word at the cursor or the start of the selection, when there is
    /// one: what Never Hyphenate takes.
    pub fn word_at_cursor(&self) -> Option<String> {
        let state = self.state.borrow();
        let document = state.editor.document();
        let (start, _) = state.selection.ordered();
        let text = document.body().get(start.paragraph)?.text();
        desk_lang::words(&text)
            .into_iter()
            .find(|r| r.start <= start.offset && start.offset <= r.end)
            .map(|r| text[r].to_owned())
    }

    /// The text that the Writing Tools look up (INT-20): the selection,
    /// or the word at the cursor.
    pub fn lookup_text(&self) -> String {
        let selection = self.selection();
        if !selection.is_empty() {
            return self.selected_text();
        }
        let word = self.unit_at(selection.focus, Unit::Word);
        let (start, end) = word.ordered();
        let state = self.state.borrow();
        state
            .editor
            .document()
            .body()
            .get(start.paragraph)
            .filter(|_| start.paragraph == end.paragraph)
            .and_then(|p| p.text().get(start.offset..end.offset).map(str::to_owned))
            .unwrap_or_default()
            .trim()
            .to_owned()
    }

    /// The counts of the document, and of the selection when there is
    /// one (INT-20).
    pub fn statistics(&self) -> (desk_model::Statistics, Option<desk_model::Statistics>) {
        let all = self.state.borrow().editor.document().statistics();
        (all, self.selection_statistics())
    }

    /// The counts of the text selected, when there is some (DOC-20).
    pub fn selection_statistics(&self) -> Option<desk_model::Statistics> {
        let state = self.state.borrow();
        let document = state.editor.document();
        let (start, end) = state.selection.ordered();
        (start != end)
            .then(|| {
                document
                    .statistics_between(start.position(document)?, end.position(document)?)
                    .ok()
            })
            .flatten()
    }

    /// The lines of the document, and of the selection when there is one
    /// (DOC-20).
    pub fn line_counts(&self) -> (usize, Option<usize>) {
        let state = self.state.borrow();
        let (start, end) = state.selection.ordered();
        let selected = (start != end).then(|| {
            state
                .layout
                .lines_between((start.paragraph, start.offset), (end.paragraph, end.offset))
        });
        (state.layout.line_count(), selected)
    }

    /// Everything that a search finds in the document, and in its
    /// headers, footers and notes (TXT-12, TXT-13).
    pub fn find(&self, query: &desk_model::Query) -> Vec<desk_model::Found> {
        let stories = self.all_stories();
        let state = self.state.borrow();
        Self::main_document(&state).find_everywhere(query, &stories)
    }

    /// The headers, footers, notes, text boxes and shapes with text that
    /// the pages show.
    pub fn all_stories(&self) -> Vec<Story> {
        stories::story_pages(Self::main_layout(&self.state.borrow()))
            .into_iter()
            .map(|(story, _)| story)
            .collect()
    }

    /// Whether any text uses a style: in the body, or in a header, a
    /// footer, a note, a text box or a shape, or a title or a caption, one
    /// turned off too (STY-09).
    pub fn style_used(&self, style: StyleId) -> bool {
        let stories = self.all_stories();
        let state = self.state.borrow();
        let document = Self::main_document(&state);
        !document.style_uses(style).is_empty()
            || stories.iter().any(|&story| {
                !document
                    .with_body(document.story_paragraphs(story))
                    .style_uses(style)
                    .is_empty()
            })
            || document.objects().use_style(style)
    }

    /// Selects a piece of text that a search found, and shows it, in the
    /// header, footer or note it is in.
    pub fn select_found(&self, found: &desk_model::Found) {
        self.go_to_story(found.story);
        self.state.borrow_mut().typing = false;
        self.select(Selection {
            anchor: Spot {
                paragraph: found.index,
                offset: found.range.start,
            },
            focus: Spot {
                paragraph: found.index,
                offset: found.range.end,
            },
        });
    }

    /// Scrolls to the selection (Jump to Selection).
    pub fn show_selection(&self) {
        let selection = self.selection();
        self.select(selection);
    }

    /// The page, from 0, that a piece of text is on.
    pub fn page_of(&self, found: &desk_model::Found) -> Option<usize> {
        let state = self.state.borrow();
        let layout = Self::main_layout(&state);
        match found.story {
            Some(story) => stories::story_pages(layout)
                .into_iter()
                .find(|(s, _)| *s == story)
                .map(|(_, page)| page),
            None => {
                let spot = Spot {
                    paragraph: found.index,
                    offset: found.range.start,
                };
                text_nav::caret(layout, spot).map(|c| c.page)
            }
        }
    }

    /// Replaces a piece of text that a search found, as one action of the
    /// history, and puts the cursor after it.
    pub fn replace_found(&self, found: &desk_model::Found, with: &str) {
        self.go_to_story(found.story);
        let before = self.selection();
        let result = self.state.borrow_mut().editor.edit("Replace", |edit| {
            let after = edit.replace_found(found, with)?;
            Ok(Spot::of(edit.document(), after))
        });
        self.finish_edit(before, result);
    }

    /// Replaces everything a search finds, in the body and in the
    /// headers, footers and notes, as one action of the history, and
    /// gives how many pieces were replaced.
    pub fn replace_all(&self, query: &desk_model::Query, with: &str) -> usize {
        self.leave_story(None);
        let before = self.selection();
        let stories: Vec<Story> = stories::story_pages(&self.state.borrow().layout)
            .into_iter()
            .map(|(story, _)| story)
            .collect();
        let mut count = 0;
        let result = self.state.borrow_mut().editor.edit("Replace All", |edit| {
            count = edit.replace_everywhere(query, with, &stories)?;
            let last = edit.document().body().len().saturating_sub(1);
            let (start, _) = before.ordered();
            let paragraph = start.paragraph.min(last);
            let length = edit.document().body().get(paragraph).map_or(0, |p| p.len());
            Ok(Some(Spot::new(paragraph, start.offset.min(length))))
        });
        if count > 0 {
            self.finish_edit(before, result);
        }
        count
    }
}

// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The marks of the spelling checker, and the corrections it offers (TXT-07,
//! TXT-10).

use desk_model::Story;

use crate::text_nav::{self, Selection, Spot};

use super::{TextEditor, stories};

impl TextEditor {
    /// Marks the misspelled words and the mistakes of the proofreader,
    /// as the preferences ask (TXT-10, TXT-11).
    pub fn update_squiggles(&self) {
        let preferences = crate::preferences::get();
        let squiggles = {
            let mut state = self.state.borrow_mut();
            let cursor =
                (state.typing && state.selection.is_empty()).then_some(state.selection.focus);
            let mut skipped = None;
            let mut squiggles = Vec::new();
            let document = state.editor.document();
            for (index, paragraph) in document.body().iter().enumerate() {
                for mistake in crate::spelling::mistakes(
                    document.styles(),
                    paragraph,
                    preferences.check_spelling,
                    preferences.proofread,
                ) {
                    if let Some(cursor) = cursor
                        && cursor.paragraph == index
                        && mistake.range.end == cursor.offset
                        && matches!(mistake.kind, crate::spelling::MistakeKind::Spelling { .. })
                    {
                        skipped = Some(cursor);
                        continue;
                    }
                    let selection = Selection {
                        anchor: Spot::new(index, mistake.range.start),
                        focus: Spot::new(index, mistake.range.end),
                    };
                    let proofreading =
                        matches!(mistake.kind, crate::spelling::MistakeKind::Proofreading(_));
                    for span in text_nav::selection_rects(&state.layout, &selection) {
                        squiggles.push(crate::view::Squiggle { span, proofreading });
                    }
                }
            }
            state.squiggle_skip = skipped;
            // The headers, footers and notes not being edited too, and
            // the body while one of them is.
            let story = state.story.as_ref().map(|m| m.story);
            if let Some(mode) = &state.story {
                let main = mode.main.document();
                for (index, paragraph) in main.body().iter().enumerate() {
                    for mistake in crate::spelling::mistakes(
                        main.styles(),
                        paragraph,
                        preferences.check_spelling,
                        preferences.proofread,
                    ) {
                        let selection = Selection {
                            anchor: Spot::new(index, mistake.range.start),
                            focus: Spot::new(index, mistake.range.end),
                        };
                        let proofreading =
                            matches!(mistake.kind, crate::spelling::MistakeKind::Proofreading(_));
                        for span in text_nav::selection_rects(&mode.main_layout, &selection) {
                            squiggles.push(crate::view::Squiggle { span, proofreading });
                        }
                    }
                }
            }
            squiggles.extend(stories::story_squiggles(
                Self::main_document(&state),
                Self::main_layout(&state),
                story,
                preferences.check_spelling,
                preferences.proofread,
            ));
            squiggles
        };
        self.view.set_squiggles(squiggles);
    }

    /// The mistakes of a paragraph, by its index, as the preferences ask.
    fn mistakes_of(
        &self,
        index: usize,
        spelling: bool,
        proofreading: bool,
    ) -> Vec<crate::spelling::Mistake> {
        let state = self.state.borrow();
        let document = state.editor.document();
        document
            .body()
            .get(index)
            .map(|p| crate::spelling::mistakes(document.styles(), p, spelling, proofreading))
            .unwrap_or_default()
    }

    /// The text of a paragraph, by its index.
    fn paragraph_text(&self, index: usize) -> String {
        let state = self.state.borrow();
        state
            .editor
            .document()
            .body()
            .get(index)
            .map(|p| p.text())
            .unwrap_or_default()
    }

    /// The mistake under a point of the document area, which it selects,
    /// with the text of its paragraph, for the context menu.
    pub fn mistake_at(&self, x: f64, y: f64) -> Option<(crate::spelling::Mistake, String)> {
        let preferences = crate::preferences::get();
        let spot = self.spot_at(x, y)?;
        let mistake = self
            .mistakes_of(
                spot.paragraph,
                preferences.check_spelling,
                preferences.proofread,
            )
            .into_iter()
            .find(|m| m.range.start <= spot.offset && spot.offset <= m.range.end)?;
        self.select_mistake(spot.paragraph, &mistake);
        Some((mistake, self.paragraph_text(spot.paragraph)))
    }

    fn select_mistake(&self, index: usize, mistake: &crate::spelling::Mistake) {
        self.state.borrow_mut().typing = false;
        self.select(Selection {
            anchor: Spot::new(index, mistake.range.start),
            focus: Spot::new(index, mistake.range.end),
        });
    }

    /// The foot of the cursor on the area, where the context menu that a
    /// key opens points, as GtkTextView puts it; None when the cursor is
    /// not drawn, as on a selected object.
    pub fn caret_on_area(&self) -> Option<(f64, f64)> {
        if self.has_selected_objects() {
            return None;
        }
        let caret = {
            let state = self.state.borrow();
            text_nav::caret(&state.layout, state.selection.focus)?
        };
        let (x, y, _, h) =
            self.view
                .to_area_rect(caret.page, (caret.x, caret.top), (caret.x, caret.bottom))?;
        Some((x, y + h))
    }

    /// The mistake that the selection is, if it is one.
    pub fn selected_mistake(
        &self,
        spelling: bool,
        proofreading: bool,
    ) -> Option<(crate::spelling::Mistake, String)> {
        let (start, end) = self.selection().ordered();
        if start.paragraph != end.paragraph {
            return None;
        }
        let mistake = self
            .mistakes_of(start.paragraph, spelling, proofreading)
            .into_iter()
            .find(|m| m.range == (start.offset..end.offset))?;
        Some((mistake, self.paragraph_text(start.paragraph)))
    }

    /// Selects the next mistake after the selection, going round the
    /// document (Check Spelling), and gives it with the text of its
    /// paragraph. With text selected that is not a mistake, it looks only
    /// in that text, from its start, and goes on through it each time it
    /// is asked again (TXT-10).
    pub fn next_mistake(
        &self,
        spelling: bool,
        proofreading: bool,
    ) -> Option<(crate::spelling::Mistake, String)> {
        let (start, end) = self.selection().ordered();
        let scope = if start != end && self.selected_mistake(spelling, proofreading).is_none() {
            Some((start, end, start))
        } else {
            let scope = self.state.borrow().spelling_scope;
            scope
                .filter(|&(from, to)| from <= start && end <= to)
                .map(|(from, to)| (from, to, end))
        };
        self.state.borrow_mut().spelling_scope = scope.map(|(from, to, _)| (from, to));
        if let Some((_, to, after)) = scope {
            for index in after.paragraph..=to.paragraph {
                let found = self
                    .mistakes_of(index, spelling, proofreading)
                    .into_iter()
                    .find(|m| {
                        (index > after.paragraph || m.range.start >= after.offset)
                            && (index < to.paragraph || m.range.end <= to.offset)
                    });
                if let Some(mistake) = found {
                    self.select_mistake(index, &mistake);
                    return Some((mistake, self.paragraph_text(index)));
                }
            }
            self.state.borrow_mut().spelling_scope = None;
            return None;
        }
        // From the selection to the end of its text, then through the
        // headers, footers and notes, and round to the selection.
        let contexts: Vec<Option<Story>> = std::iter::once(None)
            .chain(
                stories::story_pages(Self::main_layout(&self.state.borrow()))
                    .into_iter()
                    .map(|(story, _)| Some(story)),
            )
            .collect();
        let here = self.story();
        let rank = contexts.iter().position(|c| *c == here).unwrap_or(0);
        let count = contexts.len();
        for step in 0..=count {
            let context = contexts[(rank + step) % count];
            let (styles, paragraphs) = {
                let state = self.state.borrow();
                let document = Self::main_document(&state);
                let paragraphs = match context {
                    None => document.body().iter().cloned().collect(),
                    Some(story) => document.story_paragraphs(story),
                };
                (document.styles().clone(), paragraphs)
            };
            for (index, paragraph) in paragraphs.iter().enumerate() {
                let found = crate::spelling::mistakes(&styles, paragraph, spelling, proofreading)
                    .into_iter()
                    .find(|m| {
                        let at = (index, m.range.start);
                        if step == 0 {
                            at >= (end.paragraph, end.offset)
                        } else if step == count {
                            at < (end.paragraph, end.offset)
                        } else {
                            true
                        }
                    });
                if let Some(mistake) = found {
                    self.go_to_story(context);
                    self.select_mistake(index, &mistake);
                    return Some((mistake, paragraph.text()));
                }
            }
        }
        None
    }

    /// Replaces the selection with a correction, which takes the
    /// formatting of the text it replaces.
    pub fn correct(&self, with: &str) {
        let (start, end) = self.selection().ordered();
        if start.paragraph != end.paragraph {
            return;
        }
        let paragraph = {
            let state = self.state.borrow();
            state
                .editor
                .document()
                .body()
                .get(start.paragraph)
                .map(|p| p.id())
        };
        if let Some(paragraph) = paragraph {
            self.replace_text(
                &desk_model::Found {
                    paragraph,
                    index: start.paragraph,
                    range: start.offset..end.offset,
                    story: self.story(),
                },
                with,
            );
        }
    }
}

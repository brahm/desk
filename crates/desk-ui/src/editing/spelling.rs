// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The marks of the spelling checker, and the corrections it offers (TXT-07,
//! TXT-10).

use desk_model::Story;

use crate::text_nav::{self, Selection, Spot};

use super::{State, TextEditor, stories};

/// A word that typing corrected (PS-1066).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Corrected {
    /// Its paragraph.
    paragraph: desk_model::NodeId,
    /// Its cell: the paragraphs of a cell are others each time that it is
    /// edited.
    cell: Option<Story>,
    /// What was typed.
    typed: String,
    /// What took its place.
    now: String,
}

/// The corrections kept at most, the last ones.
const KEPT_CORRECTIONS: usize = 200;

/// Whether the word that ends a text is one that Learn Spelling or Never
/// Correct taught Desk, which typing leaves as it is.
pub(super) fn never_corrected(text: &str) -> bool {
    let start = text.rfind(char::is_whitespace);
    let word = text[start.unwrap_or(0)..].trim_start();
    let bare = word.trim_start_matches(|c: char| !c.is_alphanumeric());
    crate::spelling::is_learned(word) || crate::spelling::is_learned(bare)
}

impl State {
    /// Keeps what typing changed in the word that ends at a position, from
    /// the text of the paragraph before the correction and after it.
    pub(super) fn keep_correction(&mut self, at: desk_model::Position, typed: &str, now: &str) {
        // Only the look of the text changed, as in the th of 4th.
        if typed == now {
            return;
        }
        let end = now.len() + at.offset - typed.len();
        let same = typed.char_indices().zip(now.chars());
        let same = same.take_while(|((_, a), b)| a == b).last();
        let same = same.map_or(0, |((i, c), _)| i + c.len_utf8());
        // From the start of its word, after the marks that stay before it.
        let kept = &typed[..same.min(at.offset)];
        let word = &kept[kept.rfind(char::is_whitespace).unwrap_or(0)..];
        let word = word.trim_start_matches(|c: char| !c.is_alphanumeric());
        let start = kept.len() - word.len();
        if self.corrected.len() == KEPT_CORRECTIONS {
            self.corrected.remove(0);
        }
        self.corrected.push(Corrected {
            paragraph: at.paragraph,
            cell: self.edited_cell(),
            typed: typed[start..at.offset].to_owned(),
            now: now[start..end].to_owned(),
        });
    }

    /// The cell being edited.
    fn edited_cell(&self) -> Option<Story> {
        let story = self.story.as_ref()?.story;
        matches!(story, Story::Cell { .. }).then_some(story)
    }

    /// The last correction whose text is around a spot, with where it is.
    // shortcut: by the text of the word, so that the same word typed right
    // in that paragraph is offered too, until a run keeps what was typed
    fn correction(&self, spot: Spot) -> Option<(Corrected, Selection)> {
        let paragraph = self.editor.document().body().get(spot.paragraph)?;
        let text = paragraph.text();
        let cell = self.edited_cell();
        let mut kept = self.corrected.iter().rev();
        kept.find_map(|corrected| {
            let same = cell.is_some() || corrected.paragraph == paragraph.id();
            if corrected.cell != cell || !same {
                return None;
            }
            let places = text.match_indices(&corrected.now);
            let letter = |c: Option<char>| c.is_some_and(char::is_alphanumeric);
            let (start, end) =
                places
                    .map(|(start, now)| (start, start + now.len()))
                    .find(|&(start, end)| {
                        (start..=end).contains(&spot.offset)
                            && !letter(text[..start].chars().next_back())
                            && !letter(text[end..].chars().next())
                    })?;
            let range = Selection {
                anchor: Spot::new(spot.paragraph, start),
                focus: Spot::new(spot.paragraph, end),
            };
            Some((corrected.clone(), range))
        })
    }
}

impl TextEditor {
    /// What was typed where Desk corrected the word under a point of the
    /// document area, which it selects, for the context menu.
    pub fn correction_at(&self, x: f64, y: f64) -> Option<String> {
        self.correction_around(self.spot_at(x, y)?)
    }

    /// The same, for the word at the cursor.
    pub fn correction_here(&self) -> Option<String> {
        self.correction_around(self.selection().ordered().0)
    }

    fn correction_around(&self, spot: Spot) -> Option<String> {
        let (corrected, range) = self.state.borrow().correction(spot)?;
        // What the user selected around the word stays selected.
        let (start, end) = self.selection().ordered();
        let inside = start != end && start <= spot && spot <= end;
        if self.has_selected_objects() || (inside && (start, end) != range.ordered()) {
            return None;
        }
        self.state.borrow_mut().typing = false;
        self.select(range);
        Some(corrected.typed)
    }

    /// Puts back what was typed in place of the correction selected, and
    /// typing leaves that spelling as it is from now on. With `never`, Desk
    /// learns the word, which is no mistake any more.
    pub fn change_back(&self, typed: &str, never: bool) {
        if never {
            crate::spelling::learn(typed);
        }
        self.correct(typed);
        crate::spelling::leave_as_typed(typed, true);
        self.state
            .borrow_mut()
            .corrected
            .retain(|c| c.typed != typed);
    }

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
            let mut cells = std::mem::take(&mut state.cell_mistakes);
            squiggles.extend(cells.squiggles(
                Self::main_document(&state),
                Self::main_layout(&state),
                story,
                (preferences.check_spelling, preferences.proofread),
            ));
            state.cell_mistakes = cells;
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
        let (x, y, _, h) = self.view.to_area_rect(
            caret.page,
            (caret.x, caret.top),
            (caret.x + caret.width, caret.bottom),
        )?;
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
        // headers, footers, notes, boxes and cells, and round to the
        // selection.
        let cell = self.selected_cells().map(|cells| Story::Cell {
            table: cells.id,
            row: cells.focus.0,
            col: cells.focus.1,
        });
        let here = self.story().or(cell);
        // From the start of a cell that is selected and not edited.
        let from = if cell.is_some() {
            (0, 0)
        } else {
            (end.paragraph, end.offset)
        };
        let contexts: Vec<Option<Story>> = {
            let mut state = self.state.borrow_mut();
            let mut cells = std::mem::take(&mut state.cell_mistakes);
            let (document, layout) = (Self::main_document(&state), Self::main_layout(&state));
            let mut stories = stories::story_pages(layout);
            stories.extend(cells.cells(document, layout, here, (spelling, proofreading)));
            stories.sort_by_key(|&(_, page)| page);
            state.cell_mistakes = cells;
            let stories = stories.into_iter().map(|(story, _)| Some(story));
            std::iter::once(None).chain(stories).collect()
        };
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
                            at >= from
                        } else if step == count {
                            at < from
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
    /// formatting of the text it replaces. Typing corrects a word left as
    /// it was typed again, once it is corrected here.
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
                .and_then(|p| Some((p.id(), p.text().get(start.offset..end.offset)?.to_owned())))
        };
        if let Some((paragraph, word)) = paragraph {
            crate::spelling::leave_as_typed(&word, false);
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

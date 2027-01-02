// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The fields, the notes, and the text of the headers and footers (EST-12,
//! EST-13, EST-27).

use std::sync::Arc;

use desk_model::{
    CharAttrs, Document, FIELD_CHARACTER, Field, MarginPlace, ParaAttrs, Story, StyleFamily,
};

use crate::fields::today;
use crate::text_nav::{Selection, Spot};

use super::stories::story_pages;
use super::{TextEditor, at_spot};

/// A field that Insert puts at the cursor (EST-27).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FieldKind {
    /// The number of the page.
    PageNumber,
    /// The number of pages.
    PageCount,
    /// Today's date.
    Date,
    /// The name of the file.
    FileName,
}

/// The marks of the notes in the body, by paragraph and offset, in order.
fn note_marks(document: &Document) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    for (index, paragraph) in document.body().iter().enumerate() {
        let mut offset = 0;
        for run in paragraph.runs() {
            if let Some(Some(Field::NoteMark { note })) = &run.attrs.field
                && document.notes().get(*note).is_some()
            {
                out.push((index, offset));
            }
            offset += run.len();
        }
    }
    out
}

/// The note whose mark is just before a spot in its paragraph, or else
/// the nearest one in the paragraph.
pub(super) fn note_at(document: &Document, spot: Spot) -> Option<desk_model::Note> {
    let paragraph = document.body().get(spot.paragraph)?;
    let mut offset = 0;
    let mut best: Option<(usize, desk_model::NodeId)> = None;
    for run in paragraph.runs() {
        if let Some(Some(Field::NoteMark { note })) = &run.attrs.field
            && document.notes().get(*note).is_some()
        {
            let end = offset + run.len();
            let distance = if end <= spot.offset {
                spot.offset - end
            } else {
                offset.abs_diff(spot.offset) + 1
            };
            if best.is_none_or(|(d, _)| distance < d) {
                best = Some((distance, *note));
            }
        }
        offset += run.len();
    }
    best.and_then(|(_, note)| document.notes().get(note).cloned())
}

impl TextEditor {
    /// A field of the file name, or of today's date, as Insert makes them.
    pub fn new_field(&self, kind: FieldKind) -> Field {
        match kind {
            FieldKind::PageNumber => Field::PAGE_NUMBER,
            FieldKind::PageCount => Field::PAGE_COUNT,
            FieldKind::Date => today(&self.locale()),
            FieldKind::FileName => Field::FileName {
                shown: desk_model::file_shown(&self.file_name(), false, true).into(),
                path: false,
                extension: true,
            },
        }
    }

    /// The field at the cursor that has a format (EST-27): the one
    /// selected, or just after or before the cursor. With the spot where
    /// it starts.
    pub fn field_at_cursor(&self) -> Option<(Spot, Field)> {
        let state = self.state.borrow();
        let (start, _) = state.selection.ordered();
        let paragraph = state.editor.document().body().get(start.paragraph)?;
        let mut offset = 0;
        let mut before = None;
        for run in paragraph.runs() {
            let end = offset + run.len();
            if let Some(Some(field)) = &run.attrs.field
                && !matches!(
                    field,
                    Field::NoteMark { .. } | Field::PageOf { .. } | Field::ObjectMark { .. }
                )
            {
                let found = (Spot::new(start.paragraph, offset), field.clone());
                if offset <= start.offset && start.offset < end {
                    return Some(found);
                }
                if end == start.offset {
                    before = Some(found);
                }
            }
            offset = end;
        }
        before
    }

    /// Selects the field under a point of the view, as a secondary click
    /// on it does before its menu opens. Whether there was one.
    pub fn select_field_at(&self, x: f64, y: f64) -> bool {
        let Some(spot) = self.spot_at(x, y) else {
            return false;
        };
        let (start, end) = self.selection().ordered();
        // A click inside the selection keeps it.
        if start != end && start <= spot && spot <= end {
            return false;
        }
        self.select(Selection::cursor(spot));
        match self.field_at_cursor() {
            Some((at, _)) => {
                self.select(Selection {
                    anchor: at,
                    focus: Spot::new(at.paragraph, at.offset + FIELD_CHARACTER.len_utf8()),
                });
                true
            }
            None => false,
        }
    }

    /// Changes the field at the cursor, as the menu of a field does.
    pub fn set_field_at_cursor(&self, field: Field) {
        let Some((spot, old)) = self.field_at_cursor() else {
            return;
        };
        if old == field {
            return;
        }
        let file = self.file_name();
        // A new format of a file name or date shows at once.
        let locale = self.locale();
        let date = |pattern: &str| Some(crate::fields::format_date(pattern, &locale));
        let field = field.refreshed(&file, Some(&date)).unwrap_or(field);
        self.format_edit("Field Format", move |edit| {
            let at = at_spot(edit.document(), spot)?;
            let end =
                desk_model::Position::new(at.paragraph, at.offset + FIELD_CHARACTER.len_utf8());
            edit.set_character_attrs(
                at,
                end,
                &CharAttrs {
                    field: Some(Some(field)),
                    ..CharAttrs::default()
                },
            )
        });
    }

    /// Shows the file in the fields of the file name, as when the
    /// document is saved under another name (EST-27).
    pub fn refresh_fields(&self) {
        let file = self.file_name();
        // The fields of a locked document follow its file too: the lock
        // is against the edits of people (W027).
        self.unlocked_while(|| {
            self.format_edit("Update Fields", move |edit| {
                edit.refresh_fields(&file, None)
            });
        });
    }

    /// Runs `f` with the document unlocked, if it is locked, and locks it
    /// again after, for what Desk changes by itself (W027).
    fn unlocked_while(&self, f: impl FnOnce()) {
        let locked = self.is_locked();
        let set = |locked: bool| {
            let mut guard = self.state.borrow_mut();
            let state = &mut *guard;
            state.editor.set_locked(locked);
            if let Some(mode) = state.story.as_mut() {
                mode.main.set_locked(locked);
            }
        };
        if locked {
            set(false);
        }
        f();
        if locked {
            set(true);
        }
    }

    /// Puts a field at the cursor, or in place of the selection (EST-27).
    pub fn insert_field(&self, field: Field) {
        // The text of a cell has no fields: the date or the name of the
        // file is typed in it, and the others have no place there.
        if self.selected_cells().is_some() {
            if let Field::DateTime { shown, .. } | Field::FileName { shown, .. } = &field {
                self.type_in_cell(shown);
            }
            return;
        }
        let before = self.selection();
        let (start, end) = before.ordered();
        if self.toc_refuses(start, end) {
            return;
        }
        let pending = self.state.borrow_mut().pending.take();
        let result = {
            let mut state = self.state.borrow_mut();
            state.editor.edit("Insert Field", |edit| {
                let document = edit.document();
                let from = at_spot(document, start)?;
                let to = at_spot(document, end)?;
                let at = edit.delete(from, to)?;
                let after = edit.insert_text(at, &FIELD_CHARACTER.to_string())?;
                let mut attrs = pending.unwrap_or_default();
                attrs.field = Some(Some(field));
                edit.set_character_attrs(at, after, &attrs)?;
                Ok(Spot::of(edit.document(), after))
            })
        };
        self.finish_edit(before, result);
    }

    /// Puts the mark of a new note at the cursor, or in place of the
    /// selection, with an empty note (EST-13). The note takes the Footnote
    /// Text style when the document has one. The cursor goes to the note,
    /// where a page shows it (PS-2083).
    pub fn insert_note(&self) {
        if self.story().is_some() {
            // Not in headers, footers and notes, as in Pages.
            return;
        }
        let before = self.selection();
        let (start, end) = before.ordered();
        if self.toc_refuses(start, end) {
            return;
        }
        let pending = self.state.borrow_mut().pending.take();
        let mut made = None;
        let result = {
            let mut state = self.state.borrow_mut();
            state.editor.edit("Insert Note", |edit| {
                let document = edit.document();
                let styles = document.styles();
                let style = ["Footnote Text", "Footnote"]
                    .iter()
                    .find_map(|name| styles.by_name(StyleFamily::Paragraph, name))
                    .map_or(styles.default_paragraph(), |s| s.id());
                let from = at_spot(document, start)?;
                let to = at_spot(document, end)?;
                let at = edit.delete(from, to)?;
                let note = edit.new_id();
                let after = edit.insert_text(at, &FIELD_CHARACTER.to_string())?;
                let mark = CharAttrs {
                    field: Some(Some(Field::NoteMark { note })),
                    baseline: Some(desk_model::Baseline::Superscript),
                    ..pending.unwrap_or_default().without_field()
                };
                edit.set_character_attrs(at, after, &mark)?;
                let id = edit.new_id();
                let paragraph = desk_model::Paragraph::from_runs(
                    id,
                    style,
                    ParaAttrs::default(),
                    [
                        desk_model::Run::with_attrs(&FIELD_CHARACTER.to_string(), None, mark),
                        desk_model::Run::new(" "),
                    ],
                )?;
                edit.set_note(
                    note,
                    Some(desk_model::Note {
                        id: note,
                        mark: None,
                        paragraphs: vec![paragraph].into(),
                    }),
                )?;
                made = Some(Story::Note(note));
                Ok(Spot::of(edit.document(), after))
            })
        };
        self.finish_edit(before, result);
        let shown = made.filter(|&story| {
            let state = self.state.borrow();
            story_pages(&state.layout).iter().any(|(s, _)| *s == story)
        });
        if shown.is_some() {
            self.go_to_story(shown);
        }
    }

    /// Sets the text of a note from the text of its row in the Inspector,
    /// after its mark, keeping the formatting of its first paragraph.
    pub fn set_note_text(&self, note: desk_model::NodeId, text: &str) {
        let text = text.to_owned();
        let file_name = self.file_name();
        self.format_edit("Note Text", move |edit| {
            let Some(old) = edit.document().notes().get(note).cloned() else {
                return Ok(());
            };
            let paragraphs = crate::notes_pane::paragraphs(edit, &old, &text, &file_name)?;
            edit.set_note(
                note,
                Some(desk_model::Note {
                    paragraphs: paragraphs.into(),
                    ..old
                }),
            )
        });
    }

    /// Gives a note a mark of its own, or a number again when the mark is
    /// empty (EST-14).
    pub fn set_note_mark(&self, note: desk_model::NodeId, mark: &str) {
        let mark = mark.trim();
        let mark = (!mark.is_empty()).then(|| Arc::<str>::from(mark));
        self.format_edit("Note Mark", move |edit| {
            let Some(old) = edit.document().notes().get(note).cloned() else {
                return Ok(());
            };
            edit.set_note(note, Some(desk_model::Note { mark, ..old }))
        });
    }

    /// Moves the cursor after the mark of the next note in the body, or of
    /// the one before (EST-15). The Inspector then shows that note.
    pub fn go_to_note(&self, forward: bool) -> bool {
        let (start, end) = self.selection().ordered();
        let marks = {
            let state = self.state.borrow();
            note_marks(state.editor.document())
        };
        let mark = FIELD_CHARACTER.len_utf8();
        let spot = if forward {
            marks
                .into_iter()
                .find(|&(p, o)| (p, o) >= (end.paragraph, end.offset))
        } else {
            marks
                .into_iter()
                .rev()
                .find(|&(p, o)| (p, o + mark) < (start.paragraph, start.offset))
        };
        match spot {
            Some((paragraph, offset)) => {
                self.move_to(Spot::new(paragraph, offset + mark), false, false);
                true
            }
            None => false,
        }
    }

    /// Sets the text of a header or a footer from the text of its row in
    /// the Inspector, as `crate::headers_pane` writes it.
    pub fn set_header_footer_text(&self, place: MarginPlace, text: &str) {
        let file_name = self.file_name();
        let text = text.to_owned();
        let (start, _) = self.selection().ordered();
        self.format_edit("Header and Footer", move |edit| {
            // Those of the section at the cursor (EST-16).
            let section = edit.document().headers_section(start.paragraph);
            let old = edit
                .document()
                .section_headers_footers(section)
                .get(place)
                .to_vec();
            let paragraphs = crate::headers_pane::paragraphs(edit, &text, &old, &file_name)?;
            edit.set_section_header_footer(section, place, paragraphs)
        });
    }

    /// Puts the numbers of pages in the headers or footers, as Insert >
    /// Auto Page Numbers (EST-27). `text` is the line, where `{page}` and
    /// `{pages}` are the number of the page and of pages.
    pub fn set_auto_page_numbers(&self, numbers: desk_model::AutoPageNumbers, text: &str) {
        let file_name = self.file_name();
        let text = text.to_owned();
        let (start, _) = self.selection().ordered();
        self.format_edit("Auto Page Numbers", move |edit| {
            let at = start.paragraph;
            let section = edit.document().headers_section(at);
            let place = MarginPlace::new(numbers.kind, desk_model::MarginPages::Default);
            let old = edit
                .document()
                .section_headers_footers(section)
                .get(place)
                .to_vec();
            let mut line = crate::headers_pane::paragraphs(edit, &text, &old, &file_name)?;
            let Some(line) = line.pop() else {
                return Ok(());
            };
            edit.set_auto_page_numbers(at, numbers, &line)
        });
    }
}

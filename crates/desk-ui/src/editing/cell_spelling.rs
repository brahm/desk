// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The mistakes in the text of the cells of tables, with the marks under
//! them (B-325, B-317-text-of-cells AC-18).

use std::collections::HashMap;
use std::sync::Arc;

use desk_layout::{DocumentLayout, PlacedObject};
use desk_model::table::Content;
use desk_model::{CharAttrs, Document, NodeId, ObjectKind, ParaAttrs, Story, Styles, Table};

use crate::spelling::{Mistake, MistakeKind};
use crate::text_nav::{self, Selection, Spot};
use crate::view::Squiggle;

/// A mistake in a cell of a row.
#[derive(Debug)]
struct Marked {
    col: u32,
    /// The paragraph of the text of the cell, by its index.
    paragraph: usize,
    mistake: Mistake,
}

/// The mistakes of each row of a table.
type Rows = Vec<Arc<[Marked]>>;

/// What the mistakes depend on besides the text.
#[derive(PartialEq)]
struct Rules {
    styles: Styles,
    spelling: bool,
    proofreading: bool,
    words: (u64, Option<String>),
}

/// The mistakes in the tables of a document. A change of a table reads only
/// the rows that it changed, as each letter typed in a cell asks for them all.
#[derive(Default)]
pub(super) struct CellMistakes {
    rules: Option<Rules>,
    tables: HashMap<NodeId, (Arc<Table>, Rows)>,
}

impl CellMistakes {
    /// Reads the tables that the pages show.
    fn read(
        &mut self,
        document: &Document,
        layout: &DocumentLayout,
        (spelling, proofreading): (bool, bool),
    ) {
        let tables = shown_tables(layout);
        if tables.is_empty() || (!spelling && !proofreading) {
            *self = Self::default();
            return;
        }
        let none = (ParaAttrs::default(), CharAttrs::default());
        let rules = Rules {
            styles: document.styles().with_cell_look(none.0, none.1),
            spelling,
            proofreading,
            words: crate::spelling::words_now(),
        };
        let mut before = std::mem::take(&mut self.tables);
        if self.rules.as_ref() != Some(&rules) {
            before.clear();
        }
        for (_, placed) in tables {
            let id = placed.object.id;
            let Some(ObjectKind::Table(table)) = document.objects().get(id).map(|o| &o.kind) else {
                continue;
            };
            let old = before.remove(&id);
            let kept = |row: u32| {
                let (was, rows) = old.as_ref()?;
                let same = table.same_row(was, row);
                rows.get(row as usize).filter(|_| same).cloned()
            };
            let rows = (0..table.rows())
                .map(|row| kept(row).unwrap_or_else(|| read_row(table, row, &rules)));
            let rows = rows.collect();
            self.tables.insert(id, (table.clone(), rows));
        }
        self.rules = Some(rules);
    }

    /// The marks under the mistakes of the cells, but those of the cell being
    /// edited.
    pub(super) fn squiggles(
        &mut self,
        document: &Document,
        layout: &DocumentLayout,
        editing: Option<Story>,
        checks: (bool, bool),
    ) -> Vec<Squiggle> {
        self.read(document, layout, checks);
        let mut out = Vec::new();
        for (page, placed) in shown_tables(layout) {
            let table = placed.object.id;
            let Some((laid, (_, rows))) = placed.table.as_ref().zip(self.tables.get(&table)) else {
                continue;
            };
            if rows.iter().all(|row| row.is_empty()) {
                continue;
            }
            for cell in &laid.cells {
                let (row, col) = (cell.row, cell.col);
                let marked = in_cell(rows, row, col);
                if marked.is_empty() || editing == Some(Story::Cell { table, row, col }) {
                    continue;
                }
                let lines = cell.lines_from(placed.x, placed.y);
                let right = f64::from(placed.x + cell.rect.0 + cell.rect.2);
                let bottom = f64::from(placed.y + cell.rect.1 + cell.rect.3);
                for marked in marked {
                    let range = &marked.mistake.range;
                    let selection = Selection {
                        anchor: Spot::new(marked.paragraph, range.start),
                        focus: Spot::new(marked.paragraph, range.end),
                    };
                    let proofreading = matches!(marked.mistake.kind, MistakeKind::Proofreading(_));
                    for mut span in text_nav::rects_on(page, &lines, &selection) {
                        // The text that the cell cuts does not show.
                        if cell.overflow {
                            if span.x0 >= right || span.y1 > bottom {
                                continue;
                            }
                            span.x1 = span.x1.min(right);
                        }
                        out.push(Squiggle { span, proofreading });
                    }
                }
            }
        }
        out
    }

    /// The cells with a mistake, and the cell `here`, each with its page, in
    /// the order of the pages.
    pub(super) fn cells(
        &mut self,
        document: &Document,
        layout: &DocumentLayout,
        here: Option<Story>,
        checks: (bool, bool),
    ) -> Vec<(Story, usize)> {
        self.read(document, layout, checks);
        let mut out = Vec::new();
        for (page, placed) in shown_tables(layout) {
            let table = placed.object.id;
            let Some((laid, (_, rows))) = placed.table.as_ref().zip(self.tables.get(&table)) else {
                continue;
            };
            for cell in &laid.cells {
                let (row, col) = (cell.row, cell.col);
                let story = Story::Cell { table, row, col };
                if here == Some(story) || !in_cell(rows, row, col).is_empty() {
                    out.push((story, page));
                }
            }
        }
        out
    }
}

/// The mistakes in the text of a row; numbers, dates and formulas have none.
fn read_row(table: &Table, row: u32, rules: &Rules) -> Arc<[Marked]> {
    let mut out = Vec::new();
    for col in 0..table.cols() {
        let Some(Content::Text(text)) = table.get(row, col).map(|cell| &cell.content) else {
            continue;
        };
        for (paragraph, text) in text.paragraphs().iter().enumerate() {
            let (spelling, proofreading) = (rules.spelling, rules.proofreading);
            let found = crate::spelling::mistakes(&rules.styles, text, spelling, proofreading);
            out.extend(found.into_iter().map(|mistake| Marked {
                col,
                paragraph,
                mistake,
            }));
        }
    }
    out.into()
}

/// The mistakes of a cell, which are together in those of its row.
fn in_cell(rows: &Rows, row: u32, col: u32) -> &[Marked] {
    let row = rows.get(row as usize).map_or(&[][..], |row| row);
    let start = row.partition_point(|marked| marked.col < col);
    let end = row.partition_point(|marked| marked.col <= col);
    row.get(start..end).unwrap_or_default()
}

/// The tables of the pages, in groups too, each with its page: none of a
/// master, nor one that is turned, whose lines are not where its text shows.
fn shown_tables(layout: &DocumentLayout) -> Vec<(usize, &PlacedObject)> {
    fn add<'a>(page: usize, placed: &'a PlacedObject, out: &mut Vec<(usize, &'a PlacedObject)>) {
        if placed.object.rotation != 0 {
            return;
        }
        if placed.table.is_some() {
            out.push((page, placed));
        }
        for child in &placed.children {
            add(page, child, out);
        }
    }
    let mut out = Vec::new();
    for (index, page) in layout.pages.iter().enumerate() {
        for placed in page.objects.iter().filter(|o| !o.object.anchor.is_master()) {
            add(index, placed, &mut out);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use desk_model::table::CellText;
    use gtk::gdk;

    use super::super::cell_typing::tests::{CONTROL, NONE, cell, press, with_table, write};
    use super::*;
    use crate::TextEditor;
    use crate::preferences::{Preferences, with_changed};

    fn english(preferences: &mut Preferences) {
        preferences.check_spelling = true;
        preferences.proofread = false;
        preferences.accept_single_suggestion = false;
        preferences.spelling_language = Some("en-US".into());
    }

    fn fill(editor: &TextEditor, id: NodeId, at: (u32, u32), text: &str) {
        editor.select_cell(id, at);
        editor.edit_cell(Some(text));
        press(editor, gdk::Key::Return, CONTROL);
    }

    /// The page and the box of each mark under the text of the cells.
    fn marks(editor: &TextEditor) -> Vec<(f64, f64, f64, f64)> {
        let mut state = editor.state.borrow_mut();
        let mut cells = std::mem::take(&mut state.cell_mistakes);
        let story = state.story.as_ref().map(|mode| mode.story);
        let (document, layout) = (
            TextEditor::main_document(&state),
            TextEditor::main_layout(&state),
        );
        let marks = cells.squiggles(document, layout, story, (true, false));
        state.cell_mistakes = cells;
        let spans = marks.iter().map(|mark| mark.span);
        spans.map(|s| (s.x0, s.y0, s.x1, s.y1)).collect()
    }

    /// B-325, B-317 (AC-18), T177: the marks are under the words of the cells,
    /// and Check Document Now goes through them.
    #[test]
    fn b325_t177_the_spelling_looks_at_the_text_of_cells() {
        if desk_lang::speller("en-US").is_none() {
            return;
        }
        with_table(|editor, id| {
            with_changed(english, || {
                fill(editor, id, (1, 1), "We acheive");
                fill(editor, id, (2, 1), "12");
                fill(editor, id, (3, 2), "To recieve it");
                let both = marks(editor);
                assert_eq!(both.len(), 2);
                assert!(both[0].1 < both[1].1 && both[0].0 < both[1].0);
                // A cell whose text the table cuts shows no mark past its edge.
                let text = "acheive ".repeat(30);
                fill(editor, id, (2, 2), &text);
                editor.change_table("Wrap", |table, _| {
                    table.cell_mut(2, 2).style.wrap = false;
                });
                let edge = {
                    let state = editor.state.borrow();
                    let (_, placed) = super::super::objects::find(&state.layout, id).unwrap();
                    let laid = placed.table.as_ref().unwrap();
                    let cell = laid.cells.iter().find(|c| (c.row, c.col) == (2, 2));
                    let cell = cell.unwrap();
                    let cut = cell.overflow;
                    cut.then_some(f64::from(placed.x + cell.rect.0 + cell.rect.2))
                };
                if let Some(edge) = edge {
                    assert!(marks(editor).iter().all(|mark| mark.2 <= edge + 0.01));
                }
                fill(editor, id, (2, 2), "Right");
                assert_eq!(marks(editor), both);

                // The cell being edited has its own marks.
                editor.select_cell(id, (1, 1));
                editor.edit_cell(None);
                assert_eq!(marks(editor), both[1..]);
                // A press of the other button on it offers the guesses.
                let (x0, y0, x1, y1) = both[0];
                let area = editor.view.to_area_rect(0, (x0, y0), (x1, y1)).unwrap();
                let (x, y) = (area.0 + area.2 / 2.0, area.1 + area.3 / 2.0);
                let (mistake, text) = editor.mistake_at(x, y).unwrap();
                assert_eq!(&text[mistake.range], "acheive");
                press(editor, gdk::Key::Escape, NONE);

                // From the cell selected, and round to it.
                editor.select_cell(id, (2, 2));
                let next = || {
                    let (mistake, text) = editor.next_mistake(true, false)?;
                    Some((editor.story(), text[mistake.range].to_owned()))
                };
                let at = |row, col| {
                    Some(Story::Cell {
                        table: id,
                        row,
                        col,
                    })
                };
                assert_eq!(next(), Some((at(3, 2), "recieve".into())));
                editor.correct("receive");
                assert_eq!(next(), Some((at(1, 1), "acheive".into())));
                editor.correct("achieve");
                assert_eq!(next(), None);
                editor.leave_story(None);
                let text = |row, col| match cell(editor, id, row, col).content {
                    Content::Text(text) => text.plain(),
                    other => panic!("{other:?}"),
                };
                assert_eq!(text(3, 2), "To receive it");
                assert_eq!(text(1, 1), "We achieve");
                assert_eq!(marks(editor), []);
                // The grammar, and the one guess that typing takes.
                fill(editor, id, (2, 3), "The the end");
                editor.select_cell(id, (1, 1));
                assert!(editor.next_mistake(false, true).is_some());
                assert_eq!(editor.story(), at(2, 3));
                editor.leave_story(None);
                editor.select_cell(id, (2, 3));
                with_changed(
                    |p| p.accept_single_suggestion = true,
                    || write(editor, "We acheive "),
                );
                assert_eq!(text(2, 3), "We achieve ");
            });
        });
    }

    /// B-325, S162: the correction of a word in a cell goes back to what was
    /// typed, also after the cursor left the cell, and only there.
    #[test]
    fn b325_s162_a_correction_in_a_cell_goes_back_to_what_was_typed() {
        with_table(|editor, id| {
            let replace = |p: &mut Preferences| p.autocorrect.replace = true;
            with_changed(replace, || {
                for at in [(1, 1), (2, 1)] {
                    editor.select_cell(id, at);
                    write(editor, "(c) one");
                    press(editor, gdk::Key::Return, CONTROL);
                }
            });
            assert_eq!(
                cell(editor, id, 1, 1).content,
                Content::Text("© one".into())
            );
            fill(editor, id, (3, 1), "© one");
            let offered = |at| {
                editor.select_cell(id, at);
                editor.edit_cell(None);
                press(editor, gdk::Key::Home, NONE);
                editor.correction_here()
            };
            assert_eq!(offered((3, 1)), None);
            assert_eq!(offered((1, 1)).as_deref(), Some("(c)"));
            editor.change_back("(c)", false);
            editor.leave_story(None);
            assert_eq!(
                cell(editor, id, 1, 1).content,
                Content::Text("(c) one".into())
            );
            crate::spelling::leave_as_typed("(c)", false);
        });
    }
}

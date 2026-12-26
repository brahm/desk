// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Text made a table and a table made text, as Convert Text to Table and
//! Convert Table to Text of Pages '09 make them (TAB-05, W129): a row for
//! each paragraph and a column for each tab.

use std::num::NonZeroU64;
use std::sync::Arc;

use desk_table::{Content, MAX_CELLS};

use crate::cell_text::{gather, sample_at, table_look};
use crate::{
    Anchor, CharAttrs, Document, Edit, Field, ModelError, NodeId, Object, ObjectKind, Paragraph,
    Position, RichText, Run, Table,
};

/// Text of the body as the cells of a table: the runs of each cell of each
/// row. [`Document::text_cells`] makes it.
#[derive(Clone, Debug)]
pub struct TextCells {
    rows: Vec<Vec<Vec<Run>>>,
    start: Position,
    end: Position,
}

impl TextCells {
    /// The most cells that text and tables turn into one another.
    pub const MOST: u64 = 1 << 20;

    /// How many rows and columns the table has.
    pub fn size(&self) -> (u32, u32) {
        let cols = self.rows.iter().map(Vec::len).max().unwrap_or(1);
        (self.rows.len() as u32, cols as u32)
    }
}

/// The object of a run that is the mark of one.
fn marked(run: &Run) -> Option<NodeId> {
    match run.attrs.field {
        Some(Some(Field::ObjectMark { object })) => Some(object),
        _ => None,
    }
}

impl Document {
    /// The whole paragraphs from a position to another as the cells of a
    /// table. None when they are more than a table holds, or have what no
    /// cell holds: the mark of a note, a table, a movie or a group.
    pub fn text_cells(&self, start: Position, end: Position) -> Option<TextCells> {
        let mut ids: Vec<NodeId> = (self.paragraph_ranges(start, end).ok()?.into_iter())
            .map(|(id, _)| id)
            .collect();
        // A selection to the start of a paragraph has nothing of it.
        if ids.len() > 1 && end.offset == 0 {
            ids.pop();
        }
        let mut rows = Vec::with_capacity(ids.len());
        for &id in &ids {
            let mut cells = vec![Vec::new()];
            for run in self.paragraph(id).ok()?.runs() {
                if self.is_deleted(run) {
                    continue;
                }
                let mut attrs = run.attrs.clone();
                (attrs.change, attrs.formatted, attrs.former) = (None, None, None);
                let holds = match attrs.field {
                    Some(Some(Field::NoteMark { .. })) => false,
                    Some(Some(Field::ObjectMark { object })) => matches!(
                        self.objects().get(object)?.kind,
                        ObjectKind::Image(_) | ObjectKind::Shape(_) | ObjectKind::Equation(_)
                    ),
                    _ => true,
                };
                if !holds {
                    return None;
                }
                for (i, piece) in run.text().split('\t').enumerate() {
                    if i > 0 {
                        cells.push(Vec::new());
                    }
                    if !piece.is_empty() {
                        let run = Run::with_attrs(piece, run.style, attrs.clone());
                        cells.last_mut()?.push(run);
                    }
                }
            }
            rows.push(cells);
        }
        let (first, last) = (*ids.first()?, *ids.last()?);
        let cells = TextCells {
            rows,
            start: Position::new(first, 0),
            end: Position::new(last, self.paragraph(last).ok()?.len()),
        };
        let (rows, cols) = cells.size();
        let fits =
            rows.max(cols) <= MAX_CELLS && u64::from(rows) * u64::from(cols) <= TextCells::MOST;
        fits.then_some(cells)
    }

    /// The cells of a table as paragraphs with a tab between the cells, in
    /// the style of `like`. What is set over the letters of the table stays,
    /// and the objects in the lines of a cell come after its text.
    fn table_paragraphs(&mut self, table: &Table, like: &Paragraph) -> Vec<Paragraph> {
        let locale = self.locale();
        let values = self.table_values(table, desk_table::now(), &locale);
        let mut lines = Vec::new();
        for row in 0..table.rows() {
            let mut runs = Vec::new();
            for col in 0..table.cols() {
                if col > 0 {
                    runs.push(Run::new("\t"));
                }
                let cell = table.cell(row, col);
                let mut letters = cell.style.text.letters().clone();
                if let Some(link) = cell.linked() {
                    letters.link = Some(Some(link.clone()));
                }
                let mut write = |text: &str, style, own: &CharAttrs| {
                    let mut attrs = letters.clone();
                    attrs.merge(own);
                    // Each Return and each tab would start another cell.
                    let text = text.replace(['\t', '\n', crate::LINE_BREAK], " ");
                    if !text.is_empty() {
                        runs.push(Run::with_attrs(&text, style, attrs));
                    }
                };
                if let Content::Text(text) = &cell.content {
                    for (i, paragraph) in text.paragraphs().iter().enumerate() {
                        if i > 0 {
                            write(" ", None, &CharAttrs::default());
                        }
                        for run in paragraph.runs() {
                            write(run.text(), run.style, &run.attrs);
                        }
                    }
                } else {
                    let shown = table.shown(&values, row, col, &locale).text;
                    write(&shown, None, &CharAttrs::default());
                }
                for id in cell.objects.iter() {
                    let attrs = CharAttrs {
                        field: Some(Some(Field::ObjectMark {
                            object: NodeId::from_nonzero(*id),
                        })),
                        ..CharAttrs::default()
                    };
                    runs.push(Run::with_attrs(
                        &crate::FIELD_CHARACTER.to_string(),
                        None,
                        attrs,
                    ));
                }
            }
            let (id, attrs) = (self.new_id(), like.attrs().without_structure());
            let line = Paragraph::from_runs(id, like.style(), attrs, runs);
            lines.push(line.unwrap_or_else(|_| Paragraph::new(id, like.style())));
        }
        lines
    }
}

impl Edit {
    /// Puts a table with some cells of text in the place of that text, in the
    /// line, and returns it. `object` is a table in the look and with the size
    /// of columns to take, as large as [`TextCells::size`], and its cells are
    /// empty. A text that reads as a number, a date or a formula makes its
    /// cell one, and the letters keep what is set over their paragraph.
    pub fn text_to_table(
        &mut self,
        cells: &TextCells,
        mut object: Object,
    ) -> Result<NodeId, ModelError> {
        let id = object.id;
        let ObjectKind::Table(table) = &mut object.kind else {
            return Err(ModelError::NotATable(id));
        };
        let table = Arc::make_mut(table);
        let locale = self.document().locale();
        let look = table_look(&table.style, table.options.right_to_left);
        let runs = cells.rows.iter().flatten().flatten();
        let marks: Vec<NodeId> = runs.filter_map(marked).collect();
        // A tracked deletion keeps the text with its objects: the cells have
        // copies.
        let own = marks
            .iter()
            .filter_map(|id| self.document().objects().get(*id));
        let mut given: Vec<Object> = own.cloned().collect();
        given.extend(self.document().objects_in_texts_of(&given));
        let copies = self.copy_marked_objects(&marks, &given)?;
        for (row, line) in (0u32..).zip(&cells.rows) {
            for (col, runs) in (0u32..).zip(line) {
                let (objects, letters): (Vec<&Run>, Vec<&Run>) =
                    runs.iter().partition(|run| marked(run).is_some());
                let plain: String = letters.iter().map(|run| run.text()).collect();
                let has_look = |run: &&Run| run.style.is_some() || !run.attrs.is_empty();
                if letters.iter().any(has_look) {
                    let sample = sample_at(table, row, col, self.document().styles());
                    let runs = letters.into_iter().cloned();
                    let id = self.new_id();
                    let text =
                        Paragraph::from_runs(id, sample.style(), sample.attrs().clone(), runs)?;
                    let text: RichText = gather(&sample, &[text], &look);
                    table.cell_mut(row, col).content = Content::Text(text);
                } else if !plain.is_empty() {
                    table.type_text(row, col, &plain, &locale);
                }
                let objects = objects.into_iter().filter_map(marked);
                let ids: Vec<NonZeroU64> = objects
                    .filter_map(|id| copies.get(&id))
                    .map(|id| id.nonzero())
                    .collect();
                if !ids.is_empty() {
                    table.cell_mut(row, col).objects = ids.into();
                }
            }
        }
        let at = self.delete(cells.start, cells.end)?;
        // The table is no item of the list that its text was.
        self.set_list_style(at, at, None)?;
        self.insert_object_in_text(at, object)?;
        Ok(id)
    }

    /// Puts the text of a table in its place: in the paragraphs of its own
    /// in the text that holds it, or after the paragraph it moves with, or
    /// else in a text box where the table is. Returns the text box, or the end
    /// of the text.
    pub fn table_to_text(&mut self, id: NodeId) -> Result<Result<Position, NodeId>, ModelError> {
        let object = self.document().objects().get(id).cloned();
        let object = object.ok_or(ModelError::UnknownObject(id))?;
        let ObjectKind::Table(table) = &object.kind else {
            return Err(ModelError::NotATable(id));
        };
        let mark = self.document().object_mark(id);
        let default = self.document().styles().default_paragraph();
        let like = match mark {
            Some(mark) => self.document().paragraph(mark.paragraph)?.clone(),
            None => Paragraph::new(id, default),
        };
        let mut copy = self.document().clone();
        let lines = copy.table_paragraphs(table, &like);
        self.follow_ids(&copy);
        let after = match (mark, object.anchor) {
            (Some(mark), _) => Some(mark),
            (None, Anchor::Paragraph(paragraph, _)) => {
                let end = self.document().paragraph(paragraph)?.len();
                Some(Position::new(paragraph, end))
            }
            _ => None,
        };
        let Some(mut at) = after else {
            let box_id = self.new_id();
            let kind = ObjectKind::TextBox(crate::TextBox::in_shape(lines.into()));
            let mut text = Object::new(box_id, kind, object.frame);
            (text.anchor, text.wrap) = (object.anchor, object.wrap);
            let mut given = self.document().objects_in_texts_of(&[object]);
            given.insert(0, text);
            let ids = self.add_copies(&given)?;
            self.delete_objects(&[id])?;
            return ids
                .first()
                .copied()
                .map(Err)
                .ok_or(ModelError::UnknownObject(id));
        };
        let whole = copy.with_body(lines);
        let body = whole.body();
        let (first, last) = (body.iter().next(), body.iter().last());
        let (Some(first), Some(last)) = (first, last) else {
            return Err(ModelError::InvalidText);
        };
        let end = Position::new(last.id(), last.len());
        let text = whole.copy_fragment(Position::new(first.id(), 0), end)?;
        self.delete_objects(&[id])?;
        // The lines are paragraphs of their own beside the text there.
        if at.offset > 0 {
            at = self.split_paragraph(at)?;
        }
        if mark.is_some() && !self.document().paragraph(at.paragraph)?.is_empty() {
            self.split_paragraph(at)?;
        }
        self.paste_fragment(at, &text).map(Ok)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Editor, FontWeight, Frame, Length, Pin, Shape};

    fn text(document: &Document) -> Vec<String> {
        document.body().iter().map(Paragraph::text).collect()
    }

    fn editor(lines: &str) -> Editor {
        let mut editor = Editor::new(Document::new_word_processing());
        let write = |edit: &mut Edit| {
            let mut at = Position::new(edit.document().body().iter().next().unwrap().id(), 0);
            for (i, line) in lines.split('\n').enumerate() {
                if i > 0 {
                    at = edit.split_paragraph(at)?;
                }
                at = edit.insert_text(at, line)?;
            }
            Ok(())
        };
        editor.edit("Typing", write).unwrap();
        editor
    }

    fn at(document: &Document, paragraph: usize, offset: usize) -> Position {
        Position::new(document.body().iter().nth(paragraph).unwrap().id(), offset)
    }

    /// Turns the text between two positions into a table.
    fn convert(editor: &mut Editor, from: (usize, usize), to: (usize, usize)) -> NodeId {
        let document = editor.document();
        let (from, to) = (at(document, from.0, from.1), at(document, to.0, to.1));
        let cells = document.text_cells(from, to).unwrap();
        let (rows, cols) = cells.size();
        let make = |edit: &mut Edit| {
            let kind = ObjectKind::Table(Arc::new(Table::new(rows, cols)));
            let object = Object::new(edit.new_id(), kind, Frame::default());
            edit.text_to_table(&cells, object)
        };
        editor.edit("Convert Text to Table", make).unwrap()
    }

    fn table(editor: &Editor, id: NodeId) -> Arc<Table> {
        match &editor.document().objects().get(id).unwrap().kind {
            ObjectKind::Table(table) => table.clone(),
            _ => panic!("no table"),
        }
    }

    fn back(editor: &mut Editor, id: NodeId) -> Result<Position, NodeId> {
        let undo = "Convert Table to Text";
        editor.edit(undo, |edit| edit.table_to_text(id)).unwrap()
    }

    /// W129 AC-1, W129 AC-2 and W129 AC-6: rows and columns of a text, and
    /// the text again.
    #[test]
    fn tab_05_w129_text_becomes_a_table_and_text_again() {
        let mut editor = editor("Before\nName\tPrice\nPear\t2.5\tnew\n\nAfter");
        let whole = editor.snapshot();
        // From inside a line to the start of the last.
        let id = convert(&mut editor, (1, 2), (4, 0));
        let made = table(&editor, id);
        assert_eq!((made.rows(), made.cols()), (3, 3));
        assert!(matches!(made.cell(1, 1).content, Content::Number(_)));
        let locale = editor.document().locale();
        let row = |row| {
            (0..3)
                .map(|col| made.source_text(row, col, &locale))
                .collect::<Vec<_>>()
        };
        assert_eq!(row(0), ["Name", "Price", ""]);
        assert_eq!(row(1), ["Pear", "2.5", "new"]);
        assert_eq!(row(2), ["", "", ""]);
        assert_eq!(text(editor.document()), ["Before", "\u{fffc}", "After"]);
        assert!(back(&mut editor, id).is_ok());
        assert!(editor.document().objects().is_empty());
        let lines = ["Before", "Name\tPrice\t", "Pear\t2.5\tnew", "\t\t", "After"];
        assert_eq!(text(editor.document()), lines);
        editor.undo().unwrap();
        editor.undo().unwrap();
        assert_eq!(text(editor.document()), text(&whole));
    }

    /// W129 AC-3 and W129 AC-7: the letters keep what is set over them, and a
    /// list ends.
    #[test]
    fn w129_letters_keep_their_look() {
        let mut editor = editor("one\tbold two");
        let bold = CharAttrs {
            weight: Some(FontWeight::BOLD),
            ..CharAttrs::default()
        };
        editor
            .edit("Bold", |edit| {
                let (start, end) = (at(edit.document(), 0, 4), at(edit.document(), 0, 8));
                edit.set_character_attrs(start, end, &bold)?;
                let list = edit.new_list_style("Items", start)?;
                edit.set_list_style(start, start, Some(list))
            })
            .unwrap();
        let id = convert(&mut editor, (0, 0), (0, 12));
        let made = table(&editor, id);
        assert!(matches!(&made.cell(0, 0).content, Content::Text(t) if t.is_plain()));
        let Content::Text(words) = &made.cell(0, 1).content else {
            panic!("no text");
        };
        let looks = |runs: Vec<&Run>| {
            let weight = |run: &&Run| (run.text().to_owned(), run.attrs.weight);
            runs.iter().map(weight).collect::<Vec<_>>()
        };
        let paragraphs = words.paragraphs();
        let expected = [("bold".into(), bold.weight), (" two".into(), None)];
        assert_eq!(looks(paragraphs[0].runs().collect()), expected);
        let line = editor.document().body().iter().next().unwrap();
        assert_eq!(line.attrs().list_style, None);
        // And in the text again, with the bold of a whole cell.
        editor
            .edit("Bold", |edit| {
                edit.change_cell(id, 0, 0, |cell| {
                    cell.style
                        .text
                        .change_letters(|letters| letters.merge(&bold));
                })
            })
            .unwrap();
        back(&mut editor, id).unwrap();
        let line = editor.document().body().iter().next().unwrap();
        let expected = [
            ("one".into(), bold.weight),
            ("\t".into(), None),
            ("bold".into(), bold.weight),
            (" two".into(), None),
        ];
        assert_eq!(looks(line.runs().collect()), expected);
    }

    fn square(edit: &mut Edit) -> Object {
        let kind = ObjectKind::Shape(Shape::Rectangle);
        Object::new(edit.new_id(), kind, Frame::default())
    }

    /// W129 AC-4 and W129 AC-5: a picture goes along both ways, and what no
    /// cell holds leaves the text as it is.
    #[test]
    fn w129_objects_go_along() {
        let mut editor = editor("a\tb");
        editor
            .edit("Insert", |edit| {
                let square = square(edit);
                let at = at(edit.document(), 0, 3);
                edit.insert_object_in_text(at, square)
            })
            .unwrap();
        let id = convert(&mut editor, (0, 0), (0, 1));
        assert_eq!(table(&editor, id).cell(0, 1).objects.len(), 1);
        assert_eq!(editor.document().objects().iter().count(), 2);
        back(&mut editor, id).unwrap();
        assert_eq!(text(editor.document()), ["a\tb\u{fffc}"]);
        let mark = editor.document().object_marks();
        assert_eq!(mark.len(), 1);
        assert_eq!(editor.document().objects().iter().count(), 1);
        // A table is in no cell.
        let id = convert(&mut editor, (0, 0), (0, 1));
        let document = editor.document();
        let line = (at(document, 0, 0), at(document, 0, 1));
        assert!(document.object_mark(id).is_some());
        assert!(document.text_cells(line.0, line.1).is_none());
    }

    /// W129 AC-8: with tracking on, the text converted is a deletion, and is
    /// not in the table converted again.
    #[test]
    fn w129_a_tracked_text_stays_to_be_reviewed() {
        let mut editor = editor("a\tb");
        editor
            .edit("Track", |edit| {
                let mut settings = edit.document().text_settings().clone();
                settings.tracking = crate::Tracking::On;
                edit.set_text_settings(settings)
            })
            .unwrap();
        editor.set_author("Ana");
        convert(&mut editor, (0, 0), (0, 3));
        let document = editor.document();
        let line = document.body().iter().next().unwrap();
        let gone = line.runs().filter(|run| document.is_deleted(run));
        assert_eq!(gone.map(Run::text).collect::<String>(), "a\tb");
        assert_eq!(document.objects().iter().count(), 1);
    }

    /// W129 AC-9: a table that moves with the text goes after its paragraph,
    /// and one that stays on the page becomes a text box there.
    #[test]
    fn w129_a_table_out_of_the_line() {
        let mut editor = editor("One\nTwo");
        let frame = Frame {
            width: Length::from_points(200),
            height: Length::from_points(80),
            ..Frame::default()
        };
        let put = |editor: &mut Editor, anchor: Anchor| {
            let make = |edit: &mut Edit| {
                let mut cells = Table::new(1, 2);
                cells.type_text(0, 0, "x", &edit.document().locale());
                cells.type_text(0, 1, "7", &edit.document().locale());
                let kind = ObjectKind::Table(Arc::new(cells));
                let mut object = Object::new(edit.new_id(), kind, frame);
                object.anchor = anchor;
                let id = object.id;
                edit.add_object(object).map(|()| id)
            };
            editor.edit("Insert Table", make).unwrap()
        };
        let first = at(editor.document(), 0, 0).paragraph;
        let id = put(&mut editor, Anchor::Paragraph(first, Pin::default()));
        assert!(back(&mut editor, id).is_ok());
        assert_eq!(text(editor.document()), ["One", "x\t7", "Two"]);
        let id = put(&mut editor, Anchor::Page(0));
        let Err(made) = back(&mut editor, id) else {
            panic!("in the text");
        };
        let object = editor.document().objects().get(made).unwrap();
        assert_eq!((object.frame, object.anchor), (frame, Anchor::Page(0)));
        assert_eq!(object.paragraphs().next().unwrap().text(), "x\t7");
        assert!(editor.document().objects().get(id).is_none());
    }
}

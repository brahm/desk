// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Cells copied from a table and pasted in another, or in another document
//! (T079).

use std::sync::Arc;

use desk_table::{Area, Axis, CopiedCells, Locale, Paste};

use crate::{Document, Edit, ModelError, NodeId, Object, ObjectKind, RichText, Table};

/// Cells copied, with what they need of their document.
#[derive(Clone, Debug)]
pub struct CellCopy {
    /// The cells.
    pub cells: CopiedCells<RichText>,
    /// The table they are from.
    pub from: NodeId,
    /// Whether they are pasted in the document of that table. In another one,
    /// its identifiers are of other tables and comments.
    pub here: bool,
    /// The document they are from, whose styles their text names and which
    /// has their comments.
    pub document: Document,
    /// The objects in the lines of the cells (W106).
    pub objects: Vec<Object>,
}

/// A table after a paste of cells.
#[derive(Clone, Debug)]
pub struct PastedCells {
    /// The table with the rows and columns that the cells need, and nothing
    /// pasted yet.
    pub grown: Table,
    /// The table with the cells.
    pub table: Table,
    /// Where the cells landed.
    pub landed: Vec<Area>,
}

impl Document {
    /// Copies the cells of some areas of a table, as they are and with what
    /// their formulas give.
    pub fn copy_cells(
        &self,
        id: NodeId,
        areas: &[Area],
        now: f64,
        locale: &Locale,
    ) -> Option<CellCopy> {
        let object = self.objects().get(id)?;
        let ObjectKind::Table(table) = &object.kind else {
            return None;
        };
        let cells = table.copy_cells(areas, &self.table_values(table, now, locale))?;
        let mut holder = object.clone();
        holder.kind = ObjectKind::Table(Arc::new(cells.cells.clone()));
        Some(CellCopy {
            objects: self.objects_in_texts_of(&[holder]),
            cells,
            from: id,
            here: true,
            document: self.clone(),
        })
    }
}

impl Edit {
    /// Pastes copied cells in a table, from the first of some areas or in
    /// each of their cells when one was copied, and gives the table as it
    /// becomes, for the caller to put in place. The styles that the text of
    /// the cells names are found by name or brought in, and each cell takes a
    /// copy of its own of the comment and of the objects of the cell copied.
    /// With `insert`, they go in rows or columns added before the first area,
    /// unless the table has no room for them.
    pub fn cells_pasted(
        &mut self,
        id: NodeId,
        to: &[Area],
        copy: &CellCopy,
        how: Paste,
        insert: Option<Axis>,
        locale: &Locale,
    ) -> Result<PastedCells, ModelError> {
        let object = self.document().objects().get(id);
        let Some(object) = object.cloned() else {
            return Err(ModelError::UnknownObject(id));
        };
        let ObjectKind::Table(table) = &object.kind else {
            return Err(ModelError::NotATable(id));
        };
        let mut cells = copy.cells.clone();
        for table in [&mut cells.cells, &mut cells.results] {
            let mut holder = object.clone();
            holder.kind = ObjectKind::Table(Arc::new(table.clone()));
            let holder = self.adopt_object_styles(&copy.document, &[holder])?.pop();
            if let Some(ObjectKind::Table(own)) = holder.map(|holder| holder.kind) {
                *table = Arc::unwrap_or_clone(own);
            }
        }
        let mut grown = (**table).clone();
        let own = copy.here && copy.from == id;
        let mut to = to.to_vec();
        if let Some((axis, first)) = insert.zip(to.first().copied()) {
            let (rows, cols) = (cells.cells.rows(), cells.cells.cols());
            // Whole rows and columns go from the first cell of the table.
            let (at, count, added) = match axis {
                Axis::Rows => {
                    let col = if cols < grown.cols() { first.col } else { 0 };
                    let added = grown.insert_rows(first.row, rows);
                    (Area::cell(first.row, col), rows, added)
                }
                Axis::Columns => {
                    let row = if rows < grown.rows() { first.row } else { 0 };
                    let added = grown.insert_cols(first.col, cols);
                    (Area::cell(row, first.col), cols, added)
                }
            };
            if added.is_err() {
                to.clear();
            } else {
                if own {
                    let line = if axis == Axis::Rows { at.row } else { at.col };
                    cells = cells.after_lines(axis, line, count);
                }
                to = vec![at];
            }
        }
        let cells = grown.grow_for_cells(&to, &cells, own);
        let mut table = grown.clone();
        let landed = table.paste_cells(&to, &cells, how, locale);
        let objects = self.adopt_object_styles(&copy.document, &copy.objects)?;
        for area in &landed {
            for (r, c) in area.cells() {
                self.copy_cell_marks(&mut table, &grown, (r, c), copy, &objects)?;
            }
        }
        Ok(PastedCells {
            grown,
            table,
            landed,
        })
    }

    /// Gives a cell just pasted, which was another one in `before`, its own
    /// copy of its comment and of the objects in its lines.
    fn copy_cell_marks(
        &mut self,
        table: &mut Table,
        before: &Table,
        (row, col): (u32, u32),
        copy: &CellCopy,
        objects: &[Object],
    ) -> Result<(), ModelError> {
        let (cell, was) = (table.cell(row, col), before.cell(row, col));
        // A cell pasted over itself keeps those it has.
        let kept = copy.here && cell.comment == was.comment;
        if let Some(id) = cell.comment.filter(|_| !kept) {
            let comment = copy
                .document
                .comments()
                .get(NodeId::from_nonzero(id))
                .cloned();
            let own = comment.map(|mut comment| {
                comment.id = self.new_id();
                comment
            });
            table.cell_mut(row, col).comment = own.as_ref().map(|own| own.id.nonzero());
            if let Some(own) = own {
                self.set_comment(own.id, Some(own))?;
            }
        }
        let cell = table.cell(row, col);
        let kept = copy.here && cell.objects == was.objects;
        if !cell.objects.is_empty() && !kept {
            let marks: Vec<NodeId> = cell
                .objects
                .iter()
                .copied()
                .map(NodeId::from_nonzero)
                .collect();
            let copies = self.copy_marked_objects(&marks, objects)?;
            let own: Vec<_> = marks
                .iter()
                .filter_map(|mark| copies.get(mark).map(|id| id.nonzero()))
                .collect();
            table.cell_mut(row, col).objects = own.into();
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::table::Content;
    use crate::{Anchor, Comment, Editor, Frame};

    /// A document with a table whose cell B2 has a comment.
    fn commented(text: &str) -> (Editor, NodeId) {
        let mut editor = Editor::new(Document::new_page_layout());
        let edited = editor.edit("Table", |edit| {
            let id = edit.new_id();
            let kind = ObjectKind::Table(Arc::new(Table::new(4, 3)));
            let mut table = Object::new(id, kind, Frame::from_pt(0.0, 0.0, 300.0, 80.0));
            table.anchor = Anchor::Page(0);
            edit.add_object(table)?;
            let comment = Comment {
                id,
                author: "Ana".into(),
                date: None,
                text: text.into(),
                replies: Arc::new([]),
                surface: None,
            };
            edit.add_cell_comment(id, 1, 1, comment)?;
            Ok(id)
        });
        let id = edited.unwrap();
        (editor, id)
    }

    /// T079 AC-11: the comment of another document comes, though one of this
    /// document has the same identifier.
    #[test]
    fn t079_a_comment_comes_from_another_document() {
        let ((from, id), (mut to, there)) = (commented("From"), commented("To"));
        let locale = Locale::en_us();
        assert_eq!(id, there, "the two are made alike");
        let cell = [Area::cell(1, 1)];
        let mut copy = from.document().copy_cells(id, &cell, 0.0, &locale).unwrap();
        for (here, text) in [(true, "To"), (false, "From")] {
            copy.here = here;
            let pasted = to.edit("Paste", |edit| {
                let pasted = edit.cells_pasted(there, &cell, &copy, Paste::Whole, None, &locale)?;
                let comment = pasted.table.cell(1, 1).comment.map(NodeId::from_nonzero);
                Ok(edit.document().comments().get(comment.unwrap()).cloned())
            });
            assert_eq!(&*pasted.unwrap().unwrap().text, text);
        }
    }

    /// T079 AC-9: with no room for the rows, nothing lands.
    #[test]
    fn t079_a_full_table_takes_no_copied_rows() {
        let (mut editor, id) = commented("A");
        let locale = Locale::en_us();
        let rows = [Area {
            row: 0,
            col: 0,
            rows: 4,
            cols: 3,
        }];
        let copy = editor
            .document()
            .copy_cells(id, &rows, 0.0, &locale)
            .unwrap();
        let object = editor.document().objects().get(id).cloned().unwrap();
        let pasted = editor.edit("Full", |edit| {
            let mut full = object;
            let mut table = Table::new(crate::table::MAX_CELLS, 1);
            table.set_content(5, 0, Content::Bool(true));
            full.kind = ObjectKind::Table(Arc::new(table));
            edit.replace_object(full)?;
            edit.cells_pasted(id, &rows, &copy, Paste::Whole, Some(Axis::Rows), &locale)
        });
        let pasted = pasted.unwrap();
        assert!(pasted.landed.is_empty());
        assert_eq!(pasted.table, pasted.grown);
    }
}

// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The sheets of a spreadsheet of Desk Tables (NTAB-01 to NTAB-04).
//!
//! A spreadsheet is a document whose container is its sheets (D-059).
//! Each sheet has a stable identifier and a name that no other sheet has,
//! whatever the case. Its tables, charts and other objects are the objects
//! of the document anchored to it ([`Anchor::Sheet`]), so inserting,
//! removing and replacing them are the same operations as on a page or a
//! slide. The order in which they are among the objects of the sheet is
//! the order in which the sidebar lists them, and their frames are where
//! they are on the sheet, so the one does not move the other (NTAB-03).
//!
//! The names that new sheets and tables take are made from a stem that
//! the caller passes in its language, such as "Planilha" or "Tabela", so
//! that the model knows nothing of translations.

use std::cmp::Ordering;
use std::sync::Arc;

use crate::document::{Container, Document};
use crate::error::ModelError;
use crate::id::NodeId;
use crate::object::{Anchor, Frame, Object, ObjectKind, Objects};
use crate::op::Op;
use crate::transaction::Edit;
use crate::units::Length;

/// The width of a column of a new table on a sheet, in points, as in
/// Numbers 16.0 (B-274).
pub const COLUMN_WIDTH: f64 = 98.0;
/// The height of a row of a new table on a sheet, in points, as in Numbers
/// 16.0 (B-274).
pub const ROW_HEIGHT: f64 = 20.0;
/// Where the first table of a new sheet is, from the top left corner of
/// the sheet, in points.
pub const FIRST_TABLE_ORIGIN: (f64, f64) = (36.0, 36.0);
/// The rows and the columns of the table of the Blank template, as in
/// Numbers 16.0, with one header row and one header column.
pub const BLANK_TABLE: (u32, u32) = (22, 7);
/// Those of a new table, and of the one of a new sheet (NTAB-05).
pub const NEW_TABLE: (u32, u32) = (10, 5);

/// A sheet: a named canvas of tables, charts and other objects
/// (NTAB-01, NTAB-04).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Sheet {
    /// The identifier, which stays when the sheet moves or is renamed.
    pub id: NodeId,
    /// The name, unique in the document whatever its case ("Planilha 1").
    pub name: String,
}

/// The container of a spreadsheet: its sheets, in order, never fewer
/// than one, and the objects on them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Sheets {
    /// The sheets, in order.
    pub(crate) sheets: imbl::Vector<Sheet>,
    /// The objects of all the sheets, each anchored to its own, from
    /// back to front.
    pub(crate) objects: Objects,
    /// The comments on their texts, on the objects and on the cells
    /// (T174).
    pub(crate) comments: crate::Comments,
}

/// The name without the spaces around it, unless nothing is left.
pub(crate) fn checked_name(name: &str) -> Result<&str, ModelError> {
    let name = name.trim();
    if name.is_empty() {
        Err(ModelError::EmptyName)
    } else {
        Ok(name)
    }
}

/// Whether two names are the same name, whatever their case.
pub(crate) fn same_name(a: &str, b: &str) -> bool {
    a.trim().to_lowercase() == b.trim().to_lowercase()
}

/// `stem` and the lowest number from `start` that none of `taken` is.
pub(crate) fn first_free<'a>(
    stem: &str,
    start: u32,
    taken: impl Iterator<Item = &'a str> + Clone,
) -> String {
    (start..)
        .map(|n| format!("{stem} {n}"))
        .find(|name| !taken.clone().any(|t| same_name(t, name)))
        .unwrap_or_else(|| stem.to_owned())
}

/// A table of `rows` by `columns` on the sheet `sheet`, called `name`,
/// with its top left corner at `origin`, in points. It has one header
/// row and one header column, the sizes of the cells of Numbers 16.0 and the
/// look of new tables.
fn sheet_table(
    styles: &crate::TableStyles,
    id: NodeId,
    sheet: NodeId,
    name: &str,
    (rows, columns): (u32, u32),
    (x, y): (f64, f64),
) -> Object {
    let mut table = crate::Table::new(rows, columns);
    table.name = name.to_owned();
    styles.dress(&mut table, None);
    // Thousandths of a point.
    let height = (ROW_HEIGHT * 1000.0).round() as u32;
    let width = (COLUMN_WIDTH * 1000.0).round() as u32;
    for row in 0..table.rows() {
        table.set_height(row, height);
    }
    for column in 0..table.cols() {
        table.set_width(column, width);
    }
    let (w, h) = table_size(&table);
    let mut object = Object::new(
        id,
        ObjectKind::Table(Arc::new(table)),
        Frame::from_pt(x, y, w, h),
    );
    object.anchor = Anchor::Sheet(sheet);
    object
}

/// The first table of a sheet, called `name`, at its top left (NTAB-01,
/// NTAB-02).
fn first_table(
    styles: &crate::TableStyles,
    id: NodeId,
    sheet: NodeId,
    name: &str,
    size: (u32, u32),
) -> Object {
    sheet_table(styles, id, sheet, name, size, FIRST_TABLE_ORIGIN)
}

impl Document {
    /// Makes a spreadsheet as the Blank template starts it: one sheet,
    /// called `sheet` and the number 1, with a table called `table` and
    /// the number 1, of 7 columns and 22 rows, whose name shows (NTAB-01).
    pub fn new_spreadsheet(sheet: &str, table: &str) -> Self {
        let mut document = Self::new_word_processing();
        let first = Sheet {
            id: document.new_id(),
            name: format!("{sheet} 1"),
        };
        let name = format!("{table} 1");
        let table = document.new_id();
        let mut table = first_table(document.table_styles(), table, first.id, &name, BLANK_TABLE);
        if let ObjectKind::Table(table) = &mut table.kind {
            Arc::make_mut(table).options.show_name = true;
        }
        let mut objects = Objects::default();
        objects.insert(0, table);
        document.container = Container::Sheets(Sheets {
            sheets: imbl::vector![first],
            objects,
            comments: crate::Comments::default(),
        });
        document
    }

    /// Makes a spreadsheet of a document that a reader built as text, of
    /// the sheets `names`, in order (SF-13). An object anchored to page
    /// `n` goes on sheet `n`, with the objects in its texts and its cells;
    /// the other objects go away, with their comments. A name that is
    /// empty, or that an earlier sheet has, becomes `stem` with the first
    /// free number, and so does the one sheet of a spreadsheet without
    /// names.
    pub fn into_spreadsheet(mut self, names: &[String], stem: &str) -> Self {
        let mut sheets: imbl::Vector<Sheet> = imbl::Vector::new();
        // The names taken, as `same_name` compares them, and the next
        // number to try after the stem: a file may hold thousands of
        // sheets, all without a name.
        let key = |name: &str| name.trim().to_lowercase();
        let mut taken = std::collections::HashSet::new();
        let mut next = 1u32;
        for name in names
            .iter()
            .map(String::as_str)
            .chain(names.is_empty().then_some(""))
        {
            let name = match checked_name(name) {
                Ok(name) if !taken.contains(&key(name)) => name.to_owned(),
                _ => loop {
                    let name = format!("{stem} {next}");
                    next += 1;
                    if !taken.contains(&key(&name)) {
                        break name;
                    }
                },
            };
            taken.insert(key(&name));
            let id = self.new_id();
            sheets.push_back(Sheet { id, name });
        }
        let on_sheet = |object: &Object| match object.anchor {
            Anchor::Page(page) => sheets.get(page as usize).map(|s| Anchor::Sheet(s.id)),
            _ => None,
        };
        let placed: Vec<Object> = self
            .objects()
            .iter()
            .filter(|o| on_sheet(o).is_some())
            .cloned()
            .collect();
        let inside: std::collections::HashSet<NodeId> = self
            .objects_in_texts_of(&placed)
            .iter()
            .filter(|o| o.anchor == Anchor::InText)
            .map(|o| o.id)
            .collect();
        let mut objects = Objects::default();
        for object in self.objects().iter() {
            let anchor = on_sheet(object).or(inside.contains(&object.id).then_some(Anchor::InText));
            let Some(anchor) = anchor else {
                continue;
            };
            let mut object = object.clone();
            object.anchor = anchor;
            objects.insert(objects.len(), object);
        }
        let comments = self.comments().clone();
        self.container = Container::Sheets(Sheets {
            sheets,
            objects,
            comments,
        });
        let placed: std::collections::HashSet<NodeId> = self
            .comment_places()
            .into_iter()
            .map(|p| p.id)
            .chain(self.object_comments().into_iter().map(|(id, _)| id))
            .chain(self.cell_comments().into_iter().map(|c| c.id))
            .collect();
        self.comments_mut().keep(&placed);
        self
    }

    /// Whether the document is a spreadsheet.
    pub fn is_spreadsheet(&self) -> bool {
        matches!(self.container, Container::Sheets(_))
    }

    /// The sheets of a spreadsheet, in order; none for another document.
    pub fn sheets(&self) -> Option<&imbl::Vector<Sheet>> {
        match &self.container {
            Container::Sheets(sheets) => Some(&sheets.sheets),
            Container::Pages(_) | Container::Slides(_) => None,
        }
    }

    /// The place of a sheet in the list, by identifier.
    pub fn sheet_index(&self, id: NodeId) -> Result<usize, ModelError> {
        let sheets = self.sheets().ok_or(ModelError::NotASpreadsheet)?;
        sheets
            .iter()
            .position(|s| s.id == id)
            .ok_or(ModelError::UnknownSheet(id))
    }

    /// A sheet, by identifier.
    pub fn sheet(&self, id: NodeId) -> Result<&Sheet, ModelError> {
        let index = self.sheet_index(id)?;
        self.sheets()
            .and_then(|s| s.get(index))
            .ok_or(ModelError::UnknownSheet(id))
    }

    /// The objects of a sheet, in the order that the sidebar lists them,
    /// which is from back to front.
    pub fn sheet_objects(&self, id: NodeId) -> Vec<&Object> {
        self.objects()
            .iter()
            .filter(|o| o.anchor == Anchor::Sheet(id))
            .collect()
    }

    pub(crate) fn sheets_mut(&mut self) -> Result<&mut imbl::Vector<Sheet>, ModelError> {
        match &mut self.container {
            Container::Sheets(sheets) => Ok(&mut sheets.sheets),
            Container::Pages(_) | Container::Slides(_) => Err(ModelError::NotASpreadsheet),
        }
    }

    /// Checks that a sheet may be in the list beside the others: a
    /// spreadsheet, a name, and one that no other sheet has.
    pub(crate) fn check_sheet(&self, sheet: &Sheet) -> Result<(), ModelError> {
        let sheets = self.sheets().ok_or(ModelError::NotASpreadsheet)?;
        let name = checked_name(&sheet.name)?;
        if sheets
            .iter()
            .any(|s| s.id != sheet.id && same_name(&s.name, name))
        {
            return Err(ModelError::NameTaken(name.to_owned()));
        }
        Ok(())
    }

    /// Checks that the document has the place an object is anchored to: a
    /// sheet of its own or the text of another object in a spreadsheet,
    /// and anything but a sheet in another document.
    pub(crate) fn check_anchor(&self, object: &Object) -> Result<(), ModelError> {
        match (object.anchor, self.is_spreadsheet()) {
            (Anchor::Sheet(sheet), true) => self.sheet_index(sheet).map(drop),
            (Anchor::InText, true) => Ok(()),
            (Anchor::Sheet(_), false) | (_, true) => Err(ModelError::WrongAnchor(object.id)),
            (_, false) => Ok(()),
        }
    }
}

impl Edit {
    /// `stem` and the lowest number from 1 that no sheet is called, as
    /// "Planilha 2".
    fn new_sheet_name(&self, stem: &str) -> String {
        let sheets = self.document().sheets().cloned().unwrap_or_default();
        first_free(stem, 1, sheets.iter().map(|s| s.name.as_str()))
    }

    /// Adds a sheet after the sheet `after`, or at the end, with a table
    /// as the template has on a new sheet (NTAB-02), and returns its
    /// identifier. The sheet is called `sheet` with the first free
    /// number, and the table `table` 1.
    pub fn add_sheet(
        &mut self,
        after: Option<NodeId>,
        sheet: &str,
        table: &str,
    ) -> Result<NodeId, ModelError> {
        let len = self
            .document()
            .sheets()
            .ok_or(ModelError::NotASpreadsheet)?
            .len();
        let index = match after {
            Some(after) => self.document().sheet_index(after)? + 1,
            None => len,
        };
        let new = Sheet {
            id: self.new_id(),
            name: self.new_sheet_name(sheet),
        };
        let id = new.id;
        self.apply(Op::InsertSheet { index, sheet: new })?;
        self.make_room(index)?;
        let name = format!("{table} 1");
        let table = self.new_id();
        let table = first_table(self.document().table_styles(), table, id, &name, NEW_TABLE);
        self.add_object(table)?;
        Ok(id)
    }

    /// Puts a copy of a sheet right after it, with copies of all it holds
    /// (NTAB-02), and returns the identifier of the copy. The copy is
    /// called as the sheet, with `copy` and a number when that is taken,
    /// as in "Despesas (cópia)" or "Despesas (cópia) 2".
    pub fn duplicate_sheet(&mut self, id: NodeId, copy: &str) -> Result<NodeId, ModelError> {
        let index = self.document().sheet_index(id)?;
        let sheets = self.document().sheets().cloned().unwrap_or_default();
        let base = format!("{} {copy}", self.document().sheet(id)?.name);
        let name = if sheets.iter().any(|s| same_name(&s.name, &base)) {
            first_free(&base, 2, sheets.iter().map(|s| s.name.as_str()))
        } else {
            base
        };
        let new = Sheet {
            id: self.new_id(),
            name,
        };
        let copy = new.id;
        self.apply(Op::InsertSheet {
            index: index + 1,
            sheet: new,
        })?;
        self.make_room(index + 1)?;
        let guides: Vec<_> = self.document().guides_of(index as u32).collect();
        self.paste_guides(index as u32 + 1, &guides)?;
        let mut objects: Vec<Object> = self
            .document()
            .sheet_objects(id)
            .into_iter()
            .map(|o| Object {
                anchor: Anchor::Sheet(copy),
                ..o.clone()
            })
            .collect();
        // With the objects in their texts and cells (W106).
        let nested = self.document().objects_in_texts_of(&objects);
        objects.extend(nested);
        self.add_copies(&objects)?;
        // Its tables read one another (T108-references AC-15).
        self.copied.clear();
        let comments: Vec<_> = self.document().comments().iter().cloned().collect();
        self.copy_surface_comments(&comments, id, copy)?;
        Ok(copy)
    }

    /// Deletes a sheet with what it holds (NTAB-02), unless it is the
    /// only one.
    pub fn delete_sheet(&mut self, id: NodeId) -> Result<(), ModelError> {
        let count = self
            .document()
            .sheets()
            .ok_or(ModelError::NotASpreadsheet)?
            .len();
        let index = self.document().sheet_index(id)? as u32;
        if count == 1 {
            return Err(ModelError::LastSheet);
        }
        let on_it: Vec<Object> = self
            .document()
            .sheet_objects(id)
            .into_iter()
            .cloned()
            .collect();
        let inner = crate::objects_in_texts(&on_it);
        for object in on_it {
            if let ObjectKind::TextBox(text) = &object.kind {
                self.unlink_text_box(object.id, text)?;
            }
            self.remove_object(object.id)?;
        }
        // And those in their texts and cells, which nothing holds now.
        self.remove_unmarked_objects(&inner)?;
        self.apply(Op::RemoveSheet { sheet: id })?;
        self.follow_pages(|p| match p.cmp(&index) {
            Ordering::Less => Some(p),
            Ordering::Equal => None,
            Ordering::Greater => Some(p - 1),
        })
    }

    /// Takes the guides and the links along after a sheet comes in at
    /// `index`.
    fn make_room(&mut self, index: usize) -> Result<(), ModelError> {
        self.follow_pages(|p| Some(p + u32::from(p as usize >= index)))
    }

    /// Renames a sheet (NTAB-04). Names are unique in the document,
    /// whatever their case, and the spaces around them go.
    pub fn rename_sheet(&mut self, id: NodeId, name: &str) -> Result<(), ModelError> {
        let name = checked_name(name)?;
        let old = self.document().sheet(id)?;
        if old.name == name {
            return Ok(());
        }
        let sheet = Sheet {
            id,
            name: name.to_owned(),
        };
        self.apply(Op::ReplaceSheet { sheet })
    }

    /// Moves a sheet so that it lands at `to` in the list, with what it
    /// holds (NTAB-03).
    pub fn move_sheet(&mut self, id: NodeId, to: usize) -> Result<(), ModelError> {
        let from = self.document().sheet_index(id)?;
        if from == to {
            return Ok(());
        }
        self.apply(Op::MoveSheet { sheet: id, to })?;
        let (from, to) = (from as u32, to as u32);
        self.follow_pages(|p| {
            Some(match p {
                p if p == from => to,
                p if from < p && p <= to => p - 1,
                p if to <= p && p < from => p + 1,
                p => p,
            })
        })
    }
}

/// The space between a new table and what is above it, in points.
pub const NEW_TABLE_GAP: f64 = 36.0;

/// What a table shows of its rows and columns: how many there are, and
/// how many of them are headers and footers (NTAB-06, NTAB-09).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Outline {
    /// Rows, headers and footers included.
    pub rows: u32,
    /// Columns, headers included.
    pub columns: u32,
    /// Header rows at the top, 0 to 5.
    pub header_rows: u32,
    /// Header columns at the start, 0 to 5.
    pub header_columns: u32,
    /// Footer rows at the bottom, 0 to 5.
    pub footer_rows: u32,
}

impl Outline {
    /// The outline of a table.
    pub fn of(table: &crate::Table) -> Self {
        Self {
            rows: table.rows(),
            columns: table.cols(),
            header_rows: table.header_rows(),
            header_columns: table.header_cols(),
            footer_rows: table.footer_rows(),
        }
    }

    /// The outline with its headers and footers fitted in it, with a body
    /// row and a body column left.
    pub fn fitted(mut self) -> Self {
        self.rows = self.rows.max(1);
        self.columns = self.columns.max(1);
        self.header_columns = self.header_columns.min(self.columns - 1).min(5);
        let rows = self.rows - 1;
        self.header_rows = self.header_rows.min(rows).min(5);
        self.footer_rows = self.footer_rows.min(rows - self.header_rows).min(5);
        self
    }

    /// Gives a table the outline, fitted, adding and taking rows at the end
    /// of the body and columns at the right (NTAB-06).
    pub fn apply_to(self, table: &mut crate::Table) -> Result<(), desk_table::TableError> {
        let outline = self.fitted();
        table.set_rows(outline.rows)?;
        // The headers and the footers first go, so that no count is more
        // than the rows left.
        table.set_footer_rows(0)?;
        table.set_header_rows(0)?;
        table.set_header_cols(0)?;
        let columns = table.cols();
        if outline.columns > columns {
            table.insert_cols(columns, outline.columns - columns)?;
        } else if outline.columns < columns {
            table.delete_cols(outline.columns, columns - outline.columns)?;
        }
        table.set_header_rows(outline.header_rows)?;
        table.set_header_cols(outline.header_columns)?;
        table.set_footer_rows(outline.footer_rows)
    }
}

/// The width and the height of a table, in points: those of its columns
/// and rows (B-201).
fn table_size(table: &crate::Table) -> (f64, f64) {
    let height: u64 = (0..table.rows()).map(|r| u64::from(table.height(r))).sum();
    (
        f64::from(table.total_width()) / 1000.0,
        height as f64 / 1000.0,
    )
}

impl Edit {
    /// The object of a sheet, and the sheet, by identifier.
    fn sheet_object(&self, id: NodeId) -> Result<(Object, NodeId), ModelError> {
        let object = self
            .document()
            .objects()
            .get(id)
            .cloned()
            .ok_or(ModelError::UnknownObject(id))?;
        match object.anchor {
            Anchor::Sheet(sheet) => Ok((object, sheet)),
            _ => Err(ModelError::WrongAnchor(id)),
        }
    }

    /// The table of an object of a sheet, to change with `f`, and the
    /// object with it changed.
    fn change_table(
        &mut self,
        id: NodeId,
        f: impl FnOnce(&mut crate::Table) -> Result<(), ModelError>,
    ) -> Result<(), ModelError> {
        let (mut object, _) = self.sheet_object(id)?;
        let ObjectKind::Table(table) = &object.kind else {
            return Err(ModelError::NotATable(id));
        };
        let mut table = crate::Table::clone(table);
        f(&mut table)?;
        object.kind = ObjectKind::Table(Arc::new(table));
        self.replace_object(object)
    }

    /// Puts a new table of `rows` by `columns`, with one header row and
    /// one header column, on a sheet, at its left and under what is
    /// there, and returns its identifier (NTAB-05). It is called `stem`
    /// with the first number that no table of the sheet has.
    pub fn insert_table(
        &mut self,
        sheet: NodeId,
        stem: &str,
        rows: u32,
        columns: u32,
    ) -> Result<NodeId, ModelError> {
        self.document().sheet_index(sheet)?;
        let on_it = self.document().sheet_objects(sheet);
        let name = first_free(stem, 1, on_it.iter().map(|o| object_name(o)));
        let top = if on_it.is_empty() {
            FIRST_TABLE_ORIGIN.1
        } else {
            self.document()
                .surface_size(Surface::Sheet(sheet))?
                .1
                .to_pt()
                + NEW_TABLE_GAP
        };
        let id = self.new_id();
        let object = sheet_table(
            self.document().table_styles(),
            id,
            sheet,
            &name,
            (rows, columns),
            (FIRST_TABLE_ORIGIN.0, top),
        );
        self.add_object(object)?;
        Ok(id)
    }

    /// Renames a table of a sheet (NTAB-09). Names of the tables and
    /// charts of a sheet are unique on it, whatever their case.
    pub fn rename_table(&mut self, id: NodeId, name: &str) -> Result<(), ModelError> {
        let name = checked_name(name)?;
        let (_, sheet) = self.sheet_object(id)?;
        if self
            .document()
            .sheet_objects(sheet)
            .iter()
            .any(|o| o.id != id && same_name(object_name(o), name))
        {
            return Err(ModelError::NameTaken(name.to_owned()));
        }
        self.change_table(id, |table| {
            name.clone_into(&mut table.name);
            Ok(())
        })
    }

    /// Moves an object of a sheet so that it lands at `to` in the list of
    /// the sheet, without moving it on the sheet (NTAB-03).
    pub fn move_in_sheet(&mut self, id: NodeId, to: usize) -> Result<(), ModelError> {
        let (object, sheet) = self.sheet_object(id)?;
        let listed: Vec<NodeId> = self
            .document()
            .sheet_objects(sheet)
            .iter()
            .map(|o| o.id)
            .collect();
        let Some(target) = listed.get(to).copied() else {
            return Err(ModelError::IndexOutOfBounds {
                index: to,
                len: listed.len(),
            });
        };
        if target == id {
            return Ok(());
        }
        // Taken out, it goes in at the place of the object it lands on:
        // after it when it moves down, as that one moved back by one, and
        // before it when it moves up.
        let index = self.document().objects().index_of(target).unwrap_or(0);
        self.apply(Op::RemoveObject { object: id })?;
        self.apply(Op::InsertObject { index, object })
    }

    /// Gives a table that comes to a sheet where its name is taken the
    /// first free number after it (NTAB-09).
    pub(crate) fn name_on_sheet(&self, object: &mut Object) {
        let (Anchor::Sheet(sheet), ObjectKind::Table(table)) = (object.anchor, &object.kind) else {
            return;
        };
        let there = self.document().sheet_objects(sheet);
        if there.iter().any(|o| same_name(object_name(o), &table.name)) {
            let mut named = crate::Table::clone(table);
            named.name = first_free(&table.name, 2, there.iter().map(|o| object_name(o)));
            object.kind = ObjectKind::Table(Arc::new(named));
        }
    }

    /// Moves an object of a sheet to the end of the list of another
    /// sheet, where it keeps its place on the sheet (NTAB-03). A name
    /// taken there gets the first free number after it.
    pub fn move_to_sheet(&mut self, id: NodeId, sheet: NodeId) -> Result<(), ModelError> {
        let (mut object, from) = self.sheet_object(id)?;
        self.document().sheet_index(sheet)?;
        if from == sheet {
            return Ok(());
        }
        object.anchor = Anchor::Sheet(sheet);
        self.name_on_sheet(&mut object);
        // At the end of the list of objects, so last in the list of the
        // sheet, and drawn in front.
        self.apply(Op::RemoveObject { object: id })?;
        let index = self.document().objects().len();
        self.apply(Op::InsertObject { index, object })
    }
}

/// The name of an object of a sheet as the sidebar lists it: that of a
/// table, or empty.
pub fn object_name(object: &Object) -> &str {
    match &object.kind {
        ObjectKind::Table(table) => &table.name,
        _ => "",
    }
}

/// A place that objects are on: a page, a sheet or a slide (D-059).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Surface {
    /// A page of a document of Desk Writer, by its index from 0.
    Page(u32),
    /// A sheet of Desk Tables, by its identifier.
    Sheet(NodeId),
    /// A slide of Desk Slides, by its identifier.
    Slide(NodeId),
}

/// What a surface is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SurfaceKind {
    /// A page.
    Page,
    /// A sheet.
    Sheet,
    /// A slide.
    Slide,
}

impl Surface {
    /// What the surface is.
    pub fn kind(self) -> SurfaceKind {
        match self {
            Self::Page(_) => SurfaceKind::Page,
            Self::Sheet(_) => SurfaceKind::Sheet,
            Self::Slide(_) => SurfaceKind::Slide,
        }
    }
}

impl Document {
    /// The surfaces of the document, in order: its sheets, its slides, or
    /// the pages of a page layout document. The pages of a word
    /// processing document come from its layout, so none is listed.
    pub fn surfaces(&self) -> Vec<Surface> {
        match &self.container {
            Container::Sheets(sheets) => {
                sheets.sheets.iter().map(|s| Surface::Sheet(s.id)).collect()
            }
            Container::Slides(presentation) => presentation
                .slides
                .iter()
                .map(|s| Surface::Slide(s.id))
                .collect(),
            Container::Pages(flow) => (0..flow.page.layout_pages.unwrap_or(0))
                .map(Surface::Page)
                .collect(),
        }
    }

    /// The anchor of the objects fixed on a surface.
    pub fn surface_anchor(&self, surface: Surface) -> Result<Anchor, ModelError> {
        match surface {
            Surface::Page(page) => match &self.container {
                Container::Pages(flow) => match flow.page.layout_pages {
                    Some(count) if page >= count => Err(ModelError::IndexOutOfBounds {
                        index: page as usize,
                        len: count as usize,
                    }),
                    _ => Ok(Anchor::Page(page)),
                },
                _ => Err(ModelError::NoPages),
            },
            Surface::Sheet(id) => self.sheet_index(id).map(|_| Anchor::Sheet(id)),
            Surface::Slide(id) => {
                let index = self.slide_index(id)?;
                Ok(Anchor::Page(u32::try_from(index).unwrap_or(u32::MAX)))
            }
        }
    }

    /// The anchor of what is fixed on the page, the slide or the sheet at
    /// `index`, from 0, as the layout numbers them.
    pub fn anchor_on(&self, index: usize) -> Anchor {
        match self.sheets().and_then(|sheets| sheets.get(index)) {
            Some(sheet) => Anchor::Sheet(sheet.id),
            None => Anchor::Page(u32::try_from(index).unwrap_or(u32::MAX)),
        }
    }

    /// The objects fixed on a surface, from back to front. Those of a page
    /// are those fixed on it, not those that move with the text, whose
    /// page only the layout knows.
    pub fn surface_objects(&self, surface: Surface) -> Result<Vec<&Object>, ModelError> {
        let anchor = self.surface_anchor(surface)?;
        Ok(self
            .objects()
            .iter()
            .filter(|o| o.anchor == anchor)
            .collect())
    }

    /// The width and the height of a surface. A page has the size of the
    /// page setup, and a slide that of the presentation. A sheet has no
    /// size: it gives the room that its objects take from its top left
    /// corner.
    pub fn surface_size(&self, surface: Surface) -> Result<(Length, Length), ModelError> {
        let objects = self.surface_objects(surface)?;
        if surface.kind() != SurfaceKind::Sheet {
            let page = self.page_setup();
            return Ok((page.width, page.height));
        }
        Ok(objects
            .iter()
            .fold((Length::ZERO, Length::ZERO), |(w, h), o| {
                (
                    w.max(o.frame.x + o.frame.width),
                    h.max(o.frame.y + o.frame.height),
                )
            }))
    }
}

impl Edit {
    /// Puts copies of objects on a surface, with identifiers of their own,
    /// in front of the others there, and returns those identifiers in the
    /// same order. Each copy is the object it copies, but for its
    /// identifiers and for what it is anchored to: objects copied from a
    /// page, a sheet or a slide land on any of the three alike, where
    /// their frames put them from the top left corner (D-059).
    pub fn paste_objects_on(
        &mut self,
        surface: Surface,
        objects: &[Object],
    ) -> Result<Vec<NodeId>, ModelError> {
        let anchor = self.document().surface_anchor(surface)?;
        // Those in the texts of others keep their place there (W106).
        let objects: Vec<Object> = objects
            .iter()
            .map(|o| Object {
                anchor: if o.anchor == Anchor::InText {
                    Anchor::InText
                } else {
                    anchor
                },
                ..o.clone()
            })
            .collect();
        self.add_copies(&objects)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Editor, Shape};
    use proptest::prelude::*;

    fn spreadsheet() -> Editor {
        Editor::new(Document::new_spreadsheet("Planilha", "Tabela"))
    }

    fn names(editor: &Editor) -> Vec<String> {
        let sheets = editor.document().sheets().unwrap();
        sheets.iter().map(|s| s.name.clone()).collect()
    }

    fn first_sheet(editor: &Editor) -> NodeId {
        editor.document().sheets().unwrap()[0].id
    }

    fn rectangle(id: NodeId, x: f64) -> Object {
        Object::new(
            id,
            ObjectKind::Shape(Shape::Rectangle),
            Frame::from_pt(x, 20.0, 100.0, 50.0),
        )
    }

    #[test]
    fn sf13_ac3_a_text_read_by_a_reader_becomes_a_spreadsheet() {
        let mut text = Document::new_word_processing();
        let (a, b, c) = (text.new_id(), text.new_id(), text.new_id());
        for (index, (id, page)) in [(a, 0), (b, 2), (c, 1)].into_iter().enumerate() {
            let mut object = rectangle(id, 10.0);
            object.anchor = Anchor::Page(page);
            text.apply(Op::InsertObject { index, object }).unwrap();
        }
        let names = ["Costs".to_owned(), String::new(), "costs".to_owned()];
        let sheets = text.into_spreadsheet(&names, "Sheet");
        let found: Vec<(String, Vec<NodeId>)> = sheets
            .sheets()
            .unwrap()
            .iter()
            .map(|s| {
                (
                    s.name.clone(),
                    sheets.sheet_objects(s.id).iter().map(|o| o.id).collect(),
                )
            })
            .collect();
        // An empty name and a name taken whatever its case get the stem.
        assert_eq!(
            found,
            [
                ("Costs".to_owned(), vec![a]),
                ("Sheet 1".to_owned(), vec![c]),
                ("Sheet 2".to_owned(), vec![b]),
            ]
        );
        // No names: one sheet.
        let one = Document::new_word_processing().into_spreadsheet(&[], "Sheet");
        assert_eq!(one.sheets().unwrap().len(), 1);
        // Thousands of sheets without a name, or of one name, each get
        // the next number, as fast as they come.
        let blank = vec![String::new(); 5_000];
        let same = vec!["Sheet 3".to_owned(); 5_000];
        let many =
            Document::new_word_processing().into_spreadsheet(&[blank, same].concat(), "Sheet");
        let names: Vec<&str> = many
            .sheets()
            .unwrap()
            .iter()
            .map(|s| s.name.as_str())
            .collect();
        assert_eq!(names.len(), 10_000);
        assert_eq!(names[..3], ["Sheet 1", "Sheet 2", "Sheet 3"]);
        // A name taken goes to the next free number.
        assert_eq!(names[5_000], "Sheet 5001");
        let unique: std::collections::HashSet<&str> = names.iter().copied().collect();
        assert_eq!(unique.len(), 10_000);
    }

    #[test]
    fn b166_ac1_three_containers_share_what_is_not_content() {
        let sheets = Document::new_spreadsheet("Planilha", "Tabela");
        let slides = Document::new_presentation();
        let pages = Document::new_word_processing();
        assert!(sheets.is_spreadsheet() && !sheets.is_presentation());
        assert!(slides.is_presentation() && !slides.is_spreadsheet());
        assert!(sheets.slides().is_none() && pages.sheets().is_none());
        assert_eq!(sheets.table_styles(), pages.table_styles());
        assert_eq!(sheets.object_styles(), pages.object_styles());
        assert_eq!(sheets.metadata(), pages.metadata());
        // A spreadsheet has no pages to change.
        let mut editor = spreadsheet();
        let paragraph = editor.document().body().get(0).unwrap().id();
        assert_eq!(
            editor.edit("Type", |edit| edit.apply(Op::ReplaceText {
                paragraph,
                range: 0..0,
                runs: vec![crate::Run::new("x")],
            })),
            Err(ModelError::NoPages)
        );
    }

    #[test]
    fn b166_ac2_names_are_unique_and_the_last_sheet_stays() {
        let mut editor = spreadsheet();
        let first = first_sheet(&editor);
        assert_eq!(
            editor.edit("Delete", |edit| edit.delete_sheet(first)),
            Err(ModelError::LastSheet)
        );
        let second = editor
            .edit("Add", |edit| edit.add_sheet(None, "Planilha", "Tabela"))
            .unwrap();
        assert_eq!(names(&editor), ["Planilha 1", "Planilha 2"]);
        let before = editor.document().clone();
        for (name, error) in [
            ("  ", ModelError::EmptyName),
            ("planilha 1", ModelError::NameTaken("planilha 1".into())),
        ] {
            assert_eq!(
                editor.edit("Rename", |edit| edit.rename_sheet(second, name)),
                Err(error)
            );
            assert_eq!(editor.document(), &before);
        }
        // A sheet may take its own name in another case, and the spaces
        // around a name go.
        editor
            .edit("Rename", |edit| {
                edit.rename_sheet(first, "PLANILHA 1")?;
                edit.rename_sheet(second, " Receitas ")
            })
            .unwrap();
        assert_eq!(names(&editor), ["PLANILHA 1", "Receitas"]);
        editor
            .edit("Move", |edit| edit.move_sheet(second, 0))
            .unwrap();
        assert_eq!(names(&editor), ["Receitas", "PLANILHA 1"]);
        assert_eq!(editor.document().sheet_index(second), Ok(0));
    }

    #[test]
    fn b166_ac2_the_list_of_a_sheet_is_apart_from_where_its_objects_are() {
        let mut editor = spreadsheet();
        let sheet = first_sheet(&editor);
        let id = editor
            .edit("Add", |edit| {
                let id = edit.new_id();
                let mut shape = rectangle(id, 500.0);
                shape.anchor = Anchor::Sheet(sheet);
                edit.add_object(shape)?;
                Ok(id)
            })
            .unwrap();
        let frame = editor.document().objects().get(id).unwrap().frame;
        editor
            .edit("Back", |edit| {
                edit.layer_objects(&[id], |_| true, crate::Layer::Back)
            })
            .unwrap();
        let listed = editor.document().sheet_objects(sheet);
        assert_eq!(listed[0].id, id);
        assert_eq!(listed[0].frame, frame);
    }

    #[test]
    fn b166_ac3_b274_a_new_document_has_the_table_of_the_blank_template() {
        let document = Document::new_spreadsheet("Planilha", "Tabela");
        let sheet = document.sheets().unwrap()[0].clone();
        assert_eq!(sheet.name, "Planilha 1");
        let objects = document.sheet_objects(sheet.id);
        assert_eq!(objects.len(), 1);
        let ObjectKind::Table(table) = &objects[0].kind else {
            panic!("a table");
        };
        assert_eq!(table.name, "Tabela 1");
        assert!(table.options.show_name);
        assert_eq!((table.rows(), table.cols()), (22, 7));
        assert_eq!((table.width(6), table.height(21)), (98_000, 20_000));
        assert_eq!((table.header_rows(), table.header_cols()), (1, 1));
        assert_eq!(
            objects[0].frame,
            Frame::from_pt(36.0, 36.0, 7.0 * COLUMN_WIDTH, 22.0 * ROW_HEIGHT)
        );
    }

    #[test]
    fn b166_ac7_each_surface_gives_its_kind_size_and_objects() {
        let slides = Document::new_presentation();
        let slide = slides.surfaces()[0];
        assert_eq!(slide.kind(), SurfaceKind::Slide);
        assert_eq!(
            slides.surface_size(slide),
            Ok((Length::from_points(1024), Length::from_points(768)))
        );
        let pages = Document::new_page_layout();
        assert_eq!(pages.surfaces(), [Surface::Page(0)]);
        let page = pages.page_setup();
        assert_eq!(
            pages.surface_size(Surface::Page(0)),
            Ok((page.width, page.height))
        );
        assert!(Document::new_word_processing().surfaces().is_empty());
        let sheets = Document::new_spreadsheet("Planilha", "Tabela");
        let sheet = sheets.surfaces()[0];
        assert_eq!(sheet.kind(), SurfaceKind::Sheet);
        assert_eq!(sheets.surface_objects(sheet).unwrap().len(), 1);
        assert_eq!(
            sheets.surface_size(sheet),
            Ok((
                Length::from_pt(36.0 + 7.0 * COLUMN_WIDTH),
                Length::from_pt(36.0 + 22.0 * ROW_HEIGHT)
            ))
        );
    }

    /// An editor of each kind, and a surface of it.
    fn each_surface() -> Vec<(Editor, Surface)> {
        let sheets = spreadsheet();
        let sheet = sheets.document().surfaces()[0];
        let slides = Editor::new(Document::new_presentation());
        let slide = slides.document().surfaces()[0];
        let pages = Editor::new(Document::new_page_layout());
        vec![(pages, Surface::Page(0)), (sheets, sheet), (slides, slide)]
    }

    #[test]
    fn b166_ac8_objects_go_in_and_out_of_each_surface_alike() {
        for (mut editor, surface) in each_surface() {
            let before = editor.document().clone();
            let anchor = before.surface_anchor(surface).unwrap();
            let id = editor
                .edit("Insert", |edit| {
                    let id = edit.new_id();
                    let mut shape = rectangle(id, 10.0);
                    shape.anchor = anchor;
                    let index = edit.document().objects().len();
                    edit.apply(Op::InsertObject {
                        index,
                        object: shape,
                    })?;
                    Ok(id)
                })
                .unwrap();
            let mut moved = editor.document().objects().get(id).unwrap().clone();
            moved.frame.x = Length::from_pt(300.0);
            editor
                .edit("Move", |edit| {
                    edit.apply(Op::ReplaceObject { object: moved })
                })
                .unwrap();
            let on = editor.document().surface_objects(surface).unwrap();
            assert_eq!(on.last().unwrap().frame.x, Length::from_pt(300.0));
            editor
                .edit("Delete", |edit| edit.apply(Op::RemoveObject { object: id }))
                .unwrap();
            assert_eq!(editor.document(), &before);
            editor.undo().unwrap();
            editor.undo().unwrap();
            editor.undo().unwrap();
            assert_eq!(editor.document(), &before, "{surface:?}");
        }
    }

    #[test]
    fn b166_ac9_objects_stay_with_their_sheet_and_go_with_it() {
        let mut editor = spreadsheet();
        let first = first_sheet(&editor);
        let table = editor.document().sheet_objects(first)[0].clone();
        let second = editor
            .edit("Add", |edit| edit.add_sheet(None, "Planilha", "Tabela"))
            .unwrap();
        editor
            .edit("Move", |edit| edit.move_sheet(first, 1))
            .unwrap();
        assert_eq!(editor.document().sheet_objects(first), [&table]);
        let copy = editor
            .edit("Duplicate", |edit| edit.duplicate_sheet(first, "(cópia)"))
            .unwrap();
        assert_eq!(
            names(&editor),
            ["Planilha 2", "Planilha 1", "Planilha 1 (cópia)"]
        );
        let copied = editor.document().sheet_objects(copy)[0].clone();
        assert_ne!(copied.id, table.id);
        assert_eq!(
            Object {
                id: table.id,
                anchor: table.anchor,
                origin: table.origin,
                ..copied
            },
            Object {
                origin: table.origin,
                ..editor.document().objects().get(table.id).unwrap().clone()
            }
        );
        let before = editor.document().clone();
        editor
            .edit("Delete", |edit| edit.delete_sheet(second))
            .unwrap();
        assert_eq!(editor.document().sheets().unwrap().len(), 2);
        assert!(editor.document().sheet_objects(second).is_empty());
        editor.undo().unwrap();
        assert_eq!(editor.document(), &before);
    }

    #[test]
    fn b166_ac9_objects_in_the_cells_of_a_table_go_with_its_sheet() {
        let mut editor = spreadsheet();
        let first = first_sheet(&editor);
        let table = editor.document().sheet_objects(first)[0].id;
        let shape = editor
            .edit("Put in a cell", |edit| {
                let id = edit.new_id();
                let mut shape = rectangle(id, 0.0);
                shape.anchor = Anchor::Sheet(first);
                edit.add_object(shape)?;
                edit.put_object_in_cell(id, table, (1, 1))?;
                Ok(id)
            })
            .unwrap();
        assert_eq!(
            editor.document().cell_object_marks().get(&shape),
            Some(&(table, (1, 1)))
        );
        assert_eq!(editor.document().sheet_objects(first).len(), 1);
        let in_cell = |editor: &Editor, sheet: NodeId| {
            let document = editor.document();
            let table = document.sheet_objects(sheet)[0].id;
            document
                .cell_object_marks()
                .into_iter()
                .filter(|(_, (holder, _))| *holder == table)
                .map(|(id, _)| id)
                .collect::<Vec<_>>()
        };
        let copy = editor
            .edit("Duplicate", |edit| edit.duplicate_sheet(first, "(cópia)"))
            .unwrap();
        let copied = in_cell(&editor, copy);
        assert_eq!(copied.len(), 1);
        assert_ne!(copied[0], shape);
        let other = editor
            .edit("Add", |edit| edit.add_sheet(None, "Planilha", "Tabela"))
            .unwrap();
        let given: Vec<Object> = [table, shape]
            .iter()
            .map(|&id| editor.document().objects().get(id).unwrap().clone())
            .collect();
        let pasted = editor
            .edit("Paste", |edit| {
                edit.paste_objects_on(Surface::Sheet(other), &given)
            })
            .unwrap();
        assert_eq!(pasted.len(), 1);
        assert_eq!(editor.document().sheet_objects(other).len(), 2);
        let before = editor.document().clone();
        let count = before.objects().len();
        editor
            .edit("Delete", |edit| edit.delete_sheet(copy))
            .unwrap();
        assert_eq!(editor.document().objects().len(), count - 2);
        editor.undo().unwrap();
        assert_eq!(editor.document(), &before);
    }

    #[test]
    fn b166_ac10_an_object_pasted_on_another_surface_is_the_same_object() {
        let mut pages = Editor::new(Document::new_page_layout());
        let id = pages
            .edit("Add", |edit| {
                let id = edit.new_id();
                let mut shape = rectangle(id, 40.0);
                shape.anchor = Anchor::Page(0);
                edit.add_object(shape)?;
                Ok(id)
            })
            .unwrap();
        let source = pages.document().objects().get(id).unwrap().clone();
        for (mut editor, surface) in each_surface() {
            let pasted = editor
                .edit("Paste", |edit| {
                    edit.paste_objects_on(surface, std::slice::from_ref(&source))
                })
                .unwrap();
            let document = editor.document();
            let copy = document.objects().get(pasted[0]).unwrap();
            assert_eq!(copy.anchor, document.surface_anchor(surface).unwrap());
            assert_eq!(
                Object {
                    id: source.id,
                    anchor: source.anchor,
                    origin: source.origin,
                    ..copy.clone()
                },
                source
            );
        }
    }

    #[test]
    fn b166_ac17_an_unknown_sheet_or_a_wrong_anchor_changes_nothing() {
        let mut editor = spreadsheet();
        let before = editor.document().clone();
        let nobody = NodeId::new(u64::MAX - 1).unwrap();
        let sheet = Sheet {
            id: nobody,
            name: "X".into(),
        };
        let mut on_page = rectangle(nobody, 0.0);
        on_page.anchor = Anchor::Page(0);
        let mut on_nothing = rectangle(nobody, 0.0);
        on_nothing.anchor = Anchor::Sheet(nobody);
        for op in [
            Op::RemoveSheet { sheet: nobody },
            Op::ReplaceSheet {
                sheet: sheet.clone(),
            },
            Op::MoveSheet {
                sheet: nobody,
                to: 0,
            },
            Op::InsertSheet { index: 7, sheet },
            Op::InsertObject {
                index: 0,
                object: on_page,
            },
            Op::InsertObject {
                index: 0,
                object: on_nothing.clone(),
            },
        ] {
            assert!(editor.edit("Wrong", |edit| edit.apply(op)).is_err());
            assert_eq!(editor.document(), &before);
        }
        for result in [
            editor.edit("Wrong", |edit| edit.rename_sheet(nobody, "Y")),
            editor.edit("Wrong", |edit| edit.delete_sheet(nobody)),
            editor.edit("Wrong", |edit| edit.move_sheet(nobody, 0)),
            editor.edit("Wrong", |edit| edit.duplicate_sheet(nobody, "c").map(drop)),
        ] {
            assert_eq!(result, Err(ModelError::UnknownSheet(nobody)));
            assert_eq!(editor.document(), &before);
        }
        let mut pages = Editor::new(Document::new_page_layout());
        let result = pages.edit("Wrong", |edit| edit.add_object(on_nothing));
        assert_eq!(result, Err(ModelError::WrongAnchor(nobody)));
    }

    fn table_names(editor: &Editor, sheet: NodeId) -> Vec<String> {
        let document = editor.document();
        document
            .sheet_objects(sheet)
            .iter()
            .map(|o| object_name(o).to_owned())
            .collect()
    }

    #[test]
    fn ntab_01_the_blank_template_has_a_sheet_with_a_table() {
        let editor = spreadsheet();
        assert_eq!(names(&editor), ["Planilha 1"]);
        assert_eq!(table_names(&editor, first_sheet(&editor)), ["Tabela 1"]);
    }

    #[test]
    fn ntab_02_a_new_sheet_takes_the_first_free_number_and_a_table() {
        let mut editor = spreadsheet();
        let first = first_sheet(&editor);
        editor
            .edit("Add", |edit| {
                edit.add_sheet(None, "Planilha", "Tabela")?;
                edit.rename_sheet(first, "Resumo")?;
                // Planilha 1 is free again, and the sheet goes after the
                // one it is added after.
                edit.add_sheet(Some(first), "Planilha", "Tabela")
            })
            .unwrap();
        assert_eq!(names(&editor), ["Resumo", "Planilha 1", "Planilha 2"]);
        let second = editor.document().sheets().unwrap()[1].id;
        assert_eq!(table_names(&editor, second), ["Tabela 1"]);
    }

    #[test]
    fn ntab_02_a_copy_holds_what_the_sheet_holds_and_names_itself() {
        let mut editor = spreadsheet();
        let first = first_sheet(&editor);
        editor
            .edit("Copy", |edit| {
                edit.rename_sheet(first, "Despesas")?;
                edit.duplicate_sheet(first, "(cópia)")?;
                edit.duplicate_sheet(first, "(cópia)")
            })
            .unwrap();
        assert_eq!(
            names(&editor),
            ["Despesas", "Despesas (cópia) 2", "Despesas (cópia)"]
        );
        let copy = editor.document().sheets().unwrap()[1].id;
        assert_eq!(table_names(&editor, copy), ["Tabela 1"]);
    }

    #[test]
    fn ntab_03_items_move_in_the_list_only() {
        let mut editor = spreadsheet();
        let sheet = first_sheet(&editor);
        let taxes = editor
            .edit("Insert", |edit| {
                let id = edit.insert_table(sheet, "Tabela", 10, 5)?;
                edit.rename_table(id, "Taxas")?;
                Ok(id)
            })
            .unwrap();
        let frames: Vec<Frame> = editor
            .document()
            .sheet_objects(sheet)
            .iter()
            .map(|o| o.frame)
            .collect();
        editor
            .edit("Move", |edit| edit.move_in_sheet(taxes, 0))
            .unwrap();
        assert_eq!(table_names(&editor, sheet), ["Taxas", "Tabela 1"]);
        let objects = editor.document().sheet_objects(sheet);
        assert_eq!((objects[0].frame, objects[1].frame), (frames[1], frames[0]));
        editor
            .edit("Move", |edit| edit.move_in_sheet(taxes, 1))
            .unwrap();
        assert_eq!(table_names(&editor, sheet), ["Tabela 1", "Taxas"]);
    }

    #[test]
    fn ntab_03_an_item_moves_to_another_sheet_with_a_free_name() {
        let mut editor = spreadsheet();
        let first = first_sheet(&editor);
        let table = editor.document().sheet_objects(first)[0].clone();
        let second = editor
            .edit("Add", |edit| edit.add_sheet(None, "Planilha", "Tabela"))
            .unwrap();
        editor
            .edit("Move", |edit| edit.move_to_sheet(table.id, second))
            .unwrap();
        assert!(editor.document().sheet_objects(first).is_empty());
        assert_eq!(table_names(&editor, second), ["Tabela 1", "Tabela 1 2"]);
        let moved = editor.document().objects().get(table.id).unwrap();
        assert_eq!(moved.frame, table.frame);
    }

    #[test]
    fn ntab_09_a_copy_of_a_table_takes_a_free_name() {
        let mut editor = spreadsheet();
        let sheet = first_sheet(&editor);
        let table = editor.document().sheet_objects(sheet)[0].id;
        let offset = crate::Length::from_pt(20.0);
        editor
            .edit("Duplicate", |edit| {
                edit.duplicate_objects(&[table], offset, offset)
            })
            .unwrap();
        assert_eq!(table_names(&editor, sheet), ["Tabela 1", "Tabela 1 2"]);
    }

    #[test]
    fn t051_a_new_sheet_has_a_new_table() {
        let mut editor = spreadsheet();
        let sheet = editor
            .edit("Add", |edit| edit.add_sheet(None, "Planilha", "Tabela"))
            .unwrap();
        let objects = editor.document().sheet_objects(sheet);
        let ObjectKind::Table(table) = &objects[0].kind else {
            panic!("a table");
        };
        assert_eq!((table.rows(), table.cols()), NEW_TABLE);
        assert_eq!((table.header_rows(), table.header_cols()), (1, 1));
    }

    #[test]
    fn ntab_05_a_new_table_goes_under_what_is_on_the_sheet() {
        let mut editor = spreadsheet();
        let sheet = first_sheet(&editor);
        let id = editor
            .edit("Insert", |edit| edit.insert_table(sheet, "Tabela", 10, 5))
            .unwrap();
        let object = editor.document().objects().get(id).unwrap();
        assert_eq!(object_name(object), "Tabela 2");
        assert_eq!(
            object.frame,
            Frame::from_pt(
                36.0,
                36.0 + 22.0 * ROW_HEIGHT + NEW_TABLE_GAP,
                5.0 * COLUMN_WIDTH,
                10.0 * ROW_HEIGHT
            )
        );
    }

    #[test]
    fn ntab_06_an_outline_fits_its_headers_and_footers() {
        let grid = Outline {
            rows: 3,
            columns: 2,
            header_rows: 5,
            header_columns: 5,
            footer_rows: 5,
        }
        .fitted();
        assert_eq!((grid.header_rows, grid.footer_rows), (2, 0));
        assert_eq!(grid.header_columns, 1);
        let mut table = crate::Table::new(10, 5);
        Outline {
            rows: 0,
            columns: 0,
            header_rows: 1,
            header_columns: 1,
            footer_rows: 0,
        }
        .apply_to(&mut table)
        .unwrap();
        assert_eq!((table.rows(), table.cols()), (1, 1));
        assert_eq!((table.header_rows(), table.header_cols()), (0, 0));
    }

    #[test]
    fn ntab_09_table_names_are_unique_on_a_sheet() {
        let mut editor = spreadsheet();
        let sheet = first_sheet(&editor);
        let second = editor
            .edit("Insert", |edit| edit.insert_table(sheet, "Tabela", 10, 5))
            .unwrap();
        assert_eq!(
            editor.edit("Rename", |edit| edit.rename_table(second, "tabela 1")),
            Err(ModelError::NameTaken("tabela 1".into()))
        );
        editor
            .edit("Rename", |edit| edit.rename_table(second, " Taxas "))
            .unwrap();
        let object = editor.document().objects().get(second).unwrap();
        let ObjectKind::Table(table) = &object.kind else {
            panic!("a table");
        };
        assert_eq!(table.name, "Taxas");
    }

    #[test]
    fn ntab_06_a_table_keeps_its_footer_as_its_rows_change() {
        let mut table = crate::Table::new(10, 5);
        let outline = |rows| Outline {
            rows,
            columns: 2,
            header_rows: 1,
            header_columns: 1,
            footer_rows: 1,
        };
        let locale = desk_table::Locale::en_us();
        outline(5).apply_to(&mut table).unwrap();
        table.type_text(4, 0, "Total", &locale);
        for rows in [8, 3] {
            outline(rows).apply_to(&mut table).unwrap();
            let last = table.source_text(rows - 1, 0, &locale);
            assert_eq!((last.as_str(), table.footer_rows()), ("Total", 1));
        }
    }

    #[test]
    fn b167_ac13_each_edit_of_tables_and_its_undo_give_back_the_document() {
        let mut editor = spreadsheet();
        let first = first_sheet(&editor);
        let table = editor.document().sheet_objects(first)[0].id;
        let second = editor
            .edit("Add Sheet", |edit| {
                edit.add_sheet(None, "Planilha", "Tabela")
            })
            .unwrap();
        type Action = Box<dyn Fn(&mut Edit) -> Result<(), ModelError>>;
        let outline = Outline {
            rows: 4,
            columns: 3,
            header_rows: 1,
            header_columns: 0,
            footer_rows: 1,
        };
        let actions: Vec<(&str, Action)> = vec![
            (
                "Add Sheet",
                Box::new(move |e| e.add_sheet(Some(first), "Planilha", "Tabela").map(drop)),
            ),
            (
                "Duplicate Sheet",
                Box::new(move |e| e.duplicate_sheet(first, "(cópia)").map(drop)),
            ),
            ("Delete Sheet", Box::new(move |e| e.delete_sheet(second))),
            (
                "Rename Sheet",
                Box::new(move |e| e.rename_sheet(first, "Resumo")),
            ),
            ("Move Sheet", Box::new(move |e| e.move_sheet(first, 1))),
            (
                "Insert Table",
                Box::new(move |e| e.insert_table(first, "Tabela", 10, 5).map(drop)),
            ),
            (
                "Change Table",
                Box::new(move |e| {
                    let fail = |_| ModelError::NotATable(table);
                    e.change_table(table, |table| outline.apply_to(table).map_err(fail))
                }),
            ),
            (
                "Rename Table",
                Box::new(move |e| e.rename_table(table, "Taxas")),
            ),
            ("Move", Box::new(move |e| e.move_to_sheet(table, second))),
            ("Delete", Box::new(move |e| e.remove_object(table))),
        ];
        for (name, action) in actions {
            let before = editor.document().clone();
            editor.edit(name, |edit| action(edit)).unwrap();
            assert_ne!(editor.document(), &before, "{name} changes the document");
            assert_eq!(editor.undo_name(), Some(name));
            editor.undo().unwrap();
            assert_eq!(editor.document(), &before, "{name} is undone");
        }
    }

    #[test]
    fn b167_ac15_an_action_holds_what_changed() {
        let mut document = Document::new_spreadsheet("Planilha", "Tabela");
        let sheet = document.sheets().unwrap()[0].id;
        let (_, transaction) = document
            .transact("Rename Sheet", |edit| edit.rename_sheet(sheet, "Resumo"))
            .unwrap();
        assert_eq!(
            transaction.ops(),
            [Op::ReplaceSheet {
                sheet: Sheet {
                    id: sheet,
                    name: "Resumo".into(),
                },
            }]
        );
    }

    #[test]
    fn b167_ac16_a_refused_edit_enters_no_history() {
        let mut editor = spreadsheet();
        let first = first_sheet(&editor);
        let second = editor
            .edit("Add", |edit| edit.add_sheet(None, "Planilha", "Tabela"))
            .unwrap();
        editor
            .edit("Delete", |edit| edit.delete_sheet(second))
            .unwrap();
        let depth = editor.undo_depth();
        let before = editor.document().clone();
        for result in [
            editor.edit("Rename", |edit| edit.rename_sheet(first, "   ")),
            editor.edit("Delete", |edit| edit.delete_sheet(first)),
        ] {
            assert!(result.is_err());
        }
        editor
            .edit("Add", |edit| edit.add_sheet(None, "Planilha", "Tabela"))
            .unwrap();
        let third = editor.document().sheets().unwrap()[1].id;
        assert!(
            editor
                .edit("Rename", |edit| edit.rename_sheet(third, "planilha 1"))
                .is_err()
        );
        editor.undo().unwrap();
        assert_eq!(editor.undo_depth(), depth);
        assert_eq!(editor.document(), &before);
    }

    /// A change that the property test makes, by numbers it draws.
    fn act(edit: &mut Edit, surface: Surface, what: u8, n: usize) -> Result<(), ModelError> {
        let objects: Vec<NodeId> = edit
            .document()
            .surface_objects(surface)?
            .iter()
            .map(|o| o.id)
            .collect();
        let pick = (!objects.is_empty()).then(|| objects[n % objects.len()]);
        match (what % 4, pick) {
            (1, Some(id)) => edit.remove_object(id),
            (2, Some(id)) => {
                let mut object = edit.document().objects().get(id).cloned();
                if let Some(object) = &mut object {
                    object.frame.y = Length::from_pt(n as f64);
                }
                object.map_or(Ok(()), |o| edit.replace_object(o))
            }
            (3, Some(id)) => edit.layer_objects(&[id], |_| true, crate::Layer::Back),
            _ => {
                let id = edit.new_id();
                let mut shape = rectangle(id, n as f64);
                shape.anchor = edit.document().surface_anchor(surface)?;
                edit.add_object(shape)
            }
        }
    }

    proptest! {
        #[test]
        fn b166_ac8_ac9_a_run_of_changes_undone_gives_back_the_document(
            steps in proptest::collection::vec((any::<u8>(), 0usize..50), 1..25),
        ) {
            for (mut editor, surface) in each_surface() {
                let before = editor.document().clone();
                let mut done = 0;
                for (i, &(what, n)) in steps.iter().enumerate() {
                    editor.edit(format!("Step {i}"), |edit| act(edit, surface, what, n)).unwrap();
                    done += 1;
                }
                for _ in 0..done {
                    let _ = editor.undo();
                }
                prop_assert_eq!(editor.document(), &before);
            }
        }
    }
}

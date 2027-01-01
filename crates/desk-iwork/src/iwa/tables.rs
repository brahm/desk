// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: MPL-2.0

//! The tables of a document of the current Pages.
//!
//! A table (type 6000) has its placement (field 1) and its model (2, of
//! type 6001): the number of rows (6) and columns (7), the name (8), the
//! header rows (9), header columns (10) and footer rows (11), and its
//! cells (4). The cells give the heights of the rows and the widths of
//! the columns (1 → 2, and 2, each of type 6006: the index, 1, and the
//! size, 2, of each line), the lists of the texts (4, plain, and 17,
//! with their paragraphs, of type 6005), and the tiles of the rows (3:
//! the tile, 1, and its object, 2, of type 6002, with the row it starts
//! at, 9). A row of a tile (field 5) has its index (1) and, for each
//! column, a record of its cell (6, with the place of each record, 7, in
//! units of 4 bytes when 8 says so; or 3 and 4 in the older form). The
//! field numbers and records are those that the import filter of
//! LibreOffice reads (D-011).
//!
//! The look of a table comes from its table style (3, of type 6003: the
//! rows alternate, 11 → 1, with the fill of 11 → 2), the cell styles of
//! its parts (18 the body, 19 the header rows, 20 the header columns, 21
//! the footer rows, of type 6004: the fill, 11 → 1, where the text sits
//! down, 8, and the space around it, 9) and their paragraph styles (24 to
//! 27, in the same order), the styles of its cells (the list 5 of its
//! cells, of type 4, each style in field 4), and its lines (49, of type
//! 6305: those on the left of the columns, 4, on their right, 5, above
//! the rows, 6, and below them, 7, each a line of type 6306 at a column or
//! row, 1, with its segments, 2: where each starts, 1, how far it goes,
//! 2, and its stroke, 3).

use std::collections::HashMap;
use std::rc::Rc;

use super::text::Reader;
use crate::iwa::proto::Message;
use crate::sf::{Stroke, StrokePattern, Value};
use crate::tables::{CellContent, CellLook, Table, TableCell};

/// The types of the objects of tables.
pub mod table {
    /// The model of a table.
    pub const MODEL: u32 = 6001;
    /// The cells of some rows.
    pub const TILE: u32 = 6002;
    /// A list of what the cells hold.
    pub const LIST: u32 = 6005;
    /// The sizes of the rows or the columns.
    pub const LINES: u32 = 6006;
    /// A table style.
    pub const TABLE_STYLE: u32 = 6003;
    /// A cell style.
    pub const CELL_STYLE: u32 = 6004;
    /// The lines of a table.
    pub const GRID_LINES: u32 = 6305;
    /// A line of a table, at one column or row.
    pub const GRID_LINE: u32 = 6306;
}

/// How many parents of a style are followed.
const MAX_PARENTS: usize = 16;

/// How many cells the lines of a table are set on, at most, for each
/// cell of the table: each cell has four sides, set once from each side.
const LINE_WORK: usize = 8;

/// The most rows or columns a table is read with.
const MAX_LINES: u64 = 10_000;

/// The most cells a table is read with.
const MAX_GRID: u64 = 100_000;

/// The most bytes of text the cells of all the tables of a document hold.
pub(super) const MAX_CELL_TEXT: usize = 64 << 20;

/// The most merged cells a table is read with.
const MAX_MERGES: usize = 10_000;

/// The height of a row and the width of a column that the table does not
/// give, in points.
const ROW: f64 = 20.0;
const COLUMN: f64 = 98.0;

/// Seconds from 1 January 2001, from which the cells count dates, to the
/// days from 30 December 1899, from which tables count them.
const DAYS_TO_2001: f64 = 36_892.0;

/// What a list holds: its entries by index.
pub(super) type List<'a> = HashMap<u32, Entry<'a>>;

/// The cell style and the paragraph style that a cell names.
type Styles = (Option<u64>, Option<u64>);

/// The styles a look is read from: those that a cell names, and those
/// of its part of the table.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
struct Looks {
    cell: Option<u64>,
    paragraph: Option<u64>,
    part_cell: Option<u64>,
    part_paragraph: Option<u64>,
}

/// An entry of a list.
pub(super) enum Entry<'a> {
    Text(String),
    Ref(u64),
    Formula(Message<'a>),
}

/// The record of a cell.
#[derive(Debug, Default, PartialEq)]
struct Record {
    number: Option<f64>,
    date: Option<f64>,
    duration: bool,
    text: Option<u32>,
    rich: Option<u32>,
    formula: Option<u32>,
    style: Option<u32>,
    paragraph: Option<u32>,
}

/// A little-endian number of `N` bytes at `at`.
fn le<const N: usize>(data: &[u8], at: usize) -> Option<[u8; N]> {
    data.get(at..at.checked_add(N)?)?.try_into().ok()
}

fn u16_at(data: &[u8], at: usize) -> Option<u16> {
    le(data, at).map(u16::from_le_bytes)
}

fn u32_at(data: &[u8], at: usize) -> Option<u32> {
    le(data, at).map(u32::from_le_bytes)
}

fn f64_at(data: &[u8], at: usize) -> Option<f64> {
    le(data, at)
        .map(f64::from_le_bytes)
        .filter(|v| v.is_finite())
}

/// A decimal of 128 bits: a significand of 113 bits, an exponent of 10
/// and a sign.
fn decimal(data: &[u8], at: usize) -> Option<f64> {
    let mut significand = 0.0f64;
    let mut scale = 1.0f64;
    for i in 0..7 {
        significand += scale * f64::from(u16_at(data, at + 2 * i)?);
        scale *= 65_536.0;
    }
    let mut exponent = u16_at(data, at + 14)?;
    if exponent & 1 != 0 {
        significand += scale;
        exponent &= 0xfffe;
    }
    let negative = exponent & 0x8000 != 0;
    let exponent = (i32::from(exponent & 0x7fff) - 12_352) / 2;
    let value = significand * 10f64.powi(exponent);
    let value = if negative { -value } else { value };
    value.is_finite().then_some(value)
}

/// The record of a cell, in the current form (`new`) or the older one.
fn record(data: &[u8], new: bool) -> Option<Record> {
    let kind = *data.get(1)?;
    let mut record = Record {
        duration: kind == 7,
        ..Record::default()
    };
    // Reads the fields in order while there are bytes; a short record
    // keeps what it has.
    let mut at;
    if new {
        let flags = u32_at(data, 8)?;
        at = 12;
        let mut take = |len: usize, flag: u32| -> Option<usize> {
            (flags & flag != 0).then(|| {
                let here = at;
                at += len;
                here
            })
        };
        if let Some(here) = take(16, 1) {
            record.number = decimal(data, here);
        }
        if let Some(here) = take(8, 2) {
            record.number = f64_at(data, here);
        }
        if let Some(here) = take(8, 4) {
            record.date = f64_at(data, here);
        }
        if let Some(here) = take(4, 8) {
            record.text = u32_at(data, here);
        }
        if let Some(here) = take(4, 0x10) {
            record.rich = u32_at(data, here);
        }
        if let Some(here) = take(4, 0x20) {
            record.style = u32_at(data, here);
        }
        if let Some(here) = take(4, 0x40) {
            record.paragraph = u32_at(data, here);
        }
        // Its conditions, then the formula.
        for flag in [0x80, 0x100] {
            if flags & flag != 0 {
                at += 4;
            }
        }
        if flags & 0x200 != 0 {
            record.formula = u32_at(data, at);
        }
        if flags & 0x1000 != 0 {
            // The type of the result: 4 a length of time.
            let mut skip = 0;
            for flag in [0x200, 0x400, 0x800] {
                if flags & flag != 0 {
                    skip += 4;
                }
            }
            if let Some(kind) = u32_at(data, at + skip) {
                record.duration = kind == 4;
            }
        }
    } else {
        let flags = u16_at(data, 4)?;
        at = 12;
        if flags & 0x2 != 0 {
            record.style = u32_at(data, at);
            at += 4;
        }
        if flags & 0x80 != 0 {
            record.paragraph = u32_at(data, at);
            at += 4;
        }
        for flag in [0x800, 0x400, 0x4] {
            if flags & flag != 0 {
                at += 4;
            }
        }
        if flags & 0x8 != 0 {
            record.formula = u32_at(data, at);
            at += 4;
        }
        if flags & 0x1000 != 0 {
            at += 4;
        }
        if flags & 0x10 != 0 {
            record.text = u32_at(data, at);
            at += 4;
        }
        if flags & 0x20 != 0 {
            record.number = f64_at(data, at);
            at += 8;
        }
        if flags & 0x40 != 0 {
            record.date = f64_at(data, at);
            at += 8;
        }
        if flags & 0x200 != 0 {
            record.rich = u32_at(data, at);
        }
    }
    Some(record)
}

/// Where each record of a row starts, by column: units of 2 bytes, each
/// a place in the data or 0xffff for an empty cell.
fn offsets(offsets: &[u8], length: usize, factor: usize, cols: u32) -> Vec<(u32, usize)> {
    let (units, _) = offsets.as_chunks::<2>();
    units
        .iter()
        .take(cols as usize)
        .enumerate()
        .filter_map(|(column, unit)| {
            let unit = u16::from_le_bytes(*unit);
            if unit == 0xffff {
                return None;
            }
            let at = usize::from(unit) * factor;
            let column = u32::try_from(column).ok()?;
            (at + 4 < length).then_some((column, at))
        })
        .collect()
}

impl<'a> Reader<'a> {
    /// A list of what the cells hold.
    fn list(&mut self, id: Option<u64>) -> Rc<List<'a>> {
        let Some(id) = id else {
            return Rc::default();
        };
        // Many tables may name one list: it is read once (S-022).
        if let Some(list) = self.lists.get(&id) {
            return Rc::clone(list);
        }
        let list = Rc::new(self.read_list(id));
        self.lists.insert(id, Rc::clone(&list));
        list
    }

    /// The entries of a list of a table.
    fn read_list(&self, id: u64) -> List<'a> {
        let mut list = List::new();
        let archive: &'a crate::iwa::archive::Archive = self.archive;
        let Some(message) = archive.get_of(id, table::LIST) else {
            return list;
        };
        let kind = message.uint(1);
        for entry in message.messages(3) {
            let Some(index) = entry.uint(1).and_then(|i| u32::try_from(i).ok()) else {
                continue;
            };
            let value = match kind {
                Some(1) => entry.string(3).map(|s| Entry::Text(s.to_owned())),
                Some(8) => entry.reference(9).map(Entry::Ref),
                Some(3 | 5) => entry.message(5).map(Entry::Formula),
                Some(4) => entry.reference(4).or_else(|| entry.uint(4)).map(Entry::Ref),
                _ => None,
            };
            if let Some(value) = value {
                list.insert(index, value);
            }
        }
        list
    }

    /// The sizes of the lines of a table, from their object.
    fn sizes(&self, id: Option<u64>, count: u32, default: f64) -> Vec<f64> {
        let mut sizes = vec![default; count as usize];
        if let Some(lines) = id.and_then(|id| self.archive.get_of(id, table::LINES)) {
            for line in lines.messages(2) {
                let size = line
                    .float(2)
                    .map(f64::from)
                    .filter(|s| s.is_finite() && *s > 0.0);
                if let (Some(index), Some(size)) = (line.uint(1), size)
                    && let Some(slot) = usize::try_from(index).ok().and_then(|i| sizes.get_mut(i))
                {
                    *slot = size;
                }
            }
        }
        sizes
    }

    /// The table of an object of type 6000.
    pub(super) fn table(&mut self, info: Message<'_>) -> Option<Table> {
        let id = info.reference(2)?;
        // A table placed again costs what it took the first time, and
        // is not read again (S-022).
        if let Some(&(_, cells, text)) = self.tables.get(&id) {
            let taken = self.cells.saturating_add(cells);
            if taken > crate::sf::MAX_DOCUMENT_CELLS {
                self.skip("tabular-info");
                return None;
            }
            if text > 0 && !self.charge_text(text) {
                return None;
            }
            self.cells = taken;
            return self.tables.get(&id).map(|(table, _, _)| table.clone());
        }
        let (cells, text) = (self.cells, self.cell_text);
        let table = self.read_table(id)?;
        let taken = (self.cells - cells, text - self.cell_text);
        self.tables.insert(id, (table.clone(), taken.0, taken.1));
        Some(table)
    }

    /// The table of a model, read.
    fn read_table(&mut self, id: u64) -> Option<Table> {
        let model = self.archive.get_of(id, table::MODEL)?;
        let rows = model.uint(6)?;
        let cols = model.uint(7)?;
        if rows == 0
            || cols == 0
            || rows > MAX_LINES
            || cols > MAX_LINES
            || rows.saturating_mul(cols) > MAX_GRID
        {
            return None;
        }
        // The cells of all the tables of the document are counted
        // together, as the reader of Pages '09 counts them (S-022).
        let taken = self.cells.saturating_add((rows * cols) as usize);
        if taken > crate::sf::MAX_DOCUMENT_CELLS {
            self.skip("tabular-info");
            return None;
        }
        self.cells = taken;
        let (rows, cols) = (rows as u32, cols as u32);
        let count = |n| {
            model
                .uint(n)
                .and_then(|v| u32::try_from(v).ok())
                .unwrap_or(0)
        };
        let mut table = Table {
            name: model.string(8).unwrap_or_default().to_owned(),
            header_rows: count(9).min(rows),
            header_cols: count(10).min(cols),
            footer_rows: count(11).min(rows),
            ..Table::default()
        };
        let grid = model.message(4).unwrap_or_default();
        table.heights = self.sizes(grid.message(1).and_then(|r| r.reference(2)), rows, ROW);
        table.widths = self.sizes(grid.reference(2), cols, COLUMN);
        let texts = self.list(grid.reference(4));
        let rich = self.list(grid.reference(17));
        let formulas_of = self.list(grid.reference(6));
        let styles = self.list(grid.reference(5));
        // The cell style and the paragraph style of each cell that names
        // them.
        let mut styled: HashMap<(u32, u32), Styles> = HashMap::new();
        // The row each tile starts at.
        let starts: HashMap<u64, u64> = grid
            .message(9)
            .map(|d| {
                d.messages(1)
                    .filter_map(|e| Some((e.uint(2)?, e.uint(1)?)))
                    .collect()
            })
            .unwrap_or_default();
        let storage = grid.message(3).unwrap_or_default();
        // The rows of a tile, when the table does not say where it starts.
        let tile_rows = storage.uint(2).filter(|n| *n > 0).unwrap_or(256);
        let mut tiles: Vec<(u64, u64)> = storage
            .messages(1)
            .filter_map(|e| Some((e.uint(1)?, e.reference(2)?)))
            .collect();
        // Each tile once.
        tiles.sort_unstable();
        tiles.dedup_by_key(|(number, _)| *number);
        // What each cell holds, and what a formula showed.
        let mut cells: HashMap<(u32, u32), (CellContent, CellContent)> = HashMap::new();
        let mut formulas = 0;
        for (number, id) in tiles {
            if self.budget == 0 {
                break;
            }
            self.budget -= 1;
            let Some(tile) = self.archive.get_of(id, table::TILE) else {
                continue;
            };
            let start = starts
                .get(&number)
                .copied()
                .unwrap_or_else(|| number.saturating_mul(tile_rows));
            for row in tile.messages(5) {
                let Some(r) = row
                    .uint(1)
                    .and_then(|r| r.checked_add(start))
                    .and_then(|r| u32::try_from(r).ok())
                    .filter(|r| *r < rows)
                else {
                    continue;
                };
                let (data, places, new, factor) = match (row.bytes(6), row.bytes(7)) {
                    (Some(d), Some(o)) => {
                        (d, o, true, if row.bool(8) == Some(true) { 4 } else { 1 })
                    }
                    _ => match (row.bytes(3), row.bytes(4)) {
                        (Some(d), Some(o)) => (d, o, false, 1),
                        _ => continue,
                    },
                };
                let records = offsets(places, data.len(), factor, cols);
                // Each record ends where the next one starts.
                let mut ends: Vec<usize> = records.iter().map(|(_, at)| *at).collect();
                ends.sort_unstable();
                ends.dedup();
                for (c, at) in &records {
                    if *c >= cols {
                        continue;
                    }
                    let next = ends.partition_point(|e| e <= at);
                    let end = ends.get(next).copied().unwrap_or(data.len());
                    let Some(record) = data.get(*at..end).and_then(|d| record(d, new)) else {
                        continue;
                    };
                    let style_of = |i: Option<u32>| match i.and_then(|i| styles.get(&i)) {
                        Some(Entry::Ref(id)) => Some(*id),
                        _ => None,
                    };
                    let ids = (style_of(record.style), style_of(record.paragraph));
                    if ids != (None, None) {
                        styled.insert((r, *c), ids);
                    }
                    // A formula that cannot be read keeps the value it
                    // showed.
                    let formula = record.formula.and_then(|i| match formulas_of.get(&i) {
                        Some(Entry::Formula(f)) => super::formulas::formula(*f, r, *c),
                        _ => None,
                    });
                    let shown = self.content(&record, &texts, &rich);
                    if let Some(formula) = formula {
                        let value = shown.unwrap_or_default();
                        cells.insert((r, *c), (CellContent::Formula(formula), value));
                        continue;
                    }
                    formulas += usize::from(record.formula.is_some());
                    if let Some(content) = shown {
                        cells.insert((r, *c), (content, CellContent::Empty));
                    }
                }
            }
        }
        for _ in 0..formulas {
            self.skip("formula");
        }
        let mut cells: Vec<TableCell> = cells
            .into_iter()
            .map(|((row, col), (content, value))| TableCell {
                row,
                col,
                content,
                value,
                rows: 1,
                cols: 1,
            })
            .collect();
        merge_cells(model, rows, cols, &mut cells);
        cells.sort_by_key(|c| (c.row, c.col));
        table.cells = cells;
        self.table_looks(model, &styled, &mut table);
        Some(table)
    }

    /// A style and its parents, its own first, when they are of `kind`.
    fn chain(&self, id: Option<u64>, kind: u32) -> Vec<Message<'a>> {
        let archive: &'a crate::iwa::archive::Archive = self.archive;
        let mut chain = Vec::new();
        let mut seen = Vec::new();
        let mut next = id;
        while let Some(id) = next {
            if chain.len() == MAX_PARENTS || seen.contains(&id) {
                break;
            }
            let Some(message) = archive.get_of(id, kind) else {
                break;
            };
            seen.push(id);
            chain.push(message);
            next = message.message(1).and_then(|info| info.reference(3));
        }
        chain
    }

    /// The look of a cell, from its cell style and its paragraph style,
    /// then those of its part of the table for what they leave out.
    fn cell_look(&self, ids: Looks) -> CellLook {
        let mut look = CellLook::default();
        let cells = [ids.cell, ids.part_cell]
            .into_iter()
            .flat_map(|id| self.chain(id, table::CELL_STYLE));
        // Each side of the padding from the first style that gives it.
        let mut sides: [Option<f64>; 4] = [None; 4];
        for style in cells {
            let Some(props) = style.message(11) else {
                continue;
            };
            if let Some(fill) = props.message(1) {
                // A fill that cannot be read leaves that of the parent.
                let fill = self.fill(fill);
                if fill != Value::Null {
                    look.cell.0.push(("fill".to_owned(), fill));
                }
            }
            // Wrap Text in Cell, which Pages 15.4 saves off as 0 (B-092).
            if let Some(wrap) = props.uint(3) {
                let value = Value::Number(if wrap == 0 { 0.0 } else { 1.0 });
                look.cell
                    .0
                    .push(("SFTCellTextWrapProperty".to_owned(), value));
            }
            if let Some(align) = props.uint(8).filter(|a| *a <= 2) {
                let value = Value::Number(align as f64);
                look.layout.0.push(("verticalAlignment".to_owned(), value));
            }
            if let Some(padding) = props.message(9) {
                for (n, side) in (1..).zip(sides.iter_mut()) {
                    if side.is_none() {
                        *side = padding
                            .float(n)
                            .map(f64::from)
                            .filter(|v| v.is_finite() && *v >= 0.0);
                    }
                }
            }
        }
        if sides.iter().any(Option::is_some) {
            let [left, top, right, bottom] = sides.map(|s| s.unwrap_or(0.0));
            let value = Value::Padding {
                left,
                top,
                right,
                bottom,
            };
            look.layout.0.push(("padding".to_owned(), value));
        }
        let paragraphs = [ids.paragraph, ids.part_paragraph]
            .into_iter()
            .flat_map(|id| self.chain(id, super::kind::PARAGRAPH_STYLE));
        for style in paragraphs {
            if let Some(character) = style.message(11) {
                super::text::character_properties(character, &mut look.text.0);
            }
            if let Some(paragraph) = style.message(12) {
                // A cell aligns its text naturally (4) by the kind of its
                // value.
                if paragraph.uint(1) == Some(4) {
                    look.text
                        .0
                        .push(("alignment".to_owned(), Value::Number(4.0)));
                }
                super::text::paragraph_properties(paragraph, &mut look.text.0);
            }
        }
        look
    }

    /// The looks of the cells of a table, of its parts and its lines.
    fn table_looks(
        &self,
        model: Message<'_>,
        styled: &HashMap<(u32, u32), Styles>,
        table: &mut Table,
    ) {
        let (rows, cols) = (table.rows(), table.cols());
        // Each set of styles is read once.
        let mut seen: HashMap<Looks, usize> = HashMap::new();
        let mut index_of = |ids: Looks, table: &mut Table| -> Option<usize> {
            if ids == Looks::default() {
                return None;
            }
            Some(*seen.entry(ids).or_insert_with(|| {
                table.looks.push(self.cell_look(ids));
                table.looks.len() - 1
            }))
        };
        // The header rows, the header columns, the footer rows and the
        // body.
        let parts = [(19, 25), (20, 26), (21, 27), (18, 24)]
            .map(|(cell, paragraph)| (model.reference(cell), model.reference(paragraph)));
        for (i, (cell, paragraph)) in parts.iter().enumerate() {
            let ids = Looks {
                cell: *cell,
                paragraph: *paragraph,
                ..Looks::default()
            };
            let look = index_of(ids, table);
            if let Some(part) = table.part_looks.get_mut(i) {
                *part = look;
            }
        }
        let header_rows = table.header_rows.min(rows);
        let header_cols = table.header_cols.min(cols);
        let footer_start = rows - table.footer_rows.min(rows - header_rows);
        let part_of = |r: u32, c: u32| -> usize {
            if r < header_rows {
                0
            } else if r >= footer_start {
                2
            } else if c < header_cols {
                1
            } else {
                3
            }
        };
        table.cell_looks = Vec::with_capacity((rows * cols) as usize);
        for r in 0..rows {
            for c in 0..cols {
                let part = parts.get(part_of(r, c)).copied().unwrap_or_default();
                let look = match styled.get(&(r, c)) {
                    // What the cell's styles leave out, its part gives.
                    Some((cell, paragraph)) => {
                        let ids = Looks {
                            cell: *cell,
                            paragraph: *paragraph,
                            part_cell: part.0,
                            part_paragraph: part.1,
                        };
                        index_of(ids, table)
                    }
                    None => table.part_looks.get(part_of(r, c)).copied().flatten(),
                };
                table.cell_looks.push(look);
            }
        }
        // The rows alternate when the table style says so.
        let table_styles = self.chain(model.reference(3), table::TABLE_STYLE);
        let props = || table_styles.iter().filter_map(|s| s.message(11));
        if props().find_map(|p| p.bool(1)) == Some(true) {
            table.banded =
                props()
                    .find_map(|p| p.message(2))
                    .and_then(|fill| match self.fill(fill) {
                        Value::Color(color) => Some(color),
                        _ => None,
                    });
        }
        // Reverse Table Direction (45), seen on the Mac (B-097).
        table.right_to_left = props().find_map(|p| p.uint(45)) == Some(1);
        self.grid_lines(model.reference(49), table);
    }

    /// The lines of a table, from its object of type 6305.
    fn grid_lines(&self, id: Option<u64>, table: &mut Table) {
        let Some(grid) = id.and_then(|id| self.archive.get_of(id, table::GRID_LINES)) else {
            return;
        };
        let (rows, cols) = (table.rows() as usize, table.cols() as usize);
        let mut h_lines: Vec<Option<Stroke>> = vec![None; (rows + 1) * cols];
        let mut v_lines: Vec<Option<Stroke>> = vec![None; rows * (cols + 1)];
        // Each line, segment and cell visited takes one step.
        let mut work = (rows * cols).saturating_mul(LINE_WORK).max(LINE_WORK);
        // Left of the columns and above the rows first; then right of
        // the columns and below the rows, where those leave no line.
        'sides: for (field, down, after) in [
            (4, true, false),
            (6, false, false),
            (5, true, true),
            (7, false, true),
        ] {
            let (along, across) = if down { (rows, cols) } else { (cols, rows) };
            for line_id in grid.messages(field).filter_map(|m| m.reference(1)) {
                if work == 0 {
                    break 'sides;
                }
                work -= 1;
                let Some(line) = self.archive.get_of(line_id, table::GRID_LINE) else {
                    continue;
                };
                let Some(at) = line
                    .uint(1)
                    .and_then(|a| usize::try_from(a).ok())
                    .and_then(|a| a.checked_add(usize::from(after)))
                    .filter(|a| *a <= across)
                else {
                    continue;
                };
                for segment in line.messages(2) {
                    if work == 0 {
                        break 'sides;
                    }
                    work -= 1;
                    let (Some(start), Some(length)) = (segment.uint(1), segment.uint(2)) else {
                        continue;
                    };
                    let stroke = match segment.message(3).map(super::looks::stroke) {
                        Some(Value::Stroke(stroke)) if stroke.width > 0.0 => stroke,
                        Some(Value::Stroke(stroke)) => Stroke {
                            pattern: StrokePattern::Empty,
                            ..stroke
                        },
                        _ => continue,
                    };
                    let start = usize::try_from(start).unwrap_or(usize::MAX).min(along);
                    let end = start
                        .saturating_add(usize::try_from(length).unwrap_or(usize::MAX))
                        .min(along);
                    for k in start..end {
                        if work == 0 {
                            break 'sides;
                        }
                        work -= 1;
                        let slot = if down {
                            v_lines.get_mut(k * (cols + 1) + at)
                        } else {
                            h_lines.get_mut(at * cols + k)
                        };
                        // A side that draws no line leaves the place to
                        // the other side.
                        let free = |s: &Option<Stroke>| {
                            s.as_ref().is_none_or(|s| s.pattern == StrokePattern::Empty)
                        };
                        if let Some(slot) = slot
                            && (!after || free(slot))
                        {
                            *slot = Some(stroke.clone());
                        }
                    }
                }
            }
        }
        table.h_lines = h_lines;
        table.v_lines = v_lines;
    }

    /// Charges `len` bytes of cell text against what the cells of the
    /// document may hold, since many cells may name one long text
    /// (S-021). The first refusal spends the rest of the budget, so
    /// the cells after it cost no work.
    fn charge_text(&mut self, len: usize) -> bool {
        match self.cell_text.checked_sub(len) {
            Some(left) if self.cell_text > 0 => {
                self.cell_text = left;
                true
            }
            _ => {
                self.cell_text = 0;
                self.skip("cell-text");
                false
            }
        }
    }

    /// What a cell holds, from its record.
    fn content(
        &mut self,
        record: &Record,
        texts: &List<'_>,
        rich: &List<'_>,
    ) -> Option<CellContent> {
        if let Some(Entry::Ref(text)) = record.rich.and_then(|i| rich.get(&i)) {
            if self.cell_text == 0 {
                self.skip("cell-text");
                return None;
            }
            let paragraphs = self.object_text(*text);
            let text: Vec<String> = paragraphs
                .iter()
                .map(|p| p.runs.iter().map(|r| r.text.as_str()).collect())
                .collect();
            let text = text.join("\n");
            return self
                .charge_text(text.len())
                .then_some(CellContent::Text(text));
        }
        if let Some(Entry::Text(text)) = record.text.and_then(|i| texts.get(&i)) {
            return self
                .charge_text(text.len())
                .then(|| CellContent::Text(text.clone()));
        }
        if let Some(date) = record.date {
            return Some(CellContent::Date(DAYS_TO_2001 + date / 86_400.0));
        }
        let number = record.number?;
        Some(if record.duration {
            CellContent::Duration(number / 86_400.0)
        } else {
            CellContent::Number(number)
        })
    }
}

/// The merged cells of a table (field 47 of its model, B-092), each a
/// formula of one range: a list (2) of entries (3) whose formula (2)
/// holds, in its tokens (1 → 1), a range of type 67 whose columns (40 →
/// 3) and rows (40 → 4) each say their first (1) and last (2), the last
/// the first when it says none. The cell at the top left of each takes
/// the rows and columns of its range; a range of one cell, or beyond the
/// table, is left out, and the table leaves out one that overlaps
/// another.
fn merge_cells(model: Message<'_>, rows: u32, cols: u32, cells: &mut Vec<TableCell>) {
    let Some(list) = model.message(47).and_then(|m| m.message(2)) else {
        return;
    };
    // Each merge finds its cell by its place, not by a walk of them all.
    let mut at: std::collections::HashMap<(u32, u32), usize> = cells
        .iter()
        .enumerate()
        .map(|(i, c)| ((c.row, c.col), i))
        .collect();
    for entry in list.messages(3).take(MAX_MERGES) {
        let Some(range) = entry
            .message(2)
            .and_then(|f| f.message(1))
            .and_then(|t| t.messages(1).find(|t| t.uint(1) == Some(67)))
            .and_then(|t| t.message(40))
        else {
            continue;
        };
        let span = |m: Option<Message<'_>>| -> Option<(u32, u32)> {
            let m = m.unwrap_or_default();
            let first = u32::try_from(m.uint(1).unwrap_or(0)).ok()?;
            let last = u32::try_from(m.uint(2).unwrap_or(u64::from(first))).ok()?;
            (last >= first).then_some((first, last))
        };
        let (Some((c0, c1)), Some((r0, r1))) = (span(range.message(3)), span(range.message(4)))
        else {
            continue;
        };
        if r1 >= rows || c1 >= cols || (r0, c0) == (r1, c1) {
            continue;
        }
        let (span_rows, span_cols) = (r1 - r0 + 1, c1 - c0 + 1);
        match at.get(&(r0, c0)) {
            Some(&i) => {
                if let Some(cell) = cells.get_mut(i) {
                    (cell.rows, cell.cols) = (span_rows, span_cols);
                }
            }
            None => {
                at.insert((r0, c0), cells.len());
                cells.push(TableCell {
                    row: r0,
                    col: c0,
                    content: CellContent::Empty,
                    value: CellContent::Empty,
                    rows: span_rows,
                    cols: span_cols,
                });
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn records_of_both_forms_are_read() {
        // The current form: a number as a decimal (flag 1) and a text
        // (flag 8).
        let mut new = vec![0, 2, 0, 0, 0, 0, 0, 0];
        new.extend(9u32.to_le_bytes());
        let mut significand = [0u8; 16];
        significand[0] = 42;
        // An exponent of 0.
        significand[14..16].copy_from_slice(&12_352u16.to_le_bytes());
        new.extend(significand);
        new.extend(7u32.to_le_bytes());
        let read = record(&new, true).unwrap();
        assert_eq!(read.number, Some(42.0));
        assert_eq!(read.text, Some(7));
        // The older form: a cell style (0x2), then a number (0x20).
        let mut old = vec![0, 2, 0, 0, 0x22, 0, 0, 0, 0, 0, 0, 0];
        old.extend(5u32.to_le_bytes());
        old.extend(1.5f64.to_le_bytes());
        assert_eq!(record(&old, false).unwrap().number, Some(1.5));
        // A short record is no panic.
        assert_eq!(record(&[0, 3], true), None);
        assert_eq!(record(&new[..14], true).unwrap().number, None);
    }

    #[test]
    fn a_negative_decimal_with_an_exponent() {
        let mut bytes = [0u8; 16];
        bytes[0] = 25;
        // 10^-1, negative.
        bytes[14..16].copy_from_slice(&(0x8000u16 | (12_352 - 2)).to_le_bytes());
        assert_eq!(decimal(&bytes, 0), Some(-2.5));
    }

    #[test]
    fn empty_cells_have_no_offset() {
        let places: Vec<u8> = [0u16, 0xffff, 16]
            .iter()
            .flat_map(|o| o.to_le_bytes())
            .collect();
        assert_eq!(offsets(&places, 40, 1, 3), [(0, 0), (2, 16)]);
        assert_eq!(offsets(&places, 40, 4, 3), [(0, 0)]);
        // An empty cell is empty however long the row is.
        assert_eq!(offsets(&places, 1 << 20, 4, 3), [(0, 0), (2, 64)]);
        assert_eq!(offsets(&places, 40, 1, 1), [(0, 0)]);
    }
}

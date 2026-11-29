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

use std::collections::HashMap;

use super::Reader;
use crate::iwa::proto::Message;
use crate::pages::{CellContent, Table, TableCell};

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
}

/// The most rows or columns a table is read with.
const MAX_LINES: u64 = 10_000;

/// The most cells a table is read with.
const MAX_GRID: u64 = 100_000;

/// The height of a row and the width of a column that the table does not
/// give, in points.
const ROW: f64 = 20.0;
const COLUMN: f64 = 98.0;

/// Seconds from 1 January 2001, from which the cells count dates, to the
/// days from 30 December 1899, from which tables count them.
const DAYS_TO_2001: f64 = 36_892.0;

/// What a list holds: its entries by index.
type List<'a> = HashMap<u32, Entry<'a>>;

/// An entry of a list.
enum Entry<'a> {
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
        // The cell style, its paragraph style and its conditions, then
        // the formula.
        for flag in [0x20, 0x40, 0x80, 0x100] {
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
        for flag in [0x2, 0x80, 0x800, 0x400, 0x4] {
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
    fn list(&self, id: Option<u64>) -> List<'a> {
        let mut list = List::new();
        let archive: &'a crate::iwa::archive::Archive = self.archive;
        let Some(message) = id.and_then(|id| archive.get_of(id, table::LIST)) else {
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
        let model = self.archive.get_of(info.reference(2)?, table::MODEL)?;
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
        cells.sort_by_key(|c| (c.row, c.col));
        table.cells = cells;
        Some(table)
    }

    /// What a cell holds, from its record.
    fn content(
        &mut self,
        record: &Record,
        texts: &List<'_>,
        rich: &List<'_>,
    ) -> Option<CellContent> {
        if let Some(Entry::Ref(text)) = record.rich.and_then(|i| rich.get(&i)) {
            let paragraphs = self.object_text(*text);
            let text: Vec<String> = paragraphs
                .iter()
                .map(|p| p.runs.iter().map(|r| r.text.as_str()).collect())
                .collect();
            return Some(CellContent::Text(text.join("\n")));
        }
        if let Some(Entry::Text(text)) = record.text.and_then(|i| texts.get(&i)) {
            return Some(CellContent::Text(text.clone()));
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

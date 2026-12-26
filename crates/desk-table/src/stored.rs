// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! A table as it is stored: its cells and its lines in one list each, by
//! rows, and not the rows that the tables of the history share.

use std::sync::Arc;

use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::cell::{Cell, CellText};
use crate::lines::{Border, Edge};
use crate::merges::Merges;
use crate::table::{Area, MAX_CELLS, MAX_HEADERS, Row, Table, TableOptions, TableStyle};

/// The table written, with what it holds borrowed.
#[derive(Serialize)]
#[serde(rename = "Table")]
struct Written<'a, T: CellText> {
    name: &'a str,
    widths: &'a [u32],
    heights: Vec<u32>,
    cells: Vec<&'a Cell<T>>,
    header_rows: u32,
    header_cols: u32,
    footer_rows: u32,
    merges: &'a [Area],
    /// The lines above each row and below the last, for each column; none
    /// when all are those of the look of the table.
    h_borders: Vec<StoredEdge>,
    /// The lines left of each column and right of the last, for each row.
    v_borders: Vec<StoredEdge>,
    style: &'a TableStyle,
    options: &'a TableOptions,
    lines_in_look: bool,
}

/// A side of a cell in the lists of lines: the line, null for none, and true
/// for that of the look of the table.
#[derive(Clone, Copy, Serialize, Deserialize)]
#[serde(untagged)]
enum StoredEdge {
    Look(bool),
    Own(Option<Border>),
}

impl From<StoredEdge> for Edge {
    fn from(stored: StoredEdge) -> Self {
        match stored {
            StoredEdge::Look(_) => Self::Look,
            StoredEdge::Own(border) => Self::Own(border),
        }
    }
}

/// The sides of the cells as they are stored.
fn stored<'a>(edges: impl Iterator<Item = &'a Edge>) -> Vec<StoredEdge> {
    let stored = |edge: &Edge| match *edge {
        Edge::Look => StoredEdge::Look(true),
        Edge::Own(border) => StoredEdge::Own(border),
    };
    let all: Vec<StoredEdge> = edges.map(stored).collect();
    match all.iter().all(|edge| matches!(edge, StoredEdge::Look(_))) {
        true => Vec::new(),
        false => all,
    }
}

/// The table read.
#[derive(Deserialize)]
#[serde(rename = "Table")]
struct Read<T: CellText> {
    name: String,
    widths: Vec<u32>,
    heights: Vec<u32>,
    cells: Vec<Cell<T>>,
    header_rows: u32,
    header_cols: u32,
    footer_rows: u32,
    merges: Vec<Area>,
    h_borders: Vec<StoredEdge>,
    v_borders: Vec<StoredEdge>,
    style: TableStyle,
    options: TableOptions,
    /// Whether the look of the table has lines. A file saved before it had
    /// says those of each cell alone.
    #[serde(default)]
    lines_in_look: bool,
}

impl<T: CellText + Serialize> Serialize for Table<T> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        Written {
            name: &self.name,
            widths: &self.widths,
            heights: self.rows.iter().map(|r| r.height).collect(),
            cells: self.rows.iter().flat_map(|r| &r.cells).collect(),
            header_rows: self.header_rows,
            header_cols: self.header_cols,
            footer_rows: self.footer_rows,
            merges: self.merges.areas(),
            h_borders: stored(self.rows.iter().flat_map(|r| &r.above).chain(&self.below)),
            v_borders: stored(self.rows.iter().flat_map(|r| &r.left)),
            style: &self.style,
            options: &self.options,
            lines_in_look: true,
        }
        .serialize(serializer)
    }
}

impl<'de, T: CellText + Deserialize<'de>> Deserialize<'de> for Table<T> {
    /// Refuses a table whose parts do not agree with its size, as a file
    /// may hold: as many cells and lines as rows and columns call for,
    /// headers and footers that fit, and merges inside it, none over
    /// another. Reading a cell of one would panic.
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        table_of(Read::deserialize(deserializer)?)
            .ok_or_else(|| serde::de::Error::custom("the parts of the table do not agree"))
    }
}

fn table_of<T: CellText>(read: Read<T>) -> Option<Table<T>> {
    let (rows, cols) = (read.heights.len(), read.widths.len());
    let fits = |n: usize| (1..=MAX_CELLS as usize).contains(&n);
    let (r, c) = (rows as u64, cols as u64);
    let inside = |m: &Area| {
        m.rows > 0
            && m.cols > 0
            && u64::from(m.row) + u64::from(m.rows) <= r
            && u64::from(m.col) + u64::from(m.cols) <= c
    };
    let lines = |of: &[StoredEdge], wanted: usize| of.is_empty() || of.len() == wanted;
    if !fits(rows)
        || !fits(cols)
        || read.cells.len() != rows * cols
        || !lines(&read.h_borders, (rows + 1) * cols)
        || !lines(&read.v_borders, rows * (cols + 1))
        || read.header_rows > MAX_HEADERS
        || read.header_cols > MAX_HEADERS
        || u64::from(read.header_rows) + u64::from(read.footer_rows) > r
        || u64::from(read.header_cols) > c
        || !read.merges.iter().all(inside)
    {
        return None;
    }
    let merges = Arc::new(Merges::new(&read.merges)?);
    let mut cells = read.cells.into_iter();
    let looks = std::iter::repeat(Edge::Look);
    let mut above = read
        .h_borders
        .into_iter()
        .map(Edge::from)
        .chain(looks.clone())
        .take((rows + 1) * cols);
    let mut left = read
        .v_borders
        .into_iter()
        .map(Edge::from)
        .chain(looks)
        .take(rows * (cols + 1));
    let rows = read
        .heights
        .into_iter()
        .map(|height| {
            Arc::new(Row {
                height,
                cells: cells.by_ref().take(cols).collect(),
                above: above.by_ref().take(cols).collect(),
                left: left.by_ref().take(cols + 1).collect(),
            })
        })
        .collect();
    let mut table = Table {
        name: read.name,
        widths: read.widths,
        rows,
        below: above.collect(),
        header_rows: read.header_rows,
        header_cols: read.header_cols,
        footer_rows: read.footer_rows,
        merges,
        style: read.style,
        follows: None,
        changes: crate::table::Changes::default(),
        options: read.options,
    };
    if !read.lines_in_look {
        table.settle_lines();
    }
    Some(table)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Locale;

    /// A table of 3 rows and 2 columns with a merge, as it is stored.
    fn stored() -> serde_json::Value {
        let mut table: Table<String> = Table::new(3, 2);
        table.type_text(1, 0, "Name", &Locale::en_us());
        table.set_height(2, 33_000);
        table.set_h_border(3, 1, None);
        table.set_v_border(0, 1, None);
        table
            .merge(Area::between((1, 1), (2, 1)), &Locale::en_us())
            .unwrap();
        let stored = serde_json::to_value(&table).unwrap();
        let read: Table<String> = serde_json::from_value(stored.clone()).unwrap();
        assert_eq!(read, table);
        stored
    }

    #[test]
    fn a_table_is_stored_in_flat_lists() {
        let stored = stored();
        assert_eq!(stored["cells"].as_array().unwrap().len(), 6);
        assert_eq!(stored["cells"][2]["content"]["Text"], "Name");
        assert_eq!(stored["heights"][2], 33_000);
        assert_eq!(stored["h_borders"].as_array().unwrap().len(), 8);
        assert!(stored["h_borders"][7].is_null());
        assert_eq!(stored["h_borders"][0], true);
        assert_eq!(stored["v_borders"].as_array().unwrap().len(), 9);
    }

    #[test]
    fn a_table_whose_parts_do_not_agree_is_refused() {
        let refused = |change: &dyn Fn(&mut serde_json::Value)| {
            let mut table = stored();
            change(&mut table);
            serde_json::from_value::<Table<String>>(table).is_err()
        };
        let pop = |t: &mut serde_json::Value, list: &str| {
            t[list].as_array_mut().unwrap().pop();
        };
        assert!(!refused(&|_| {}));
        assert!(refused(&|t| pop(t, "cells")));
        assert!(refused(&|t| pop(t, "h_borders")));
        assert!(refused(&|t| pop(t, "v_borders")));
        assert!(refused(&|t| t["footer_rows"] = 3.into()));
        assert!(refused(&|t| t["merges"][0]["row"] = 2.into()));
        // Two merges, one over the other.
        assert!(refused(&|t| {
            let first = t["merges"][0].clone();
            t["merges"].as_array_mut().unwrap().push(first);
        }));
    }
}

// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The table: its grid of cells, the sizes of its rows and columns, its
//! headers and footer, merged cells and borders.

use std::sync::Arc;

use desk_formula::{Axis, Formula, Reorder};

use crate::cell::{Cell, CellText, Content, Rgba};
use crate::fill::Fill;
use crate::lines::{Edge, Lines};
use crate::look::PartTexts;
use crate::merges::Merges;

/// The most header rows, header columns or footer rows a table has
/// (TAB-12).
pub const MAX_HEADERS: u32 = 5;

/// The most rows or columns a table has.
pub const MAX_CELLS: u32 = 65_535;

/// A rectangle of cells.
#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize,
)]
pub struct Area {
    /// The first row.
    pub row: u32,
    /// The first column.
    pub col: u32,
    /// How many rows.
    pub rows: u32,
    /// How many columns.
    pub cols: u32,
}

impl Area {
    /// One cell.
    pub const fn cell(row: u32, col: u32) -> Self {
        Self {
            row,
            col,
            rows: 1,
            cols: 1,
        }
    }

    /// The area between two cells, both included, in any order.
    pub fn between(a: (u32, u32), b: (u32, u32)) -> Self {
        Self {
            row: a.0.min(b.0),
            col: a.1.min(b.1),
            rows: a.0.abs_diff(b.0) + 1,
            cols: a.1.abs_diff(b.1) + 1,
        }
    }

    /// The row after the last.
    pub fn row_end(&self) -> u32 {
        self.row + self.rows
    }

    /// The column after the last.
    pub fn col_end(&self) -> u32 {
        self.col + self.cols
    }

    /// Whether a cell is in the area.
    pub fn contains(&self, row: u32, col: u32) -> bool {
        row >= self.row && row < self.row_end() && col >= self.col && col < self.col_end()
    }

    /// Whether two areas share a cell.
    pub fn overlaps(&self, other: &Self) -> bool {
        self.row < other.row_end()
            && other.row < self.row_end()
            && self.col < other.col_end()
            && other.col < self.col_end()
    }

    /// The smallest area holding both.
    pub fn union(&self, other: &Self) -> Self {
        let row = self.row.min(other.row);
        let col = self.col.min(other.col);
        Self {
            row,
            col,
            rows: self.row_end().max(other.row_end()) - row,
            cols: self.col_end().max(other.col_end()) - col,
        }
    }

    /// The parts of the area that are not in another: above it, below it, and
    /// at its sides.
    pub fn without(&self, other: &Self) -> Vec<Self> {
        if !self.overlaps(other) {
            return vec![*self];
        }
        let (top, bottom) = (self.row.max(other.row), self.row_end().min(other.row_end()));
        let between = |rows: (u32, u32), cols: (u32, u32)| Self {
            row: rows.0,
            col: cols.0,
            rows: rows.1.saturating_sub(rows.0),
            cols: cols.1.saturating_sub(cols.0),
        };
        let across = (self.col, self.col_end());
        let parts = [
            between((self.row, top), across),
            between((top, bottom), (self.col, other.col)),
            between((top, bottom), (other.col_end(), self.col_end())),
            between((bottom, self.row_end()), across),
        ];
        let some = parts.into_iter().filter(|a| a.rows > 0 && a.cols > 0);
        some.collect()
    }

    /// The cells, by rows.
    pub fn cells(&self) -> impl Iterator<Item = (u32, u32)> + '_ {
        (self.row..self.row_end())
            .flat_map(move |r| (self.col..self.col_end()).map(move |c| (r, c)))
    }
}

/// The part of the table a cell is in (TAB-12, TAB-23).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum Region {
    /// A header row, the corner included.
    HeaderRow,
    /// A header column, below the header rows.
    HeaderColumn,
    /// The body.
    Body,
    /// A footer row.
    Footer,
}

/// The look of the parts of a table (TAB-04, TAB-14).
#[derive(Clone, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct TableStyle {
    /// The fill of the header rows.
    pub header_row_fill: Option<Rgba>,
    /// The fill of the header columns.
    pub header_column_fill: Option<Rgba>,
    /// The fill of the footer rows.
    pub footer_fill: Option<Rgba>,
    /// The fill of the body.
    pub body_fill: Option<Rgba>,
    /// The color of every other body row, when rows alternate (TAB-14).
    pub alternating: Option<Rgba>,
    /// The font family of the cells.
    pub font: String,
    /// The size of the text, in thousandths of a point.
    pub font_size: u32,
    /// How the text of each part looks. A file saved before it was here has
    /// black text.
    #[serde(default)]
    pub texts: PartTexts,
    /// The room between the borders and the text, in thousandths of a
    /// point.
    pub padding: u32,
    /// The lines. A file saved before they were here has those of each cell,
    /// and [`Table::settle_lines`] finds these.
    #[serde(default)]
    pub lines: Lines,
}

impl TableStyle {
    /// Whether tables with the two looks are drawn the same: lines that do
    /// not show can be of other colors.
    pub fn looks_like(&self, other: &Self) -> bool {
        let lines = self.lines;
        let drawn = |of: &Self| of.lines.each().map(crate::lines::Line::drawn);
        let other_lines = Self {
            lines,
            ..other.clone()
        };
        drawn(self) == drawn(other) && *self == other_lines
    }
}

/// The most room between the borders of a cell and its text.
pub const MAX_INSET: u32 = 100_000;

impl Default for TableStyle {
    fn default() -> Self {
        Self {
            header_row_fill: Some(Rgba::rgb(0xd5, 0xdb, 0xe3)),
            header_column_fill: Some(Rgba::rgb(0xe6, 0xea, 0xef)),
            footer_fill: Some(Rgba::rgb(0xe6, 0xea, 0xef)),
            body_fill: Some(Rgba::WHITE),
            alternating: None,
            font: "Helvetica Neue".to_owned(),
            font_size: 10_000,
            texts: PartTexts::default(),
            padding: 4_000,
            lines: Lines::default(),
        }
    }
}

/// What Tab does in the last cell (TAB-08).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum LastCellTab {
    /// Adds a row. An older file says `AddRow` also when nobody chose it.
    #[serde(rename = "NewRow")]
    AddRow,
    /// Adds a column.
    AddColumn,
    /// Goes back to the first cell.
    Wrap,
}

/// Reads what Tab does in the last cell: nothing chosen when it is the
/// `AddRow` of an older file.
fn last_cell_tab<'de, D: serde::Deserializer<'de>>(
    from: D,
) -> Result<Option<LastCellTab>, D::Error> {
    #[derive(serde::Deserialize)]
    enum Kept {
        AddRow,
        NewRow,
        AddColumn,
        Wrap,
    }
    let kept: Option<Kept> = serde::Deserialize::deserialize(from)?;
    Ok(match kept {
        None | Some(Kept::AddRow) => None,
        Some(Kept::NewRow) => Some(LastCellTab::AddRow),
        Some(Kept::AddColumn) => Some(LastCellTab::AddColumn),
        Some(Kept::Wrap) => Some(LastCellTab::Wrap),
    })
}

/// The options of a table (TAB-08, TAB-12, TAB-17).
#[derive(Clone, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct TableOptions {
    /// Whether the name shows above the table.
    pub show_name: bool,
    /// Whether the name shows centered, as the title of a table of Pages
    /// 15, rather than at the left, as in Desk Tables (PXV-15).
    pub name_centered: bool,
    /// Whether a line goes around the name: Outline Table Title of Pages
    /// 15 (PXV-15).
    pub name_outline: bool,
    /// Whether the header rows repeat on each page, column or box that
    /// the table goes on to (TAB-12).
    pub repeat_headers: bool,
    /// Whether Return goes to the next cell, rather than to a new line
    /// in the cell (TAB-08). None goes on a sheet and not elsewhere, as
    /// Numbers, Pages and Keynote 16.0 do.
    pub return_moves: Option<bool>,
    /// What Tab does in the last cell of the table, or of a row for a new
    /// column (TAB-08). None adds a column on a sheet and a row elsewhere, as
    /// Numbers, Pages and Keynote 16.0 do.
    #[serde(deserialize_with = "last_cell_tab")]
    pub last_cell_tab: Option<LastCellTab>,
    /// Whether typing suggests values of the same column (TAB-17).
    pub autocomplete: bool,
    /// Whether the columns go from right to left: the first on the
    /// right, as Reverse Table Direction of Pages 15.4 orders them
    /// (W139).
    pub right_to_left: bool,
    /// Whether the rows keep the height given to them and cut the text that
    /// does not fit, rather than grow with it: Resize Rows to Fit Cell
    /// Contents turned off (PS-0522).
    pub fixed_rows: bool,
    /// Whether the header rows stay in sight while the sheet scrolls
    /// (NTAB-20).
    pub freeze_rows: bool,
    /// The same for the header columns.
    pub freeze_columns: bool,
}

impl Default for TableOptions {
    fn default() -> Self {
        Self {
            show_name: false,
            name_centered: false,
            name_outline: false,
            repeat_headers: true,
            return_moves: None,
            last_cell_tab: None,
            autocomplete: true,
            right_to_left: false,
            fixed_rows: false,
            freeze_rows: false,
            freeze_columns: false,
        }
    }
}

/// Why a change of a table was refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TableError {
    /// A row or column out of the table.
    OutOfRange,
    /// Merged cells must be a rectangle of cells of one region (TAB-23).
    MixedRegions,
    /// The change would leave a table with no row or no column, or with
    /// more headers than allowed.
    BadSize,
    /// The area cuts through merged cells.
    CutsMerge,
}

impl std::fmt::Display for TableError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::OutOfRange => "out of the table",
            Self::MixedRegions => "cells of different parts of the table",
            Self::BadSize => "bad size",
            Self::CutsMerge => "cuts through merged cells",
        })
    }
}

impl std::error::Error for TableError {}

/// A row of a table.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) struct Row<T: CellText> {
    /// The least height, in thousandths of a point; the row grows to fit
    /// its text.
    pub(crate) height: u32,
    /// The cells.
    pub(crate) cells: Vec<Cell<T>>,
    /// The side above each cell.
    pub(crate) above: Vec<Edge>,
    /// The side left of each cell, and right of the last.
    pub(crate) left: Vec<Edge>,
}

/// A table. A copy shares the rows with the table it copies until one of
/// the two changes them: the history of a document keeps a table for each
/// edit of its cells, and only the rows edited are more than one.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Table<T: CellText> {
    /// The name, as Table 1, which formulas of other tables use.
    pub name: String,
    /// The widths of the columns, in thousandths of a point.
    pub(crate) widths: Vec<u32>,
    /// The rows, each with a cell for each column.
    pub(crate) rows: Vec<Arc<Row<T>>>,
    /// The side below each cell of the last row.
    pub(crate) below: Vec<Edge>,
    pub(crate) header_rows: u32,
    pub(crate) header_cols: u32,
    pub(crate) footer_rows: u32,
    /// The merged cells.
    pub(crate) merges: Arc<Merges>,
    /// The look of its parts.
    pub style: TableStyle,
    /// The table style of the document that it follows, by the number that
    /// the app gives it. A file says its name.
    pub follows: Option<std::num::NonZeroU64>,
    /// The options.
    pub options: TableOptions,
    /// What became of its rows and columns, for the formulas of the other
    /// tables of its document.
    pub(crate) changes: Changes,
}

/// A change of where the cells of a table are, as the formulas that read it
/// follow it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LineChange {
    /// Some added before one, or, below 0, deleted from one on.
    Shift {
        /// Whether they are rows or columns.
        axis: Axis,
        /// The first of them.
        at: u32,
        /// How many.
        count: i64,
    },
    /// Some taken to another place.
    Reorder(Reorder),
    /// Some cells taken to others, the first of them to `to`.
    Cells {
        /// Where they were.
        area: Area,
        /// The row and the column.
        to: (u32, u32),
    },
}

impl LineChange {
    /// A formula of the table once the change is made.
    pub fn follow(&self, formula: &Formula) -> Formula {
        match *self {
            Self::Shift { axis, at, count } => formula.shifted(axis, at, count),
            Self::Reorder(order) => formula.reordered(order),
            Self::Cells { area, to } => {
                let place = |(row, col)| desk_formula::CellRef::new(col, row);
                formula.carried(
                    place((area.row, area.col)),
                    (area.rows, area.cols),
                    place(to),
                )
            }
        }
    }
}

/// The changes of where the cells of a table are since it was made or read.
/// They say how it became what it is, and are no part of it: two tables that
/// differ in them only are the same. A copy of a table shares them, so that
/// an edit costs the same however many came before it.
#[derive(Clone, Debug, Default)]
pub(crate) struct Changes(Option<Arc<Step>>);

/// A change and those before it.
#[derive(Debug)]
struct Step {
    change: LineChange,
    before: Changes,
}

impl Drop for Step {
    /// Lets the changes go one after the other: each inside the one after it
    /// would overflow the stack.
    fn drop(&mut self) {
        let mut next = self.before.0.take();
        while let Some(mut step) = next.and_then(Arc::into_inner) {
            next = step.before.0.take();
        }
    }
}

/// Whether two are the same change of the same table.
fn same_step(a: Option<&Arc<Step>>, b: Option<&Arc<Step>>) -> bool {
    match (a, b) {
        (Some(a), Some(b)) => Arc::ptr_eq(a, b),
        (a, b) => a.is_none() && b.is_none(),
    }
}

impl PartialEq for Changes {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

impl Eq for Changes {}

impl std::hash::Hash for Changes {
    fn hash<H: std::hash::Hasher>(&self, _: &mut H) {}
}

impl<T: CellText> Table<T> {
    /// What became of the rows and the columns since the table was as `old`,
    /// which it was a copy of; nothing when it was not.
    pub fn changes_since(&self, old: &Self) -> Vec<LineChange> {
        let until = old.changes.0.as_ref();
        let mut out = Vec::new();
        let mut at = self.changes.0.as_ref();
        while !same_step(at, until) {
            let Some(step) = at else {
                return Vec::new();
            };
            out.push(step.change);
            at = step.before.0.as_ref();
        }
        out.reverse();
        out
    }

    /// A table of empty cells, with one header row and one header column
    /// when it is at least 2 by 2, as iWork makes them, columns of 1 inch
    /// and rows of 20 points, and thin borders all around.
    pub fn new(rows: u32, cols: u32) -> Self {
        let rows = rows.clamp(1, MAX_CELLS);
        let cols = cols.clamp(1, MAX_CELLS);
        let c = cols as usize;
        let row = Arc::new(Row {
            height: 20_000,
            cells: vec![Cell::default(); c],
            above: vec![Edge::Look; c],
            left: vec![Edge::Look; c + 1],
        });
        Self {
            name: String::new(),
            widths: vec![72_000; c],
            rows: vec![row; rows as usize],
            below: vec![Edge::Look; c],
            header_rows: u32::from(rows > 1),
            header_cols: u32::from(cols > 1),
            footer_rows: 0,
            merges: Arc::default(),
            style: TableStyle::default(),
            follows: None,
            changes: Changes::default(),
            options: TableOptions::default(),
        }
    }

    /// A table with the values of a grid of text, by rows, without
    /// headers.
    pub fn from_rows(rows: &[Vec<String>], locale: &crate::Locale) -> Self {
        let cols = rows.iter().map(Vec::len).max().unwrap_or(1).max(1) as u32;
        let mut table = Self::new(rows.len().max(1) as u32, cols);
        table.header_rows = 0;
        table.header_cols = 0;
        for (r, row) in rows.iter().enumerate() {
            for (c, text) in row.iter().enumerate() {
                table.type_text(r as u32, c as u32, text, locale);
            }
        }
        table
    }

    /// How many rows.
    pub fn rows(&self) -> u32 {
        self.rows.len() as u32
    }

    /// How many columns.
    pub fn cols(&self) -> u32 {
        self.widths.len() as u32
    }

    /// For each row, the row of `was`, the table before, that nothing changed
    /// since. None when no row is, or when the columns, the look, the options
    /// or the merged cells changed.
    pub fn rows_kept(&self, was: &Self) -> Option<Vec<Option<u32>>> {
        let merged = self.merges != was.merges;
        let looks = self.style != was.style || self.options != was.options;
        if merged || looks || self.widths != was.widths {
            return None;
        }
        let mut out: Vec<Option<u32>> = (0..self.rows())
            .map(|row| self.same_row(was, row).then_some(row))
            .collect();
        // Rows added, deleted or moved. Merged cells stay where they are.
        if self.merges().is_empty() && out.iter().filter(|row| row.is_none()).count() > 1 {
            let places = was.rows.iter().zip(0u32..);
            let places: std::collections::HashMap<_, _> =
                places.map(|(row, at)| (Arc::as_ptr(row), at)).collect();
            for (row, out) in self.rows.iter().zip(&mut out) {
                *out = out.or_else(|| places.get(&Arc::as_ptr(row)).copied());
            }
        }
        out.iter().any(Option::is_some).then_some(out)
    }

    /// Whether a row is one that nothing changed since this table and
    /// `other`, a copy of it, were one. It looks at no cell.
    pub fn same_row(&self, other: &Self, row: u32) -> bool {
        let rows = |table: &Self| table.rows.get(row as usize).cloned();
        let both = rows(self).zip(rows(other));
        both.is_some_and(|(one, other)| Arc::ptr_eq(&one, &other))
    }

    /// How many header rows.
    pub fn header_rows(&self) -> u32 {
        self.header_rows
    }

    /// How many header columns.
    pub fn header_cols(&self) -> u32 {
        self.header_cols
    }

    /// How many footer rows.
    pub fn footer_rows(&self) -> u32 {
        self.footer_rows
    }

    /// The first row of the body.
    pub fn body_start(&self) -> u32 {
        self.header_rows
    }

    /// The row after the body, where the footer starts.
    pub fn body_end(&self) -> u32 {
        self.rows() - self.footer_rows
    }

    /// A row to change, which the tables that share it keep as it is.
    pub(crate) fn row_mut(&mut self, row: u32) -> &mut Row<T> {
        Arc::make_mut(&mut self.rows[row as usize])
    }

    /// A cell.
    ///
    /// # Panics
    ///
    /// When the cell is out of the table.
    pub fn cell(&self, row: u32, col: u32) -> &Cell<T> {
        assert!(
            row < self.rows() && col < self.cols(),
            "cell out of the table"
        );
        &self.rows[row as usize].cells[col as usize]
    }

    /// A cell, if it is in the table.
    pub fn get(&self, row: u32, col: u32) -> Option<&Cell<T>> {
        self.rows.get(row as usize)?.cells.get(col as usize)
    }

    /// A cell to change.
    ///
    /// # Panics
    ///
    /// When the cell is out of the table.
    pub fn cell_mut(&mut self, row: u32, col: u32) -> &mut Cell<T> {
        assert!(
            row < self.rows() && col < self.cols(),
            "cell out of the table"
        );
        &mut self.row_mut(row).cells[col as usize]
    }

    /// Sets what a cell holds.
    pub fn set_content(&mut self, row: u32, col: u32, content: Content<T>) {
        if row < self.rows() && col < self.cols() {
            self.cell_mut(row, col).content = content;
        }
    }

    /// Puts typed text in a cell, as iWork reads it (TAB-18): a formula,
    /// a number, a date or text, with the format it was typed in when the
    /// cell's format is Automatic.
    pub fn type_text(&mut self, row: u32, col: u32, text: &str, locale: &crate::Locale) {
        if row >= self.rows() || col >= self.cols() {
            return;
        }
        let format = self.cell(row, col).format.clone();
        // A control keeps its value when the text is of none of its own.
        if format.is_control() && !text.trim_start().starts_with('=') {
            if let Some(content) = format.take_typed(text, locale) {
                self.set_content(row, col, content);
            }
            return;
        }
        let (content, new_format) = crate::format::parse_input(text, &format, locale);
        let cell = self.cell_mut(row, col);
        cell.content = content;
        // What is typed over a link takes its place.
        cell.link = None;
        if format.is_automatic() {
            cell.format = new_format.map_or(crate::Format::Automatic, |own| {
                crate::Format::Typed(Box::new(own))
            });
        }
    }

    /// The width of a column, in thousandths of a point.
    pub fn width(&self, col: u32) -> u32 {
        self.widths[col as usize]
    }

    /// The least height of a row, in thousandths of a point.
    pub fn height(&self, row: u32) -> u32 {
        self.rows[row as usize].height
    }

    /// Sets the width of a column, at least 6 points (TAB-13).
    pub fn set_width(&mut self, col: u32, width: u32) {
        if let Some(w) = self.widths.get_mut(col as usize) {
            *w = width.max(6_000);
        }
    }

    /// Sets the height of a row, at least 6 points (TAB-13): the least one,
    /// unless the rows keep theirs.
    pub fn set_height(&mut self, row: u32, height: u32) {
        let height = height.max(6_000);
        if row < self.rows() && self.height(row) != height {
            self.row_mut(row).height = height;
        }
    }

    /// The width of the table.
    pub fn total_width(&self) -> u32 {
        // Many wide columns, or a few widths from a file, pass the largest
        // u32.
        let sum: u64 = self.widths.iter().map(|w| u64::from(*w)).sum();
        u32::try_from(sum).unwrap_or(u32::MAX)
    }

    /// The part of the table a cell is in.
    pub fn region(&self, row: u32, col: u32) -> Region {
        if row < self.header_rows {
            Region::HeaderRow
        } else if row >= self.body_end() {
            Region::Footer
        } else if col < self.header_cols {
            Region::HeaderColumn
        } else {
            Region::Body
        }
    }

    /// The fill of a cell in the look of the table: that of alternating rows,
    /// or of its part of the table (TAB-14).
    fn look_fill(&self, row: u32, col: u32) -> Option<Rgba> {
        let region = self.region(row, col);
        let style = &self.style;
        let second = region == Region::Body && (row - self.body_start()) % 2 == 1;
        style.alternating.filter(|_| second).or(match region {
            Region::HeaderRow => style.header_row_fill,
            Region::HeaderColumn => style.header_column_fill,
            Region::Footer => style.footer_fill,
            Region::Body => style.body_fill,
        })
    }

    /// The fill of a cell without that of its rules: its own, or that of the
    /// look of the table (TAB-22).
    pub fn cell_fill(&self, row: u32, col: u32) -> Option<Fill> {
        match &self.cell(row, col).style.fill {
            Some(own) => (*own != Fill::NOTHING).then(|| own.clone()),
            None => self.look_fill(row, col).map(Fill::Color),
        }
    }

    /// Fills a cell, or takes its fill away. One that is as in the look of
    /// the table stays that of the look.
    pub fn set_cell_fill(&mut self, row: u32, col: u32, fill: Option<Fill>) {
        let of_look = self.look_fill(row, col).map(Fill::Color);
        let own = (fill != of_look).then(|| fill.unwrap_or(Fill::NOTHING));
        if self.cell(row, col).style.fill != own {
            self.cell_mut(row, col).style.fill = own;
        }
    }

    /// The fill of a cell for a program that fills it with one color only.
    pub fn background(&self, row: u32, col: u32) -> Option<Rgba> {
        self.cell_fill(row, col).and_then(|fill| fill.one_color())
    }

    /// The room between the borders of a cell and its text, in thousandths of
    /// a point: its own, or that of the table.
    pub fn inset(&self, row: u32, col: u32) -> u32 {
        let own = self.cell(row, col).style.inset;
        own.unwrap_or(self.style.padding).min(MAX_INSET)
    }

    /// Sets how many header rows the table has, up to 5, and no more than
    /// leave a row of body (TAB-12).
    pub fn set_header_rows(&mut self, n: u32) -> Result<(), TableError> {
        if n > MAX_HEADERS || n + self.footer_rows > self.rows() {
            return Err(TableError::BadSize);
        }
        self.header_rows = n;
        Ok(())
    }

    /// Sets how many header columns the table has, up to 5.
    pub fn set_header_cols(&mut self, n: u32) -> Result<(), TableError> {
        if n > MAX_HEADERS || n > self.cols() {
            return Err(TableError::BadSize);
        }
        self.header_cols = n;
        Ok(())
    }

    /// Sets how many footer rows the table has, up to 5.
    pub fn set_footer_rows(&mut self, n: u32) -> Result<(), TableError> {
        if n > MAX_HEADERS || n + self.header_rows > self.rows() {
            return Err(TableError::BadSize);
        }
        self.footer_rows = n;
        Ok(())
    }

    /// The merged cells.
    pub fn merges(&self) -> &[Area] {
        self.merges.areas()
    }

    /// The merged cells that a cell is part of.
    pub fn merge_at(&self, row: u32, col: u32) -> Option<Area> {
        self.merges.at(row, col)
    }

    /// Whether a cell is hidden under the first cell of merged cells.
    pub fn is_covered(&self, row: u32, col: u32) -> bool {
        self.merge_at(row, col)
            .is_some_and(|m| (m.row, m.col) != (row, col))
    }

    /// The area that a cell shows on: its merged cells, or itself.
    pub fn span(&self, row: u32, col: u32) -> Area {
        self.merge_at(row, col).unwrap_or(Area::cell(row, col))
    }

    pub(crate) fn merges_mut(&mut self) -> &mut Merges {
        Arc::make_mut(&mut self.merges)
    }

    /// Changes each of the merged cells, which stay apart.
    pub(crate) fn move_merges(&mut self, change: impl FnMut(&Area) -> Option<Area>) {
        if self.merges().is_empty() {
            return;
        }
        let moved: Vec<Area> = self.merges().iter().filter_map(change).collect();
        self.merges = Arc::new(Merges::new(&moved).unwrap_or_default());
    }

    /// Adds `count` rows before row `at` (`at == rows` adds them at the
    /// end), looking like the row before them, and moves the references
    /// of formulas (TAB-10). A body column whose cells above all hold the
    /// same formula gets it in the new rows too.
    pub fn insert_rows(&mut self, at: u32, count: u32) -> Result<(), TableError> {
        if at > self.rows() || count == 0 || self.rows() + count > MAX_CELLS {
            return Err(TableError::OutOfRange);
        }
        let cols = self.cols();
        let model_row = if at > 0 { at - 1 } else { 0 };
        let repeated: Vec<Option<String>> =
            (0..cols).map(|c| self.repeated_formula(at, c)).collect();
        // The row copied is taken before the references move.
        let model: Vec<Cell<T>> = (0..cols)
            .map(|c| self.cell(model_row, c).cleared())
            .collect();
        self.shift_formulas(Axis::Rows, at, i64::from(count));
        // The new rows take the lines and the height of the row they copy.
        let lines = self.rows.get(at.max(1) as usize);
        let above = lines.map_or(&self.below, |row| &row.above).clone();
        let left = self.rows[model_row as usize].left.clone();
        let height = self.height(model_row);
        let mut new_rows = Vec::with_capacity(count as usize);
        for k in 0..count {
            let mut cells = model.clone();
            for (cell, repeated) in cells.iter_mut().zip(&repeated) {
                cell.comment = None;
                let delta = i64::from(at + k) - i64::from(model_row);
                cell.rules = crate::conditional::map_rule_cells(&cell.rules, &mut |r| {
                    copied_ref(r, Axis::Rows, at, count, delta)
                });
                if let Some(f) = repeated
                    && let Ok(formula) = Formula::parse(f)
                {
                    cell.content = Content::Formula(formula.moved(0, i64::from(k) + 1).to_string());
                }
            }
            new_rows.push(Arc::new(Row {
                height,
                cells,
                above: above.clone(),
                left: left.clone(),
            }));
        }
        self.rows.splice(at as usize..at as usize, new_rows);
        self.move_merges(|m| {
            let mut m = *m;
            if m.row >= at {
                m.row += count;
            } else if m.row_end() > at {
                m.rows += count;
            }
            Some(m)
        });
        if at < self.header_rows {
            self.header_rows = (self.header_rows + count).min(MAX_HEADERS);
        } else if self.footer_rows > 0 && at > self.rows() - count - self.footer_rows {
            // Inside the footer, or after it at the end: the footer takes
            // the new rows. At the end they would otherwise become the
            // footer, and the footer rows they push up, as a row of
            // totals, the body.
            self.footer_rows = (self.footer_rows + count).min(MAX_HEADERS);
        }
        Ok(())
    }

    /// Adds the rows that cells put from row `start` down to row `end`,
    /// excluded, need. Below the body of a table with a footer, they are
    /// added to the body, so that the footer stays the last rows and is
    /// not written over; put in the footer, they join it.
    pub(crate) fn add_rows_to_reach(&mut self, start: u32, end: u32) {
        let (at, add) = self.rows_to_reach(start, end);
        if add > 0 {
            let _ = self.insert_rows(at, add);
        }
    }

    /// The row after the last that cells put from row `start` may fill:
    /// the end of the body when they start in it and the table has a
    /// footer, which they leave as it is; the end of the table otherwise.
    pub(crate) fn last_row_for(&self, start: u32) -> u32 {
        if self.footer_rows > 0 && start < self.body_end() {
            self.body_end()
        } else {
            self.rows()
        }
    }

    /// Where [`Table::add_rows_to_reach`] adds rows, and how many: past
    /// the end of the body when cells put from the body would reach the
    /// footer, past the end of the table otherwise.
    pub(crate) fn rows_to_reach(&self, start: u32, end: u32) -> (u32, u32) {
        let end = end.min(MAX_CELLS);
        let last = self.last_row_for(start);
        (last, end.saturating_sub(last).min(MAX_CELLS - self.rows()))
    }

    /// The formula that the cells of a column repeat down to row `at`,
    /// copied relatively, if every body cell above has it (TAB-10).
    fn repeated_formula(&self, at: u32, col: u32) -> Option<String> {
        let start = self.header_rows;
        if at <= start || at > self.body_end() {
            return None;
        }
        let last = Formula::parse(self.cell(at - 1, col).content.formula()?).ok()?;
        for r in start..at - 1 {
            let f = Formula::parse(self.cell(r, col).content.formula()?).ok()?;
            if f.moved(0, i64::from(at - 1 - r)) != last {
                return None;
            }
        }
        Some(last.to_string())
    }

    /// Adds `count` columns before column `at` (TAB-10).
    pub fn insert_cols(&mut self, at: u32, count: u32) -> Result<(), TableError> {
        if at > self.cols() || count == 0 || self.cols() + count > MAX_CELLS {
            return Err(TableError::OutOfRange);
        }
        let model_col = if at > 0 { at - 1 } else { 0 };
        let rows = self.rows();
        // The column copied is taken before the references move, and its
        // rules copied relatively, as those of rows are.
        let model: Vec<Cell<T>> = (0..rows)
            .map(|r| self.cell(r, model_col).cleared())
            .collect();
        self.shift_formulas(Axis::Columns, at, i64::from(count));
        let at_col = at as usize;
        for (r, row) in self.rows.iter_mut().enumerate() {
            let row = Arc::make_mut(row);
            let new_cells = (0..count).map(|k| {
                let mut cell = model[r].clone();
                cell.comment = None;
                let delta = i64::from(at + k) - i64::from(model_col);
                cell.rules = crate::conditional::map_rule_cells(&cell.rules, &mut |x| {
                    copied_ref(x, Axis::Columns, at, count, delta)
                });
                cell
            });
            row.cells.splice(at_col..at_col, new_cells);
            repeat_line(&mut row.above, model_col, at, count);
            repeat_line(&mut row.left, at, at, count);
        }
        repeat_line(&mut self.below, model_col, at, count);
        let w = self.widths[model_col as usize];
        self.widths.splice(
            at as usize..at as usize,
            std::iter::repeat_n(w, count as usize),
        );
        self.move_merges(|m| {
            let mut m = *m;
            if m.col >= at {
                m.col += count;
            } else if m.col_end() > at {
                m.cols += count;
            }
            Some(m)
        });
        if at < self.header_cols {
            self.header_cols = (self.header_cols + count).min(MAX_HEADERS);
        }
        Ok(())
    }

    /// Deletes `count` rows from row `at` (TAB-11). References to them
    /// become `#REF!`.
    pub fn delete_rows(&mut self, at: u32, count: u32) -> Result<(), TableError> {
        if count == 0 || at + count > self.rows() || count >= self.rows() {
            return Err(TableError::OutOfRange);
        }
        let end = at + count;
        let headers_gone = self.header_rows.min(end).saturating_sub(at);
        let footer_start = self.body_end();
        let footers_gone = end.min(self.rows()).saturating_sub(at.max(footer_start));
        self.rows.drain(at as usize..end as usize);
        self.move_merges(|m| {
            let (row, rows) = shrunk(m.row, m.rows, at, count)?;
            (rows * m.cols > 1).then_some(Area { row, rows, ..*m })
        });
        self.header_rows -= headers_gone;
        self.footer_rows -= footers_gone;
        self.shift_formulas(Axis::Rows, at, -i64::from(count));
        Ok(())
    }

    /// Gives the table `count` rows, adding or taking the last ones of the
    /// body: the footer stays the footer. A table with fewer rows than its
    /// headers and footer loses the last ones of these too.
    pub fn set_rows(&mut self, count: u32) -> Result<(), TableError> {
        let rows = self.rows();
        if count == 0 {
            return Err(TableError::OutOfRange);
        }
        if count > rows {
            return self.insert_rows(self.body_end(), count - rows);
        }
        let end = self.body_end();
        let body = (rows - count).min(end - self.header_rows);
        if body > 0 {
            self.delete_rows(end - body, body)?;
        }
        if self.rows() > count {
            self.delete_rows(count, self.rows() - count)?;
        }
        Ok(())
    }

    /// Deletes `count` columns from column `at` (TAB-11).
    pub fn delete_cols(&mut self, at: u32, count: u32) -> Result<(), TableError> {
        if count == 0 || at + count > self.cols() || count >= self.cols() {
            return Err(TableError::OutOfRange);
        }
        let end = at + count;
        let gone = at as usize..end as usize;
        for row in &mut self.rows {
            let row = Arc::make_mut(row);
            row.cells.drain(gone.clone());
            row.above.drain(gone.clone());
            // The line left of the first column deleted stays.
            row.left.drain(at as usize + 1..=end as usize);
        }
        self.below.drain(gone.clone());
        self.widths.drain(gone);
        self.move_merges(|m| {
            let (col, cols) = shrunk(m.col, m.cols, at, count)?;
            (m.rows * cols > 1).then_some(Area { col, cols, ..*m })
        });
        let headers_gone = self.header_cols.min(end).saturating_sub(at);
        self.header_cols -= headers_gone;
        self.shift_formulas(Axis::Columns, at, -i64::from(count));
        Ok(())
    }

    /// Takes `count` rows from row `from` to another place of the same part
    /// of the table, where the first of them lands on row `to`. The formulas
    /// follow the cells that they read, and the merged cells go along
    /// (TAB-13). Rows that would leave their part, or cut merged cells, stay.
    pub fn move_rows(&mut self, from: u32, count: u32, to: u32) -> Result<(), TableError> {
        let parts = [self.header_rows, self.body_end(), self.rows()];
        self.reorder(
            Reorder {
                axis: Axis::Rows,
                from,
                count,
                to,
            },
            &parts,
        )
    }

    /// The same with columns.
    pub fn move_cols(&mut self, from: u32, count: u32, to: u32) -> Result<(), TableError> {
        let parts = [self.header_cols, self.cols()];
        self.reorder(
            Reorder {
                axis: Axis::Columns,
                from,
                count,
                to,
            },
            &parts,
        )
    }

    fn reorder(&mut self, order: Reorder, parts: &[u32]) -> Result<(), TableError> {
        let Reorder {
            axis,
            from,
            count,
            to,
        } = order;
        // The part that the first is in, and the one that ends it.
        let end = parts.iter().copied().find(|end| from < *end);
        let end = end.ok_or(TableError::OutOfRange)?;
        let start = parts
            .iter()
            .copied()
            .filter(|end| *end <= from)
            .max()
            .unwrap_or(0);
        let last = |first: u32| first.checked_add(count).filter(|last| *last <= end);
        if count == 0 || to < start || last(from).is_none() || last(to).is_none() {
            return Err(TableError::MixedRegions);
        }
        if from == to {
            return Ok(());
        }
        let area = |merge: &Area| match axis {
            Axis::Rows => (merge.row, merge.rows),
            Axis::Columns => (merge.col, merge.cols),
        };
        let cut = self.merges().iter().any(|merge| {
            let (first, count) = area(merge);
            let places = (first..first + count).map(|index| order.place(index));
            !places
                .zip(order.place(first)..)
                .all(|(place, expected)| place == expected)
        });
        if cut {
            return Err(TableError::CutsMerge);
        }
        let turn = |first: usize, last: usize, mid: usize| (first..last, mid);
        let (range, mid) = if from < to {
            turn(from as usize, (to + count) as usize, count as usize)
        } else {
            turn(to as usize, (from + count) as usize, (from - to) as usize)
        };
        match axis {
            Axis::Rows => {
                self.rows[range].rotate_left(mid);
                // The line around the table stays where it is.
                let was = order.place(0) as usize;
                if self.rows[0].above != self.rows[was].above {
                    let top = self.rows[was].above.clone();
                    let above = std::mem::replace(&mut Arc::make_mut(&mut self.rows[0]).above, top);
                    Arc::make_mut(&mut self.rows[was]).above = above;
                }
            }
            Axis::Columns => {
                self.widths[range.clone()].rotate_left(mid);
                self.below[range.clone()].rotate_left(mid);
                for row in &mut self.rows {
                    let row = Arc::make_mut(row);
                    let edge = row.left[0];
                    row.cells[range.clone()].rotate_left(mid);
                    row.above[range.clone()].rotate_left(mid);
                    row.left[range.clone()].rotate_left(mid);
                    let moved = std::mem::replace(&mut row.left[0], edge);
                    row.left[order.place(0) as usize] = moved;
                }
            }
        }
        self.move_merges(|merge| {
            let place = order.place(area(merge).0);
            Some(match axis {
                Axis::Rows => Area {
                    row: place,
                    ..*merge
                },
                Axis::Columns => Area {
                    col: place,
                    ..*merge
                },
            })
        });
        self.follow(LineChange::Reorder(order));
        Ok(())
    }

    fn shift_formulas(&mut self, axis: Axis, at: u32, count: i64) {
        self.follow(LineChange::Shift { axis, at, count });
    }

    /// Changes what reads the cells of the table once they are elsewhere.
    pub(crate) fn follow(&mut self, change: LineChange) {
        // A cell a rule compares with moves as a formula's reference does,
        // and is deleted with its row or column.
        let one = |r: desk_formula::CellRef| {
            let expr = desk_formula::Expr::Cell(r);
            match change.follow(&Formula { expr }).expr {
                desk_formula::Expr::Cell(r) => Some(r),
                _ => None,
            }
        };
        let before = std::mem::take(&mut self.changes);
        self.changes.0 = Some(Arc::new(Step { change, before }));
        self.change_references(|formula| change.follow(formula), one);
    }

    /// Changes the formulas and the cells that rules compare with.
    fn change_references(
        &mut self,
        change: impl Fn(&Formula) -> Formula,
        mut place: impl FnMut(desk_formula::CellRef) -> Option<desk_formula::CellRef>,
    ) {
        for row in &mut self.rows {
            for c in 0..row.cells.len() {
                let cell = &row.cells[c];
                let formula = match &cell.content {
                    Content::Formula(text) => Formula::parse(text)
                        .ok()
                        .map(|formula| change(&formula).to_string())
                        .filter(|changed| changed != text),
                    _ => None,
                };
                let rules = crate::conditional::map_rule_cells(&cell.rules, &mut place);
                // A row where nothing moves stays the one of the history.
                if formula.is_none() && rules == cell.rules {
                    continue;
                }
                let cell = &mut Arc::make_mut(row).cells[c];
                if let Some(formula) = formula {
                    cell.content = Content::Formula(formula);
                }
                cell.rules = rules;
            }
        }
    }

    pub(crate) fn widths_mut(&mut self) -> &mut Vec<u32> {
        &mut self.widths
    }

    /// The text of a cell without formatting, or the formula, as the
    /// editor of a cell starts with.
    pub fn source_text(&self, row: u32, col: u32, locale: &crate::Locale) -> String {
        let cell = self.cell(row, col);
        match &cell.content {
            Content::Empty => String::new(),
            Content::Text(t) => t.plain(),
            Content::Formula(f) => f.clone(),
            Content::Bool(b) => {
                crate::Format::Automatic
                    .show(&desk_formula::Value::Bool(*b), locale)
                    .text
            }
            Content::Number(n) => match cell.format.written() {
                crate::Format::Percent { .. } => {
                    let s = crate::Format::Automatic
                        .show(&desk_formula::Value::Number(n.0 * 100.0), locale)
                        .text;
                    format!("{s}%")
                }
                _ => {
                    crate::Format::Automatic
                        .show(&desk_formula::Value::Number(n.0), locale)
                        .text
                }
            },
            Content::Date(d) => {
                crate::Format::Automatic
                    .show(&desk_formula::Value::Date(d.0), locale)
                    .text
            }
            Content::Duration(d) => {
                crate::Format::Automatic
                    .show(&desk_formula::Value::Duration(d.0), locale)
                    .text
            }
        }
    }

    /// What is suggested while a cell is typed in: the texts of the body of
    /// its column that start with what is typed, in any case, `most` of them at
    /// most (TAB-17).
    pub fn suggestions(&self, row: u32, col: u32, typed: &str, most: usize) -> Vec<String> {
        if !self.options.autocomplete || typed.is_empty() {
            return Vec::new();
        }
        let lower = typed.to_lowercase();
        // The texts of the other cells of the column, by row: the list of
        // the column skips empty cells and repeats, so its index is no
        // row (review RV, batch 2).
        let mut found: Vec<String> = Vec::new();
        for r in self.body_start()..self.body_end() {
            if r == row {
                continue;
            }
            if let Content::Text(t) = &self.cell(r, col).content {
                let t = t.plain();
                if t.to_lowercase().starts_with(&lower)
                    && t.len() > typed.len()
                    && !t.contains('\n')
                    && !found.contains(&t)
                {
                    found.push(t);
                    if found.len() == most {
                        break;
                    }
                }
            }
        }
        found
    }

    /// The objects in the lines of the cells, by cell, row by row, each
    /// cell's in its order (W106).
    pub fn cell_objects(&self) -> Vec<((u32, u32), std::num::NonZeroU64)> {
        let mut out = Vec::new();
        for r in 0..self.rows() {
            for c in 0..self.cols() {
                for id in self.cell(r, c).objects.iter() {
                    out.push(((r, c), *id));
                }
            }
        }
        out
    }

    /// The cells whose text links somewhere, row by row (T093).
    pub fn linked_cells(&self) -> Vec<(u32, u32)> {
        let cells = Area {
            rows: self.rows(),
            cols: self.cols(),
            ..Area::default()
        };
        cells
            .cells()
            .filter(|(r, c)| self.cell(*r, *c).linked().is_some())
            .collect()
    }

    /// The comments, by cell, row by row.
    pub fn comments(&self) -> Vec<((u32, u32), std::num::NonZeroU64)> {
        let mut out = Vec::new();
        for r in 0..self.rows() {
            for c in 0..self.cols() {
                if let Some(id) = self.cell(r, c).comment {
                    out.push(((r, c), id));
                }
            }
        }
        out
    }

    /// The cells that a tracked change changed, by row and column, each
    /// with its change (REV-05), row by row.
    pub fn tracked_cells(&self) -> Vec<((u32, u32), std::num::NonZeroU64)> {
        let mut out = Vec::new();
        for r in 0..self.rows() {
            for c in 0..self.cols() {
                if let Some(tracked) = &self.cell(r, c).tracked {
                    out.push(((r, c), tracked.change));
                }
            }
        }
        out
    }
}

/// Where merged cells that start at `start` and go over `len` rows or
/// columns are once `count` are deleted from `at`: none when all of theirs
/// are.
fn shrunk(start: u32, len: u32, at: u32, count: u32) -> Option<(u32, u32)> {
    let end = at + count;
    let gone = (start + len).min(end).saturating_sub(start.max(at));
    let start = if start >= end {
        start - count
    } else {
        start.min(at)
    };
    (gone < len).then_some((start, len - gone))
}

/// Repeats the line of a column `count` times before column `at`.
fn repeat_line(lines: &mut Vec<Edge>, model: u32, at: u32, count: u32) {
    let line = lines.get(model as usize).copied().unwrap_or_default();
    let at = at as usize;
    lines.splice(at..at, std::iter::repeat_n(line, count as usize));
}

/// A reference of a rule copied into a row or column added at `at`,
/// `delta` from the one copied, taken before the insertion: a relative
/// part keeps its distance from the cell, and an absolute part points at
/// the cell it pointed at, which the `count` new ones may have moved.
fn copied_ref(
    r: desk_formula::CellRef,
    axis: Axis,
    at: u32,
    count: u32,
    delta: i64,
) -> Option<desk_formula::CellRef> {
    let place = |n: u32, abs: bool| -> Option<u32> {
        if abs {
            Some(if n >= at { n.checked_add(count)? } else { n })
        } else {
            u32::try_from(i64::from(n) + delta).ok()
        }
    };
    let mut r = r;
    match axis {
        Axis::Rows => r.row = place(r.row, r.row_abs)?,
        Axis::Columns => r.col = place(r.col, r.col_abs)?,
    }
    Some(r)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Locale;
    use crate::lines::{Border, BorderSet, DEFAULT_BORDER};

    fn t(rows: u32, cols: u32) -> Table<String> {
        Table::new(rows, cols)
    }

    #[test]
    fn t074_an_older_file_says_nothing_of_the_last_tab() {
        // T074 AC-11: older files name a row, chosen or not. The other two
        // were chosen.
        let read = |text: &str| {
            let options: TableOptions = serde_json::from_str(text).unwrap();
            options.last_cell_tab
        };
        assert_eq!(read(r#"{"last_cell_tab":"AddRow"}"#), None);
        let column = read(r#"{"last_cell_tab":"AddColumn"}"#);
        assert_eq!(column, Some(LastCellTab::AddColumn));
        let first = read(r#"{"last_cell_tab":"Wrap"}"#);
        assert_eq!(first, Some(LastCellTab::Wrap));
        for chosen in [
            None,
            Some(LastCellTab::AddRow),
            Some(LastCellTab::AddColumn),
            Some(LastCellTab::Wrap),
        ] {
            let options = TableOptions {
                last_cell_tab: chosen,
                ..TableOptions::default()
            };
            assert_eq!(read(&serde_json::to_string(&options).unwrap()), chosen);
        }
    }

    #[test]
    fn tab_01_new_tables_have_headers() {
        let table = t(4, 3);
        assert_eq!((table.rows(), table.cols()), (4, 3));
        assert_eq!((table.header_rows(), table.header_cols()), (1, 1));
        assert_eq!(table.region(0, 2), Region::HeaderRow);
        assert_eq!(table.region(2, 0), Region::HeaderColumn);
        assert_eq!(table.region(2, 2), Region::Body);
    }

    #[test]
    fn b_054_a_copy_shares_the_rows_that_do_not_change() {
        let en = Locale::en_us();
        let mut table = t(100, 4);
        for r in 0..100 {
            table.type_text(r, 0, &r.to_string(), &en);
        }
        table.type_text(50, 1, "=A60", &en);
        // The rows of `after` that are not those of the table before.
        let own = |after: &Table<String>| -> Vec<usize> {
            let before = &table.rows;
            after
                .rows
                .iter()
                .enumerate()
                .filter(|(_, row)| !before.iter().any(|b| Arc::ptr_eq(b, row)))
                .map(|(r, _)| r)
                .collect()
        };
        let mut typed = table.clone();
        typed.type_text(7, 2, "x", &en);
        assert_eq!(own(&typed), [7]);
        // The line of a row, set to what it is and to another.
        let mut lined = table.clone();
        lined.set_h_border(3, 0, Some(DEFAULT_BORDER));
        assert_eq!(own(&lined), [0_usize; 0]);
        lined.set_h_border(3, 0, None);
        assert_eq!(own(&lined), [3]);
        // A row added, and the one whose formula points past it.
        let mut added = table.clone();
        added.insert_rows(55, 1).unwrap();
        assert_eq!(own(&added), [50, 55]);
        added.delete_rows(55, 1).unwrap();
        assert_eq!(own(&added), [50]);
        assert_eq!(added, table);
        // Rows already in order stay.
        let mut sorted = table.clone();
        let values = sorted.values(0.0, &crate::Locale::en_us());
        sorted.sort(0, true, None, &values);
        assert_eq!(own(&sorted), [0_usize; 0]);
    }

    #[test]
    fn tab_10_new_rows_repeat_formulas_and_move_references() {
        let en = Locale::en_us();
        let mut table = t(4, 3);
        table.type_text(1, 1, "1", &en);
        table.type_text(2, 1, "2", &en);
        table.type_text(1, 2, "=B2*2", &en);
        table.type_text(2, 2, "=B3*2", &en);
        table.type_text(3, 2, "=SUM(C2:C3)", &en);
        table.set_footer_rows(1).unwrap();
        table.insert_rows(3, 1).unwrap();
        assert_eq!(table.rows(), 5);
        assert_eq!(table.cell(3, 2).content, Content::Formula("=B4*2".into()));
        assert_eq!(
            table.cell(4, 2).content,
            Content::Formula("=SUM(C2:C3)".into())
        );
        table.insert_rows(2, 1).unwrap();
        assert_eq!(
            table.cell(5, 2).content,
            Content::Formula("=SUM(C2:C4)".into())
        );
        assert_eq!(table.footer_rows(), 1);
        // Rows added at the end of a table with a footer join the footer:
        // the totals stayed in the footer, not the new empty row (review
        // RV, batch 2).
        let rows = table.rows();
        table.insert_rows(rows, 1).unwrap();
        assert_eq!(table.footer_rows(), 2);
        assert_eq!(table.region(rows - 1, 2), Region::Footer);
    }

    #[test]
    fn tab_10_another_number_of_rows_keeps_the_footer() {
        let en = Locale::en_us();
        let mut table = t(5, 2);
        for (row, text) in ["Item", "a", "b", "c", "Total"].iter().enumerate() {
            table.type_text(row as u32, 0, text, &en);
        }
        table.set_footer_rows(1).unwrap();
        let names = |table: &Table<String>| -> Vec<String> {
            (0..table.rows())
                .map(|r| table.source_text(r, 0, &en))
                .collect()
        };
        table.set_rows(7).unwrap();
        assert_eq!(names(&table), ["Item", "a", "b", "c", "", "", "Total"]);
        assert_eq!((table.header_rows(), table.footer_rows()), (1, 1));
        table.set_rows(3).unwrap();
        assert_eq!(names(&table), ["Item", "a", "Total"]);
        assert_eq!((table.header_rows(), table.footer_rows()), (1, 1));
        // Without a body, the footer goes and then the header.
        table.set_rows(1).unwrap();
        assert_eq!(names(&table), ["Item"]);
        assert_eq!((table.header_rows(), table.footer_rows()), (1, 0));
        assert_eq!(table.set_rows(0), Err(TableError::OutOfRange));
        table.set_rows(1).unwrap();
        assert_eq!(table.rows(), 1);
    }

    #[test]
    fn tab_13_rows_and_columns_change_places() {
        let us = crate::Locale::en_us();
        let mut table = Table::<String>::new(6, 4);
        for row in 1..6 {
            table.type_text(row, 1, &row.to_string(), &us);
            table.type_text(row, 2, &format!("=B{}*10", row + 1), &us);
        }
        table.type_text(0, 3, "=SUM(B2:B6)", &us);
        table.set_height(4, 50_000);
        let line = Some(Border::solid(1_000, Rgba::rgb(0, 0, 0)));
        table.set_h_border(4, 1, line);
        let text = |table: &Table<String>, row, col| table.source_text(row, col, &us);
        // Rows 5 and 6 go to the top of the body.
        table.move_rows(4, 2, 1).unwrap();
        assert_eq!(
            (text(&table, 1, 1), text(&table, 3, 1)),
            ("4".into(), "1".into())
        );
        assert_eq!(
            (text(&table, 1, 2), text(&table, 3, 2)),
            ("=B2*10".into(), "=B4*10".into())
        );
        assert_eq!(text(&table, 0, 3), "=SUM(B2:B6)");
        assert_eq!((table.height(1), table.h_border(1, 1)), (50_000, line));
        table.move_rows(1, 2, 4).unwrap();
        assert_eq!(text(&table, 4, 1), "4");
        // A row stays in its part of the table, and a merged cell whole.
        assert!(table.move_rows(1, 1, 0).is_err() && table.move_rows(0, 1, 1).is_err());
        assert!(table.move_rows(5, 1, 6).is_err() && table.move_rows(9, 1, 1).is_err());
        table
            .merge(
                Area {
                    row: 2,
                    col: 1,
                    rows: 2,
                    cols: 2,
                },
                &us,
            )
            .unwrap();
        assert!(table.move_rows(2, 1, 5).is_err() && table.move_rows(5, 1, 3).is_err());
        table.move_rows(2, 2, 4).unwrap();
        assert_eq!(table.merges()[0].row, 4);
        table.unmerge(4, 1);
        // Columns go with their widths and lines, and the line around the
        // table stays.
        table.set_header_cols(0).unwrap();
        table.set_width(3, 90_000);
        table.set_v_border(1, 0, line);
        table.move_cols(3, 1, 0).unwrap();
        assert_eq!(
            (table.width(0), text(&table, 0, 0)),
            (90_000, "=SUM(C2:C6)".into())
        );
        assert_eq!(table.v_border(1, 0), line);
        assert_ne!(table.v_border(1, 1), line);
    }

    #[test]
    fn tab_11_deleting_rows_and_columns() {
        let en = Locale::en_us();
        let mut table = t(4, 4);
        table.type_text(3, 3, "=B2+C3", &en);
        table.delete_rows(1, 1).unwrap();
        assert_eq!(
            table.cell(2, 3).content,
            Content::Formula("=#REF!+C2".into())
        );
        table.delete_cols(2, 1).unwrap();
        assert_eq!(table.cols(), 3);
        assert_eq!(
            table.cell(2, 2).content,
            Content::Formula("=#REF!+#REF!".into())
        );
        assert_eq!(table.delete_rows(0, 3), Err(TableError::OutOfRange));
    }

    #[test]
    fn tab_12_headers_up_to_five() {
        let mut table = t(8, 3);
        assert_eq!(table.set_header_rows(6), Err(TableError::BadSize));
        table.set_header_rows(5).unwrap();
        table.set_footer_rows(3).unwrap();
        assert_eq!(table.region(7, 1), Region::Footer);
        assert_eq!(table.set_footer_rows(4), Err(TableError::BadSize));
    }

    #[test]
    fn tab_25_borders_of_an_area() {
        let mut table = t(3, 3);
        let red = Border::solid(2_000, Rgba::rgb(255, 0, 0));
        table.set_borders(Area::between((0, 0), (1, 1)), BorderSet::Outside, Some(red));
        assert_eq!(table.h_border(0, 0), Some(red));
        assert_eq!(table.h_border(2, 1), Some(red));
        assert_eq!(table.v_border(1, 2), Some(red));
        assert_eq!(table.h_border(1, 0), Some(DEFAULT_BORDER));
        table.set_borders(Area::cell(2, 2), BorderSet::All, None);
        assert_eq!(table.v_border(2, 3), None);
        table.insert_cols(1, 1).unwrap();
        assert_eq!(table.cols(), 4);
        assert_eq!(table.h_border(0, 0), Some(red));
    }

    #[test]
    fn tab_17_suggestions_from_the_column() {
        let en = Locale::en_us();
        let mut table = t(4, 2);
        table.type_text(1, 1, "Maçã", &en);
        table.type_text(2, 1, "Banana", &en);
        let found = |t: &Table<String>, row, typed| t.suggestions(row, 1, typed, 2).join(", ");
        assert_eq!(found(&table, 3, "ma"), "Maçã");
        assert_eq!(found(&table, 3, "x"), "");
        // An empty cell above: the suggestion still comes, from the row
        // below (review RV, batch 2). The cell typed in is not its own
        // suggestion.
        let mut other = t(4, 2);
        other.type_text(2, 1, "Maçã", &en);
        assert_eq!(found(&other, 1, "ma"), "Maçã");
        assert_eq!(found(&other, 2, "ma"), "");
        table.options.autocomplete = false;
        assert_eq!(found(&table, 3, "ma"), "");
        // Several, each once, and no more than what is asked for. A header
        // and a text of several lines are none of them.
        let mut long = t(9, 2);
        for (row, text) in ["Li", "Lisbon", "Lima", "Lisbon", "Lille"]
            .iter()
            .enumerate()
        {
            long.type_text(row as u32, 1, text, &en);
        }
        assert_eq!(found(&long, 7, "li"), "Lisbon, Lima");
        assert_eq!(long.suggestions(7, 1, "li", 9).len(), 3);
        long.type_text(5, 1, "Lines\nof text", &en);
        assert_eq!(found(&long, 7, "lin"), "");
    }
}

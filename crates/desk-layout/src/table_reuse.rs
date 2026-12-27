// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The cells of a table that an edit leaves alone keep their layout. Each edit
//! lays out its table again, and laying out every text of one with thousands
//! of rows took seconds (B-343).

use std::cell::RefCell;
use std::sync::{Arc, Weak};

use desk_model::table::{Locale, Values};
use desk_model::{Styles, Table, TextSettings};
use desk_text::{FieldValues, TextSystem};

use crate::tables::{CellLayout, TableLayout};

/// The least number of cells of a table worth the search for a layout to take
/// rows from.
const LEAST_CELLS: u32 = 500;

/// What a table was laid out by.
#[derive(Clone, Debug)]
pub(crate) struct Made {
    pub table: Table,
    pub styles: Styles,
    pub settings: TextSettings,
    pub locale: Locale,
    pub values: Arc<Values>,
    pub numbers: FieldValues,
    /// The fonts, and whether the text was vertical.
    pub fonts: (u64, bool),
    /// The rows typed in, whose text the table may not have.
    pub typed: Vec<u32>,
}

thread_local! {
    /// The layouts of large tables that something still shows.
    static LAID: RefCell<Vec<Weak<TableLayout>>> = const { RefCell::new(Vec::new()) };
    /// The layout by which an edit gave a table its size, until the page
    /// takes it.
    static MEASURED: RefCell<Option<Arc<TableLayout>>> = const { RefCell::new(None) };
}

/// Keeps the layout of a large table for the next one.
pub(crate) fn keep(laid: &Arc<TableLayout>) {
    if laid.made.is_some() {
        LAID.with_borrow_mut(|kept| {
            kept.retain(|laid| laid.strong_count() > 0);
            kept.push(Arc::downgrade(laid));
        });
        MEASURED.with_borrow_mut(|measured| {
            let of = |laid: &Arc<TableLayout>| laid.cells.first().map(Arc::as_ptr);
            measured.take_if(|measured| of(measured) == of(laid));
        });
    }
}

/// Keeps the layout by which an edit gave a large table its size: the page
/// takes its cells.
pub(crate) fn keep_measured(laid: TableLayout) {
    let laid = Arc::new(laid);
    keep(&laid);
    if laid.made.is_some() {
        MEASURED.set(Some(laid));
    }
}

/// The rows of a layout made before that a new one can take.
pub(crate) struct Reused {
    laid: Arc<TableLayout>,
    /// The row there of each row, and whether nothing changed it since.
    rows: Vec<Option<(u32, bool)>>,
}

/// A row of a layout made before.
pub(crate) struct OldRow<'a> {
    pub row: u32,
    pub cells: &'a [Arc<CellLayout>],
    /// What it was laid out by, when something changed in the row.
    pub changed: Option<&'a Made>,
}

impl Made {
    pub(crate) fn new(
        document: &desk_model::Document,
        (table, styles): (&Table, &Styles),
        locale: &Locale,
        values: &Arc<Values>,
        numbers: &FieldValues,
        system: &TextSystem,
        typed: Option<u32>,
    ) -> Option<Self> {
        (table.rows().saturating_mul(table.cols()) >= LEAST_CELLS).then(|| Self {
            table: table.clone(),
            styles: styles.clone(),
            settings: document.text_settings().clone(),
            locale: locale.clone(),
            values: values.clone(),
            numbers: numbers.clone(),
            fonts: system.fonts_now(),
            typed: typed.into_iter().collect(),
        })
    }

    /// The rows of the last layout that this one can take: of the last that
    /// has a row that nothing changed, or else of the last.
    pub(crate) fn reused(&self) -> Option<Reused> {
        let mut last = None;
        LAID.with_borrow(|kept| {
            kept.iter().rev().find_map(|laid| {
                let laid = laid.upgrade()?;
                let was = laid.made.as_deref()?;
                let rows = self.table.rows_kept(&was.table)?;
                let alike = self.fonts == was.fonts
                    && self.numbers == was.numbers
                    && self.locale == was.locale
                    && self.settings == was.settings
                    && self.styles == was.styles
                    && self.table.header_cols() == was.table.header_cols();
                if !alike {
                    return None;
                }
                let any = rows.iter().any(Option::is_some);
                let rows = (0u32..).zip(rows).map(|(row, from)| {
                    let at = from.or_else(|| self.changed_from(was, row))?;
                    // The text of a header looks as its part.
                    let alike = self.table.region(row, 0) == was.table.region(at, 0)
                        && self.table.region(row, u32::MAX) == was.table.region(at, u32::MAX)
                        && !self.typed.contains(&row)
                        && !was.typed.contains(&at);
                    let same = from.is_some() && self.values.same_row(row, &was.values, at);
                    alike.then_some((at, same))
                });
                let rows = rows.collect();
                let reused = Reused { laid, rows };
                if any {
                    return Some(reused);
                }
                last.get_or_insert(reused);
                None
            })
        })
        .or(last)
    }

    /// The row of the table before that a changed one was: at the same place,
    /// or as far from the end, for one after rows added or deleted.
    // shortcut: a row that a sort moves with its formula is new, until one is slow
    fn changed_from(&self, was: &Self, row: u32) -> Option<u32> {
        let (now, before) = (&self.table, &was.table);
        let from_end = (row + before.rows()).checked_sub(now.rows());
        let as_far = from_end.filter(|_| now.merges().is_empty());
        let alike = |at: &u32| {
            let mut cols = 0..now.cols();
            cols.all(|col| self.shows_as((row, col), was, *at))
        };
        let same_place = Some(row).filter(|row| *row < before.rows());
        same_place.filter(alike).or(as_far).or(same_place)
    }

    /// Whether a cell shows what one of another row did, in the same column,
    /// but for its fill and what its rules do.
    pub(crate) fn shows_as(&self, (row, col): (u32, u32), was: &Self, from: u32) -> bool {
        let cells = self.table.get(row, col).zip(was.table.get(from, col));
        cells.is_some_and(|(cell, other)| cell.shows_as(other))
            && self.values.same_cell((row, col), &was.values, from)
    }
}

impl Reused {
    /// What a row was in the layout made before.
    pub(crate) fn row(&self, row: u32) -> Option<OldRow<'_>> {
        let (from, same) = (*self.rows.get(row as usize)?)?;
        let cells = &self.laid.cells;
        let start = cells.partition_point(|cell| cell.row < from);
        let end = cells.partition_point(|cell| cell.row <= from);
        Some(OldRow {
            row: from,
            cells: cells.get(start..end)?,
            changed: self.laid.made.as_deref().filter(|_| !same),
        })
    }
}

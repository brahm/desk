// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The rows of a table that an edit leaves alone keep their layout. Each edit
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
}

/// Keeps the layout of a large table for the next one.
pub(crate) fn keep(laid: &Arc<TableLayout>) {
    if laid.made.is_some() {
        LAID.with_borrow_mut(|kept| {
            kept.retain(|laid| laid.strong_count() > 0);
            kept.push(Arc::downgrade(laid));
        });
    }
}

/// The rows of a layout made before that a new one can take.
pub(crate) struct Reused {
    laid: Arc<TableLayout>,
    /// The row there of each row.
    rows: Vec<Option<u32>>,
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

    /// The rows of the last layout that this one can take.
    pub(crate) fn reused(&self) -> Option<Reused> {
        LAID.with_borrow(|kept| {
            kept.iter().rev().find_map(|laid| {
                let laid = laid.upgrade()?;
                let was = laid.made.as_deref()?;
                let mut rows = self.table.rows_kept(&was.table)?;
                let alike = self.fonts == was.fonts
                    && self.numbers == was.numbers
                    && self.locale == was.locale
                    && self.settings == was.settings
                    && self.styles == was.styles
                    && self.table.header_cols() == was.table.header_cols();
                if !alike {
                    return None;
                }
                for (row, from) in rows.iter_mut().enumerate() {
                    let row = row as u32;
                    *from = from.filter(|from| {
                        // The text of a header looks as its part.
                        self.table.region(row, 0) == was.table.region(*from, 0)
                            && self.table.region(row, u32::MAX) == was.table.region(*from, u32::MAX)
                            && !self.typed.contains(&row)
                            && !was.typed.contains(from)
                            && self.values.same_row(row, &was.values, *from)
                    });
                }
                Some(Reused { laid, rows })
            })
        })
    }
}

impl Reused {
    /// The cells of a row in the layout made before.
    pub(crate) fn row(&self, row: u32) -> Option<&[Arc<CellLayout>]> {
        let from = (*self.rows.get(row as usize)?)?;
        let cells = &self.laid.cells;
        let start = cells.partition_point(|cell| cell.row < from);
        let end = cells.partition_point(|cell| cell.row <= from);
        cells.get(start..end)
    }
}

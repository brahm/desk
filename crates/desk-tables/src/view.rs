// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! What the sidebar and the Inspector show of a sheet of the
//! document: its name, and its tables and charts in the order of the
//! sidebar, each with its name and its outline (NTAB-01 to
//! NTAB-09). It is read from the container of sheets of `desk-model`
//! (D-059) each time the document changes, and changes nothing.

use desk_model::{Document, NodeId, ObjectKind};
use desk_ui::i18n::tr;

/// What an item of a sheet is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum ItemKind {
    /// A table.
    Table,
    /// A chart.
    Chart,
}

/// A table or a chart on a sheet.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct SheetItem {
    /// The object of the document.
    pub id: NodeId,
    /// Its name, unique on the sheet ("Tabela 1").
    pub name: String,
    /// What it is.
    pub kind: ItemKind,
}

impl SheetItem {
    /// Whether the item is a table.
    pub fn is_table(&self) -> bool {
        self.kind == ItemKind::Table
    }
}

/// A sheet: a named canvas with tables and charts (NTAB-01, NTAB-04).
#[derive(Clone, Debug, PartialEq, Default)]
pub(crate) struct Sheet {
    /// The sheet of the document.
    pub id: Option<NodeId>,
    /// Its name, unique in the document ("Planilha 1").
    pub name: String,
    /// Its tables and charts, in the order that the sidebar lists them.
    pub items: Vec<SheetItem>,
}

impl Sheet {
    /// The sheet `id` of a document, or an empty one when it has none.
    pub fn of(document: &Document, id: NodeId) -> Self {
        let Ok(sheet) = document.sheet(id) else {
            return Self::default();
        };
        let items = document
            .sheet_objects(id)
            .into_iter()
            .filter_map(|object| {
                let (kind, name) = match &object.kind {
                    ObjectKind::Table(table) => (ItemKind::Table, table.name.clone()),
                    // A chart goes by its title, as mockup tables/01-window
                    // lists it.
                    ObjectKind::Chart(chart) => {
                        let title = chart.title.clone().filter(|t| !t.trim().is_empty());
                        (ItemKind::Chart, title.unwrap_or_else(|| tr("Chart")))
                    }
                    _ => return None,
                };
                Some(SheetItem {
                    id: object.id,
                    name,
                    kind,
                })
            })
            .collect();
        Self {
            id: Some(id),
            name: sheet.name.clone(),
            items,
        }
    }

    /// How many tables the sheet has.
    pub fn tables(&self) -> usize {
        self.items.iter().filter(|i| i.is_table()).count()
    }

    /// How many charts the sheet has.
    pub fn charts(&self) -> usize {
        self.items.len() - self.tables()
    }
}

/// The sheets of a document, in order, as the view shows them.
pub(crate) fn sheets(document: &Document) -> Vec<Sheet> {
    document
        .sheets()
        .map(|sheets| sheets.iter().map(|s| Sheet::of(document, s.id)).collect())
        .unwrap_or_default()
}

/// How many sheets, tables and charts the document has (NDOC-17).
pub(crate) fn counts(document: &Document) -> (usize, usize, usize) {
    let sheets = sheets(document);
    let tables = sheets.iter().map(Sheet::tables).sum();
    let charts = sheets.iter().map(Sheet::charts).sum();
    (sheets.len(), tables, charts)
}

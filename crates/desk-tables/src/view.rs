// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! What the canvas, the sidebar and the Inspector show of a sheet of the
//! document: its name, and its tables and charts in the order of the
//! sidebar, each with its name, its outline and its place (NTAB-01 to
//! NTAB-09). It is read from the container of sheets of `desk-model`
//! (D-059) each time the document changes, and changes nothing.

use desk_model::sheets::{Outline, object_name};
use desk_model::{Document, NodeId, ObjectKind};

/// What an item of a sheet is.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum ItemKind {
    /// A table, with the outline of its grid.
    Table(Outline),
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
    /// Whether the name shows above the item on the sheet (NTAB-09).
    pub name_shown: bool,
    /// What it is.
    pub kind: ItemKind,
    /// Its top left corner on the sheet, in points.
    pub origin: (f64, f64),
    /// Its width and height on the sheet, in points.
    pub size: (f64, f64),
}

impl SheetItem {
    /// Whether the item is a table.
    pub fn is_table(&self) -> bool {
        matches!(self.kind, ItemKind::Table(_))
    }

    /// Its width and height on the sheet, in points.
    pub fn size(&self) -> (f64, f64) {
        self.size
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
                let (kind, shown) = match &object.kind {
                    ObjectKind::Table(table) => {
                        (ItemKind::Table(Outline::of(table)), table.options.show_name)
                    }
                    ObjectKind::Chart(_) => (ItemKind::Chart, false),
                    _ => return None,
                };
                Some(SheetItem {
                    id: object.id,
                    name: object_name(object).to_owned(),
                    name_shown: shown,
                    kind,
                    origin: (object.frame.x.to_pt(), object.frame.y.to_pt()),
                    size: (object.frame.width.to_pt(), object.frame.height.to_pt()),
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

    /// The width and height that the items of the sheet take from its top
    /// left corner, in points.
    pub fn extent(&self) -> (f64, f64) {
        self.items.iter().fold((0.0, 0.0), |(w, h), item| {
            let (iw, ih) = item.size();
            (w.max(item.origin.0 + iw), h.max(item.origin.1 + ih))
        })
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

// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The sheets of a spreadsheet in ODS (SF-13). The styles, the objects,
//! the tables and the charts are written and read as in ODT; what differs
//! is the body. Each sheet is a `table:table`, whose grid holds the tables
//! of Desk one below the other for other programs, each a named range,
//! and whose `table:shapes` hold the other objects (odf-extensions.md).

use desk_model::{Document, NodeId, Object, ObjectKind, Table};
use desk_odf as odf;

use super::objects::Exporter;

/// The sheets of a spreadsheet, empty, for the objects to fill; none for
/// another document.
pub(super) fn bodies(document: &Document) -> Option<Vec<odf::SheetBody>> {
    let sheets = document.sheets()?;
    Some(
        sheets
            .iter()
            .map(|sheet| odf::SheetBody {
                grid: odf::Table {
                    name: Some(sheet.name.clone()),
                    ..odf::Table::default()
                },
                shapes: Vec::new(),
            })
            .collect(),
    )
}

/// Writes an object of the sheet `sheet`: a table as a named range of the
/// grid, below the tables before it, and another object, already drawn,
/// among the shapes of the sheet. `z` is its place among all the objects
/// of the document, from back to front.
pub(super) fn export_object(
    exporter: &mut Exporter<'_>,
    out: &mut odf::TextDocument,
    object: &Object,
    sheet: NodeId,
    z: usize,
    drawn: impl FnOnce(&mut Exporter<'_>) -> odf::DrawObject,
) {
    let document = exporter.document;
    let (Ok(index), Ok(name)) = (
        document.sheet_index(sheet),
        document.sheet(sheet).map(|s| s.name.clone()),
    ) else {
        return;
    };
    let ObjectKind::Table(table) = &object.kind else {
        let mut drawn = drawn(exporter);
        // A shape of a sheet is on the sheet, which has no pages.
        drawn.anchor = None;
        drawn.anchor_page = None;
        drawn.z_index = Some(z as u32);
        if let Some(body) = out.sheets.as_mut().and_then(|s| s.get_mut(index)) {
            body.shapes.push(drawn);
        }
        return;
    };
    let locale = super::tables::locale(document);
    let mut written = super::tables::export_table(table, &locale, exporter, document);
    let Some(body) = out.sheets.as_mut().and_then(|s| s.get_mut(index)) else {
        return;
    };
    let grid = &mut body.grid;
    // An empty row between two tables, so that they share no cell.
    if !grid.rows.is_empty() {
        grid.rows.push(empty_row());
    }
    let top = grid.rows.len();
    let columns = written.columns.len().max(1);
    if grid.columns.len() < columns {
        grid.columns
            .extend(written.columns.drain(grid.columns.len()..));
    }
    let rows = written.rows.len().max(1);
    grid.rows.append(&mut written.rows);
    while grid.rows.len() < top + rows {
        grid.rows.push(empty_row());
    }
    out.named_ranges.push(odf::NamedRange {
        name: table.name.clone(),
        sheet: name,
        start: (top as u32, 0),
        end: ((top + rows - 1) as u32, (columns - 1) as u32),
        desk: written.desk.take(),
        at: Some((
            odf::Length(object.frame.x.to_pt()),
            odf::Length(object.frame.y.to_pt()),
        )),
        z_index: Some(z as u32),
    });
}

/// A row of one empty cell, as ODF has a row hold one cell at least.
fn empty_row() -> odf::TableRow {
    odf::TableRow {
        style: None,
        cells: vec![odf::TableCell::default()],
    }
}

/// Moves the shapes of the sheets of `source` among its objects anchored
/// to pages, the shapes of sheet `n` to page `n`, for the reader of ODT to
/// read them as it reads those (SF-13).
pub(super) fn shapes_on_pages(source: &odf::TextDocument) -> odf::TextDocument {
    let mut source = source.clone();
    for (index, sheet) in source.sheets.iter_mut().flatten().enumerate() {
        for mut shape in std::mem::take(&mut sheet.shapes) {
            shape.anchor = Some("page".to_owned());
            shape.anchor_page = Some(index as u32 + 1);
            source.page_objects.push(shape);
        }
    }
    source
}

/// Puts on the sheets of `document` the tables of `source`: those of Desk
/// from its named ranges, or, in a file of another program, the cells each
/// sheet uses as one table at its top left, called `table` and a number,
/// as Numbers opens a spreadsheet of Excel. Gives the number of cells
/// with content that no table took: those another program added outside
/// the tables of Desk, and those past the cells a document holds.
pub(super) fn import_tables(
    source: &odf::TextDocument,
    document: &mut Document,
    table: &str,
) -> Result<usize, super::FilterError> {
    let sheets: Vec<(NodeId, String)> = document
        .sheets()
        .map(|s| s.iter().map(|s| (s.id, s.name.clone())).collect())
        .unwrap_or_default();
    let grids = source.sheets.as_deref().unwrap_or_default();
    let by_desk = source.named_ranges.iter().any(|r| r.desk.is_some());
    if !by_desk {
        for ((sheet, _), body) in sheets.iter().zip(grids) {
            let mut grid = body.grid.clone();
            grid.name = Some(format!("{table} 1"));
            grid.desk = None;
            // The cells the sheet uses: the rows and the columns up to the
            // last that holds anything.
            let used = |row: &odf::TableRow| row.cells.iter().rposition(|c| !empty_cell(c));
            let Some(last_row) = grid.rows.iter().rposition(|r| used(r).is_some()) else {
                continue;
            };
            grid.rows.truncate(last_row + 1);
            let columns = grid.rows.iter().filter_map(used).max().unwrap_or(0) + 1;
            grid.columns.truncate(columns);
            for row in &mut grid.rows {
                row.cells.truncate(columns);
            }
            let built = super::tables::import_table(source, &grid);
            let (x, y) = desk_model::FIRST_TABLE_ORIGIN;
            document.place_table(*sheet, built, (x, y), usize::MAX)?;
        }
        return Ok(0);
    }
    let mut ranges: Vec<&odf::NamedRange> = source
        .named_ranges
        .iter()
        .filter(|r| r.desk.is_some())
        .collect();
    ranges.sort_by_key(|r| r.z_index.unwrap_or(u32::MAX));
    // Each table copies the cells of its range, which the cells of one
    // document pay for: many ranges over one large grid would otherwise
    // copy it many times.
    let mut cells_left = odf::MAX_DOCUMENT_CELLS;
    // The columns each table took, by sheet and row, from first to last.
    let mut taken: Vec<Vec<Vec<(usize, usize)>>> = grids
        .iter()
        .map(|b| vec![Vec::new(); b.grid.rows.len()])
        .collect();
    // At most as many tables as sheets: each is an object of the document
    // and an edit of its own, whatever its size.
    for range in ranges.into_iter().take(odf::MAX_SHEETS) {
        // By the name of the sheet in the file, which the document may
        // have changed to keep the names apart.
        let Some(index) = grids
            .iter()
            .position(|b| b.grid.name.as_deref() == Some(range.sheet.as_str()))
        else {
            continue;
        };
        let (Some(body), Some((sheet, _))) = (grids.get(index), sheets.get(index)) else {
            continue;
        };
        let rows = part_of(&body.grid.rows, range.start.0, range.end.0);
        // The table has a cell for each row and column of the range that
        // the grid has, even when the row has no cell there.
        let (first, last) = (range.start.1, range.end.1);
        let width = rows
            .iter()
            .map(|r| part_of(&r.cells, first, last).len())
            .chain([part_of(&body.grid.columns, first, last).len(), 1])
            .max()
            .unwrap_or(1);
        let Some(left) = cells_left.checked_sub(rows.len().max(1) * width) else {
            break;
        };
        cells_left = left;
        let top = range.start.0 as usize;
        for row in taken[index].iter_mut().skip(top).take(rows.len()) {
            row.push((first as usize, last as usize));
        }
        let part = odf::Table {
            name: Some(range.name.clone()),
            desk: range.desk.clone(),
            columns: cut(&body.grid.columns, range.start.1, range.end.1),
            rows: rows
                .iter()
                .map(|row| odf::TableRow {
                    style: row.style.clone(),
                    cells: cut(&row.cells, range.start.1, range.end.1),
                })
                .collect(),
            ..odf::Table::default()
        };
        let built: Table = super::tables::import_table(source, &part);
        let (x, y) = range.at.map_or((0.0, 0.0), |(x, y)| (x.0, y.0));
        let z = range.z_index.map_or(usize::MAX, |z| z as usize);
        document.place_table(*sheet, built, (x, y), z)?;
    }
    Ok(grids
        .iter()
        .zip(&mut taken)
        .flat_map(|(body, taken)| body.grid.rows.iter().zip(taken))
        .map(|(row, taken)| {
            // The spans of the row, sorted and joined where they meet.
            taken.sort_unstable();
            let mut spans: Vec<(usize, usize)> = Vec::new();
            for &(start, last) in taken.iter() {
                match spans.last_mut() {
                    Some(span) if start <= span.1.saturating_add(1) => span.1 = span.1.max(last),
                    _ => spans.push((start, last)),
                }
            }
            let mut spans = spans.into_iter().peekable();
            row.cells
                .iter()
                .enumerate()
                .filter(|&(column, cell)| {
                    while spans.next_if(|&(_, last)| last < column).is_some() {}
                    let taken = spans.peek().is_some_and(|&(start, _)| start <= column);
                    !taken && !empty_cell(cell)
                })
                .count()
        })
        .sum())
}

/// The items from `first` to `last` of the rows or the cells of a grid,
/// as many as there are.
fn part_of<T>(items: &[T], first: u32, last: u32) -> &[T] {
    let (first, last) = (first as usize, (last as usize).saturating_add(1));
    items
        .get(first.min(items.len())..last.min(items.len()))
        .unwrap_or_default()
}

/// A copy of [`part_of`].
fn cut<T: Clone>(items: &[T], first: u32, last: u32) -> Vec<T> {
    part_of(items, first, last).to_vec()
}

/// Whether a cell of a grid holds nothing.
fn empty_cell(cell: &odf::TableCell) -> bool {
    cell.value.is_none() && cell.formula.is_none() && cell.text().is_empty()
}

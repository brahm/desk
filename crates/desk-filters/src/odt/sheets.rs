// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The sheets of a spreadsheet in ODS (SF-13). The styles, the objects,
//! the tables and the charts are written and read as in ODT; what differs
//! is the body. Each sheet is a `table:table`, whose grid holds the tables
//! of Desk one below the other for other programs, each a named range,
//! and whose `table:shapes` hold the other objects (odf-extensions.md).

use std::collections::HashMap;

use desk_model::{Document, NodeId, Object, ObjectKind, Shape};
use desk_odf as odf;

use super::objects::Exporter;

/// The sheets of a spreadsheet, with the comments on them, for the
/// objects to fill; none for another document.
pub(super) fn bodies(document: &Document) -> Option<Vec<odf::SheetBody>> {
    let sheets = document.sheets()?;
    let comments = super::comments::on_surfaces(document);
    Some(
        sheets
            .iter()
            .enumerate()
            .map(|(index, sheet)| odf::SheetBody {
                grid: odf::Table {
                    name: Some(sheet.name.clone()),
                    ..odf::Table::default()
                },
                shapes: Vec::new(),
                annotations: comments.get(&index).cloned().unwrap_or_default(),
            })
            .collect(),
    )
}

/// Writes an object of the sheet `sheet`, already drawn: a table as a
/// named range of the grid, below the tables before it, and another
/// object among the shapes of the sheet. `z` is its place among all the
/// objects of the document, from back to front. A shape without a look
/// stands for a table that has more than its cells and its place, as a
/// title or a lock, and has it: a named range has no place for it.
pub(super) fn export_object(
    exporter: &mut Exporter<'_>,
    out: &mut odf::TextDocument,
    object: &Object,
    sheet: NodeId,
    z: usize,
    mut drawn: odf::DrawObject,
) {
    let document = exporter.document;
    let (Ok(index), Ok(name)) = (
        document.sheet_index(sheet),
        document.sheet(sheet).map(|s| s.name.clone()),
    ) else {
        return;
    };
    let table = match &object.kind {
        ObjectKind::Table(table) => {
            match std::mem::replace(
                &mut drawn.kind,
                odf::DrawKind::Rect {
                    corner_radius: None,
                },
            ) {
                odf::DrawKind::Table(written) => Some((table, written)),
                _ => return,
            }
        }
        _ => None,
    };
    if table.is_none() || drawn.id.is_some() || !is_plain(object) {
        let mut drawn = exporter.captioned(object, drawn, false);
        // A shape of a sheet is on the sheet, which has no pages.
        drawn.anchor = None;
        drawn.anchor_page = None;
        drawn.z_index = Some(z as u32);
        if let Some(body) = out.sheets.as_mut().and_then(|s| s.get_mut(index)) {
            body.shapes.push(drawn);
        }
    }
    let Some((table, mut written)) = table else {
        return;
    };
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
    place_formulas(&mut written.rows, 0, top as i64);
    super::rules::export(
        exporter,
        &mut out.styles,
        table,
        &mut written.rows,
        &name,
        top as u32,
    );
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
        template: written.template.take(),
        at: Some((
            odf::Length(object.frame.x.to_pt()),
            odf::Length(object.frame.y.to_pt()),
        )),
        z_index: Some(z as u32),
    });
}

/// Puts the references of the formulas of a table, which count from its
/// first cell, `cols` columns and `rows` rows away: a sheet of ODF is one
/// grid, and a table is a part of it.
fn place_formulas(table: &mut [odf::TableRow], cols: i64, rows: i64) {
    if (cols, rows) == (0, 0) {
        return;
    }
    let cells = table.iter_mut().flat_map(|row| &mut row.cells);
    for formula in cells.filter_map(|cell| cell.formula.as_mut()) {
        if let Ok(parsed) = desk_formula::Formula::parse_odf(formula) {
            *formula = parsed.placed(cols, rows).to_odf();
        }
    }
}

/// A row of one empty cell, as ODF has a row hold one cell at least.
fn empty_row() -> odf::TableRow {
    odf::TableRow {
        style: None,
        cells: vec![odf::TableCell::default()],
    }
}

/// Whether an object of a sheet has only what it is, its size and its
/// place, as a new one.
fn is_plain(object: &Object) -> bool {
    let shape = ObjectKind::Shape(Shape::Rectangle);
    let new = Object {
        anchor: object.anchor,
        ..Object::new(object.id, shape.clone(), object.frame)
    };
    let object = Object {
        kind: shape,
        ..object.clone()
    };
    object == new
}

/// The rectangle that may stand for a table: the shape, or the object in
/// the frame of its title and its caption.
fn stand_in(shape: &mut odf::DrawObject) -> Option<&mut odf::DrawObject> {
    if matches!(shape.kind, odf::DrawKind::Rect { .. }) {
        return Some(shape);
    }
    shape.captions.as_ref()?;
    let rect = |o: &odf::DrawObject| matches!(o.kind, odf::DrawKind::Rect { .. });
    let paragraphs = match &mut shape.kind {
        odf::DrawKind::Group(members) => return members.iter_mut().find(|o| rect(o)),
        odf::DrawKind::TextBox { paragraphs, .. } => paragraphs,
        _ => return None,
    };
    paragraphs
        .iter_mut()
        .flat_map(|p| &mut p.spans)
        .find_map(|s| match &mut s.field {
            Some(odf::Field::Object(o)) if rect(o) => Some(&mut **o),
            _ => None,
        })
}

/// The sheets of `source` as pages, for the reader of ODT to read what is
/// on sheet `n` as it reads the objects of page `n` (SF-13): the shapes,
/// and the tables. Those of Desk come from its named ranges, each in the
/// shape that stands for it, if one does. In a file of another program,
/// the cells each sheet uses are one table at its top left, called
/// `table` and the number 1, as Numbers opens a spreadsheet of Excel.
/// Gives too the number of cells with content that no table took: those
/// another program added outside the tables of Desk, and those past the
/// cells a document holds.
pub(super) fn on_pages(source: &odf::TextDocument, table: &str) -> (odf::TextDocument, usize) {
    let mut pages = source.clone();
    let mut shapes: Vec<Vec<odf::DrawObject>> = pages
        .sheets
        .take()
        .unwrap_or_default()
        .into_iter()
        .map(|sheet| sheet.shapes)
        .collect();
    let left_out = add_tables(source, &mut shapes, table);
    // The style of a table without a shape, which has what a new object
    // has: without one, ODF leaves no room around it.
    let mut style = odf::Style {
        name: TABLE_STYLE.to_owned(),
        family: odf::Family::Graphic,
        ..odf::Style::default()
    };
    style.properties.graphic.margin = Some(odf::Length(12.0));
    pages.automatic_styles.push(style);
    for (index, shapes) in shapes.into_iter().enumerate() {
        pages
            .page_objects
            .extend(shapes.into_iter().map(|mut shape| {
                shape.anchor = Some("page".to_owned());
                shape.anchor_page = Some(index as u32 + 1);
                shape
            }));
    }
    (pages, left_out)
}

/// The name of the graphic style of the tables that no shape stands for,
/// while a file is read.
const TABLE_STYLE: &str = "desk-table-of-a-sheet";

/// Adds to the `shapes` of each sheet of `source` its tables, and gives
/// the number of cells that no table took, as [`on_pages`] says.
fn add_tables(
    source: &odf::TextDocument,
    shapes: &mut [Vec<odf::DrawObject>],
    table: &str,
) -> usize {
    // A table takes the size of its cells.
    let drawn = |table: odf::Table, (x, y): (f64, f64)| odf::DrawObject {
        style: Some(TABLE_STYLE.to_owned()),
        x: Some(odf::Length(x)),
        y: Some(odf::Length(y)),
        ..odf::DrawObject::new(odf::DrawKind::Table(table))
    };
    let grids = source.sheets.as_deref().unwrap_or_default();
    let by_desk = source.named_ranges.iter().any(|r| r.desk.is_some());
    if !by_desk {
        for (shapes, body) in shapes.iter_mut().zip(grids) {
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
            shapes.push(drawn(grid, desk_model::FIRST_TABLE_ORIGIN));
        }
        return 0;
    }
    let mut ranges: Vec<&odf::NamedRange> = source
        .named_ranges
        .iter()
        .filter(|r| r.desk.is_some())
        .collect();
    ranges.sort_by_key(|r| r.z_index.unwrap_or(u32::MAX));
    // The shapes that may stand for a table, by sheet and place from back
    // to front: no two objects that Desk writes have the same place.
    let mut stand_ins: HashMap<(usize, u32), usize> = HashMap::new();
    for (sheet, shapes) in shapes.iter_mut().enumerate() {
        for (at, shape) in shapes.iter_mut().enumerate() {
            if let Some(z) = shape.z_index.filter(|_| stand_in(shape).is_some()) {
                stand_ins.insert((sheet, z), at);
            }
        }
    }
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
        let (Some(body), Some(shapes)) = (grids.get(index), shapes.get_mut(index)) else {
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
        let mut part = odf::Table {
            name: Some(range.name.clone()),
            desk: range.desk.clone(),
            template: range.template.clone(),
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
        place_formulas(&mut part.rows, -i64::from(first), -i64::from(range.start.0));
        let mut table = drawn(part, range.at.map_or((0.0, 0.0), |(x, y)| (x.0, y.0)));
        table.z_index = range.z_index;
        let stands = range
            .z_index
            .and_then(|z| stand_ins.remove(&(index, z)))
            .and_then(|at| shapes.get_mut(at))
            .and_then(stand_in);
        match stands {
            Some(shape) => {
                shape.kind = table.kind;
                // One that is turned is placed by its center, with the
                // size of the shape.
                if shape.transform.is_none() {
                    (shape.x, shape.y) = (table.x, table.y);
                    (shape.width, shape.height) = (None, None);
                }
            }
            None => shapes.push(table),
        }
    }
    grids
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
        .sum()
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

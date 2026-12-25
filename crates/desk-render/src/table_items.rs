// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The cells and the borders of a table in the display list (TAB-01).

use desk_model::Rgba;

use crate::display::{DisplayList, Item, tagged};
use crate::object_items::moved_lines;
use crate::tags::{self, Path};

/// What a table draws: the fills of its cells, their borders and their
/// text, at a place on the page (TAB-04, TAB-14, TAB-20, TAB-25), each
/// cell an element of the table of `path` in a tagged PDF.
pub(crate) fn table_items(
    table: &desk_model::Table,
    laid: &desk_layout::TableLayout,
    x: f32,
    y: f32,
    path: Option<&Path>,
    order: u32,
) -> Vec<Item> {
    let mut list = DisplayList::default();
    for cell in &laid.cells {
        if let Some(color) = cell.fill {
            let (cx, cy, cw, ch) = cell.rect;
            list.items.push(Item::Rect {
                x: x + cx,
                y: y + cy,
                width: cw,
                height: ch,
                color,
            });
        }
    }
    // The borders, by segment, but those inside merged cells.
    let inside = |r: u32, c: u32, horizontal: bool| {
        table.merges().iter().any(|m| {
            if horizontal {
                r > m.row && r < m.row_end() && c >= m.col && c < m.col_end()
            } else {
                c > m.col && c < m.col_end() && r >= m.row && r < m.row_end()
            }
        })
    };
    let stroke = |b: desk_model::table::Border, a: (f32, f32), z: (f32, f32)| {
        let width = b.width as f32 / 1000.0;
        Item::Stroke {
            points: vec![a, z],
            closed: false,
            width,
            color: b.color,
            dashes: match b.style {
                desk_model::table::LineStyle::Solid => Vec::new(),
                desk_model::table::LineStyle::Dashed => {
                    vec![2.0 * width.max(0.5), 2.0 * width.max(0.5)]
                }
                desk_model::table::LineStyle::Dotted => vec![width.max(0.5), width.max(0.5)],
            },
        }
    };
    for r in 0..=table.rows() {
        for c in 0..table.cols() {
            if let Some(b) = table.h_border(r, c)
                && !inside(r, c, true)
                && b.width > 0
            {
                let yy = y + laid.rows[r as usize];
                list.items.push(stroke(
                    b,
                    (x + laid.col_x(c as usize), yy),
                    (x + laid.col_x(c as usize + 1), yy),
                ));
            }
        }
    }
    for r in 0..table.rows() {
        for c in 0..=table.cols() {
            if let Some(b) = table.v_border(r, c)
                && !inside(r, c, false)
                && b.width > 0
            {
                let xx = x + laid.col_x(c as usize);
                list.items.push(stroke(
                    b,
                    (xx, y + laid.rows[r as usize]),
                    (xx, y + laid.rows[r as usize + 1]),
                ));
            }
        }
    }
    for cell in &laid.cells {
        let (cx, cy, cw, ch) = cell.rect;
        let lines = moved_lines(&cell.lines, x, y);
        let path = path.map(|path| tags::cell(path, table, cell.row, cell.col));
        // An empty cell is one too, so that those after it keep their
        // columns.
        if lines.is_empty() && path.is_some() {
            list.items.push(tagged(path.clone(), order, Vec::new()));
        }
        let path = path.map(|path| (path, order));
        let lines = lines.iter().map(|line| (line, path.clone()));
        if cell.overflow {
            list.items.push(Item::Clipped {
                rect: (x + cx, y + cy, cw, ch),
                items: {
                    let mut inner = DisplayList::default();
                    inner.lines(lines);
                    inner.items
                },
            });
            // The + mark of text that does not fit (TAB-20).
            let (mx, my) = (x + cx + cw - 7.0, y + cy + ch - 7.0);
            let mark = Rgba::rgb(0x77, 0x76, 0x7b);
            list.items.push(Item::Rect {
                x: mx,
                y: my,
                width: 6.0,
                height: 6.0,
                color: Rgba::WHITE,
            });
            list.items.push(Item::Stroke {
                points: vec![
                    (mx, my),
                    (mx + 6.0, my),
                    (mx + 6.0, my + 6.0),
                    (mx, my + 6.0),
                ],
                closed: true,
                width: 0.5,
                color: mark,
                dashes: Vec::new(),
            });
            list.items.push(Item::Rect {
                x: mx + 1.5,
                y: my + 2.75,
                width: 3.0,
                height: 0.5,
                color: mark,
            });
            list.items.push(Item::Rect {
                x: mx + 2.75,
                y: my + 1.5,
                width: 0.5,
                height: 3.0,
                color: mark,
            });
        } else {
            list.lines(lines);
        }
    }
    let name = moved_lines(&laid.name, x, y);
    let path = path.map(|path| (tags::caption(path, 2), order));
    list.lines(name.iter().map(|line| (line, path.clone())));
    // Outline Table Title: a thin line around the name (PXV-15).
    if let Some((nx, ny, nw, nh)) = laid.name_outline {
        let (left, top) = (x + nx + 0.5, y + ny + 0.5);
        let (right, bottom) = (x + nx + nw - 0.5, y + ny + nh - 0.5);
        list.items.push(Item::Stroke {
            points: vec![(left, top), (right, top), (right, bottom), (left, bottom)],
            closed: true,
            width: 1.0,
            color: Rgba::rgb(0, 0, 0),
            dashes: Vec::new(),
        });
    }
    list.items
}

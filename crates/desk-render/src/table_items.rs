// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The cells and the borders of a table in the display list (TAB-01).

use desk_layout::{CellMark, PlacedMark, WARNING_SIDE};
use desk_model::table::MOST_STARS;
use desk_model::{Fill, Length, Rgba, Shape};

use crate::display::{DisplayList, Item, Paint, PathOp, PathStroke, tagged};
use crate::fills::fill_paint;
use crate::object_items::{moved_lines, shape_path};
use crate::tags::{self, Path};

/// The blue of the switches of GNOME, of a checkbox and of a warning, and the
/// gray of the line of an empty checkbox.
const BLUE: Rgba = Rgba::rgb(0x35, 0x84, 0xe4);
const UNCHECKED: Rgba = Rgba::rgb(0x9a, 0x99, 0x96);

/// The red of errors of GNOME.
const ERROR: Rgba = Rgba::rgb(0xe0, 0x1b, 0x24);

/// A triangle filled with a color.
fn triangle([a, b, c]: [(f32, f32); 3], color: Rgba) -> Item {
    Item::Path {
        path: vec![
            PathOp::Move(a.0, a.1),
            PathOp::Line(b.0, b.1),
            PathOp::Line(c.0, c.1),
            PathOp::Close,
        ],
        fill: Some(Paint::Color(color)),
        stroke: None,
    }
}

/// The checkbox or the stars of a cell whose corner is given (T088, T089).
fn mark_items(placed: &PlacedMark, x: f32, y: f32) -> Vec<Item> {
    let (left, top, w, h) = placed.rect;
    let (x, y) = (x + left, y + top);
    let filled = |path, color| Item::Path {
        path,
        fill: Some(Paint::Color(color)),
        stroke: None,
    };
    match placed.mark {
        CellMark::Checkbox(on) => {
            // The line of the box is inside its side.
            let line = h * 0.08;
            let shape = Shape::RoundedRectangle {
                radius: Length::from_pt(f64::from(h) * 0.22),
            };
            let half = line / 2.0;
            let path = shape_path(&shape, x + half, y + half, w - line, h - line);
            let color = if on { BLUE } else { UNCHECKED };
            let stroke = |color, width| {
                Some(PathStroke {
                    width,
                    color,
                    dashes: Vec::new(),
                    brush: None,
                    round: true,
                })
            };
            let mut items = vec![Item::Path {
                path,
                fill: Some(Paint::Color(if on { BLUE } else { Rgba::WHITE })),
                stroke: stroke(color, line),
            }];
            if on {
                let at = |(px, py): (f32, f32)| (x + px * w, y + py * h);
                let [a, b, c] = [(0.26, 0.52), (0.43, 0.7), (0.75, 0.31)].map(at);
                items.push(Item::Path {
                    path: vec![
                        PathOp::Move(a.0, a.1),
                        PathOp::Line(b.0, b.1),
                        PathOp::Line(c.0, c.1),
                    ],
                    fill: None,
                    stroke: stroke(Rgba::WHITE, h * 0.12),
                });
            }
            items
        }
        CellMark::Error(_) => {
            let at = |(px, py): (f32, f32)| (x + px * w, y + py * h);
            // The line and the dot of an exclamation mark.
            let bar = [(0.45, 0.36), (0.55, 0.36), (0.55, 0.68), (0.45, 0.68)].map(at);
            let dot = [(0.45, 0.75), (0.55, 0.75), (0.55, 0.85), (0.45, 0.85)].map(at);
            let block = |[a, b, c, d]: [(f32, f32); 4]| {
                let path = vec![
                    PathOp::Move(a.0, a.1),
                    PathOp::Line(b.0, b.1),
                    PathOp::Line(c.0, c.1),
                    PathOp::Line(d.0, d.1),
                    PathOp::Close,
                ];
                filled(path, Rgba::WHITE)
            };
            let corners = [(0.5, 0.06), (1.0, 0.94), (0.0, 0.94)].map(at);
            vec![triangle(corners, ERROR), block(bar), block(dot)]
        }
        CellMark::Stars(stars) => {
            let star = Shape::star();
            let side = w / MOST_STARS as f32;
            let one = |at: u8| {
                let left = x + side * f32::from(at);
                let part = (stars - f32::from(at)).clamp(0.0, 1.0);
                let inset = side * 0.05;
                let size = side - 2.0 * inset;
                let path = shape_path(&star, left + inset, y + inset, size, size);
                let whole = filled(path, placed.color);
                if part >= 1.0 {
                    return whole;
                }
                if part > 0.0 {
                    return Item::Clipped {
                        rect: (left, y, side * part, h),
                        items: vec![whole],
                    };
                }
                // A dot where a star can go.
                let dot = side * 0.2;
                let middle = (side - dot) / 2.0;
                let path = shape_path(&Shape::Ellipse, left + middle, y + middle, dot, dot);
                let color = Rgba {
                    a: placed.color.a / 3,
                    ..placed.color
                };
                filled(path, color)
            };
            (0..MOST_STARS as u8).map(one).collect()
        }
    }
}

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
        let (cx, cy, width, height) = cell.rect;
        let (x, y) = (x + cx, y + cy);
        match &cell.fill {
            Some(Fill::Color(color)) => list.items.push(Item::Rect {
                x,
                y,
                width,
                height,
                color: *color,
            }),
            // The picture of a cell is cut at its borders.
            Some(fill) => list.items.push(Item::Path {
                path: shape_path(&Shape::Rectangle, x, y, width, height),
                fill: Some(fill_paint(fill.clone(), (x, y, width, height))),
                stroke: None,
            }),
            None => {}
        }
    }
    // The borders, by segment, but those inside merged cells.
    let inside = |r: u32, c: u32, horizontal: bool| {
        table
            .merge_at(r, c)
            .is_some_and(|m| if horizontal { r > m.row } else { c > m.col })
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
        if let Some(mark) = &cell.mark {
            let path = path.as_ref().map(|path| tags::mark(path, mark.mark));
            let items = mark_items(mark, x + cx, y + cy);
            list.items.push(tagged(path, order, items));
        } else if lines.is_empty() && path.is_some() {
            // An empty cell is one too, so that those after it keep their
            // columns.
            list.items.push(tagged(path.clone(), order, Vec::new()));
        }
        if cell.warns {
            let (x, y) = (x + cx, y + cy);
            let corners = [(x, y), (x + WARNING_SIDE, y), (x, y + WARNING_SIDE)];
            list.items.push(triangle(corners, BLUE));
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

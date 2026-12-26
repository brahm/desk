// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The table styles in view, as Pages 15 shows them (PXV-14): small
//! tables drawn in the look of each style, in the popover of the Table
//! button, where a click inserts a table of that style, and in the Table
//! tab of the Format pane, where a click gives the style to the selected
//! table.

use desk_model::table::{Area, Border, Rgba, TableStyle};
use desk_model::{StyleId, Table, TableStyleEntry};
use gtk::prelude::*;

use crate::i18n::{n_, tr};

/// The names of the table styles of a new document, marked for
/// translation; desk_model::table_style::library has them in English.
#[allow(dead_code, reason = "only read by xgettext")]
const NAMES: [&str; 6] = [
    n_("Basic"),
    n_("Plain"),
    n_("Blue"),
    n_("Green"),
    n_("Orange"),
    n_("Striped"),
];

/// The size of a picture of a style, in pixels.
const WIDTH: i32 = 64;
const HEIGHT: i32 = 46;
/// The rows and columns of a picture: one of headers, three of body.
const ROWS: u32 = 4;
const COLUMNS: u32 = 4;

fn rgb(c: Rgba) -> (f64, f64, f64) {
    let part = |v: u8| f64::from(v) / 255.0;
    (part(c.r), part(c.g), part(c.b))
}

/// A small table in the look of a style.
pub fn picture(look: &TableStyle) -> gtk::DrawingArea {
    let area = gtk::DrawingArea::builder()
        .content_width(WIDTH)
        .content_height(HEIGHT)
        .build();
    let mut table = Table::new(ROWS, COLUMNS);
    table.style = look.clone();
    area.set_draw_func(move |_, cr, w, h| {
        let (w, h) = (f64::from(w), f64::from(h));
        let (cw, ch) = (w / f64::from(COLUMNS), h / f64::from(ROWS));
        let x = |col: u32| (f64::from(col) * cw).round().clamp(0.5, w - 0.5);
        let y = |row: u32| (f64::from(row) * ch).round().clamp(0.5, h - 0.5);
        cr.set_source_rgb(1.0, 1.0, 1.0);
        cr.rectangle(0.0, 0.0, w, h);
        cr.fill().ok();
        let cells = Area::between((0, 0), (ROWS - 1, COLUMNS - 1));
        for (row, col) in cells.cells() {
            if let Some(fill) = table.background(row, col) {
                let (r, g, b) = rgb(fill);
                cr.set_source_rgb(r, g, b);
                cr.rectangle(f64::from(col) * cw, f64::from(row) * ch, cw, ch);
                cr.fill().ok();
            }
        }
        cr.set_line_width(1.0);
        let line = |border: Option<Border>, from: (f64, f64), to: (f64, f64)| {
            if let Some(border) = border {
                let (r, g, b) = rgb(border.color);
                cr.set_source_rgb(r, g, b);
                cr.move_to(from.0, from.1);
                cr.line_to(to.0, to.1);
                cr.stroke().ok();
            }
        };
        for row in 0..=ROWS {
            for col in 0..COLUMNS {
                let y = y(row);
                line(table.h_border(row, col), (x(col), y), (x(col + 1), y));
            }
        }
        for row in 0..ROWS {
            for col in 0..=COLUMNS {
                let x = x(col);
                line(table.v_border(row, col), (x, y(row)), (x, y(row + 1)));
            }
        }
    });
    area
}

/// Pictures of styles in a grid of three a line, each with its name for
/// the tooltip and the screen reader, the current one shown as chosen;
/// `pick` runs with the place of the one a click chooses. The table
/// styles and the chart styles show this way (PXV-14, W080).
pub fn pictures(
    label: &str,
    items: Vec<(gtk::Widget, String)>,
    current: Option<usize>,
    pick: impl Fn(usize) + 'static,
) -> gtk::FlowBox {
    let flow = gtk::FlowBox::builder()
        .selection_mode(gtk::SelectionMode::Single)
        .min_children_per_line(3)
        .max_children_per_line(3)
        .homogeneous(true)
        .column_spacing(6)
        .row_spacing(6)
        .activate_on_single_click(true)
        .build();
    flow.update_property(&[gtk::accessible::Property::Label(label)]);
    for (index, (picture, name)) in items.into_iter().enumerate() {
        let child = gtk::FlowBoxChild::new();
        child.set_child(Some(&picture));
        child.set_tooltip_text(Some(&name));
        child.update_property(&[gtk::accessible::Property::Label(&name)]);
        flow.append(&child);
        if current == Some(index) {
            flow.select_child(&child);
        }
    }
    flow.connect_child_activated(move |_, child| {
        if let Ok(index) = usize::try_from(child.index()) {
            pick(index);
        }
    });
    flow
}

/// The table styles of a document as a grid of pictures, the current one
/// shown as chosen; `pick` runs with the style that a click chooses.
pub fn grid(
    styles: &[TableStyleEntry],
    current: Option<StyleId>,
    pick: impl Fn(StyleId) + 'static,
) -> gtk::FlowBox {
    let items = styles
        .iter()
        .map(|s| (picture(&s.look).upcast(), tr(&s.name)))
        .collect();
    let chosen = styles.iter().position(|s| Some(s.id) == current);
    let ids: Vec<StyleId> = styles.iter().map(|s| s.id).collect();
    pictures(&tr("Table Styles"), items, chosen, move |i| {
        if let Some(&id) = ids.get(i) {
            pick(id);
        }
    })
}

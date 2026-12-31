// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! A table drawn with the pointer (TAB-01, KTAB-01, B-346): a drag over the
//! page, the sheet or the slide draws its frame, and its rows and columns are
//! as many as fit in it.

use gtk::gdk;
use gtk::prelude::WidgetExt;

use super::TextEditor;
use super::tables::new_table;
use crate::view::Marquee;

/// The width of a column and the height of a row that count how many the
/// table gets, in points: those of a new table have no less.
const CELL: (f64, f64) = (72.0, 22.73);

/// The least side of a drag that draws a table, in points: a click draws none.
const LEAST: f64 = 6.0;

/// A table being drawn.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct TableDrawing {
    /// The page and the point where the drag started, once it did.
    from: Option<(usize, (f64, f64))>,
    /// The frame drawn so far.
    drawn: Option<Marquee>,
}

/// How many rows and columns fit in a size, in points.
fn cells_in(width: f64, height: f64) -> (u32, u32) {
    let fit = |side: f64, cell: f64| (side / cell).round().max(1.0) as u32;
    let most = desk_model::table::MAX_CELLS;
    (fit(height, CELL.1).min(most), fit(width, CELL.0).min(most))
}

impl TextEditor {
    /// Makes the next drag draw a table.
    pub fn start_table_drawing(&self) {
        self.finish_pen(false);
        self.finish_drawing();
        self.stop_instant_alpha();
        self.leave_story(None);
        self.select_objects(Vec::new());
        self.state.borrow_mut().table_drawing = Some(TableDrawing::default());
        self.view.area().set_cursor_from_name(Some("crosshair"));
        self.focus();
    }

    /// Whether the next drag draws a table.
    pub fn draws_table(&self) -> bool {
        self.state.borrow().table_drawing.is_some()
    }

    /// Takes the pointer and the frame of the table away, and gives the frame.
    pub(super) fn stop_table_drawing(&self) -> Option<Marquee> {
        let drawing = self.state.borrow_mut().table_drawing.take()?;
        self.view.set_marquee(None);
        self.view.area().set_cursor_from_name(None);
        drawing.drawn
    }

    /// Starts to draw at a point of the area. Whether the press is used.
    pub(super) fn press_table_drawing(&self, x: f64, y: f64) -> bool {
        if !self.draws_table() {
            return false;
        }
        let from = self.view.page_at(x, y);
        if let Some(drawing) = self.state.borrow_mut().table_drawing.as_mut() {
            drawing.from = from.map(|(page, x, y)| (page, (x, y)));
        }
        true
    }

    /// Draws to a point of the area: from the point pressed, or with
    /// `outward`, while Alt is held, both ways from it. Whether the drag is
    /// used.
    pub(super) fn drag_table_drawing(&self, x: f64, y: f64, outward: bool) -> bool {
        let Some(TableDrawing { from, .. }) = self.state.borrow().table_drawing else {
            return false;
        };
        let Some((page, start)) = from else {
            return true;
        };
        let Some(to) = self.view.from_area(page, x, y) else {
            return true;
        };
        let from = match outward {
            true => (2.0 * start.0 - to.0, 2.0 * start.1 - to.1),
            false => start,
        };
        let size = ((to.0 - from.0).abs(), (to.1 - from.1).abs());
        let drawn = (size.0 >= LEAST && size.1 >= LEAST).then(|| Marquee {
            page,
            from,
            to,
            cells: cells_in(size.0, size.1),
        });
        if let Some(drawing) = self.state.borrow_mut().table_drawing.as_mut() {
            drawing.drawn = drawn;
        }
        self.view.set_marquee(drawn);
        true
    }

    /// Puts the table drawn in its place, and selects its first cell.
    pub(super) fn end_table_drawing(&self) {
        let Some(drawn) = self.stop_table_drawing() else {
            return;
        };
        let (from, to) = (drawn.from, drawn.to);
        let (width, height) = ((to.0 - from.0).abs(), (to.1 - from.1).abs());
        let mut table = new_table(width, drawn.cells, u32::from(drawn.cells.0 > 1));
        for row in 0..drawn.cells.0 {
            table.set_height(row, (height / f64::from(drawn.cells.0) * 1000.0) as u32);
        }
        self.document().table_styles().dress(&mut table, None);
        let first = (table.header_rows(), 0);
        let middle = ((from.0 + to.0) / 2.0, (from.1 + to.1) / 2.0);
        let at = Some((drawn.page, middle.0, middle.1));
        self.add_table(table, at, first, "Insert Table", |_| Ok(()));
    }

    /// Escape draws no table. Whether the key is used.
    pub(super) fn table_drawing_key(&self, key: gdk::Key) -> bool {
        key == gdk::Key::Escape && self.draws_table() && {
            self.stop_table_drawing();
            true
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::surfaces_test::{changes, last, on_every_surface};
    use super::*;

    /// B-346, T051 and S122 (B-122-rows-columns-bars AC-25): a drag draws a
    /// table on a page, a sheet and a slide.
    #[test]
    fn t051_s122_a_table_is_drawn_with_the_pointer() {
        crate::with_gtk(|| {
            on_every_surface(|editor, surface| {
                let area = |x, y| editor.view.to_area(0, x, y).unwrap();
                let draw = |from: (f64, f64), to: (f64, f64), outward| {
                    let (x, y) = area(from.0, from.1);
                    assert!(editor.press_table_drawing(x, y), "on a {surface}");
                    let (x, y) = area(to.0, to.1);
                    assert!(editor.drag_table_drawing(x, y, outward), "on a {surface}");
                    editor.end_table_drawing();
                };
                let count = || editor.document().objects().iter().count();
                let before = count();
                // Without the command, a press is for what is under it.
                assert!(!editor.press_table_drawing(0.0, 0.0));
                editor.start_table_drawing();
                changes(editor, surface, || {
                    draw((100.0, 100.0), (316.0, 214.0), false)
                });
                assert!(!editor.draws_table());
                let id = last(editor);
                let table = editor.table_of(id).unwrap();
                assert_eq!((table.rows(), table.cols()), (5, 3), "on a {surface}");
                assert_eq!(editor.selected_cells().unwrap().focus, (1, 0));
                let state = editor.state.borrow();
                let (page, placed) = super::super::objects::find(&state.layout, id).unwrap();
                let (x, y, right, bottom) = placed.bounds();
                drop(state);
                assert_eq!(page, 0);
                let near = |a: f32, b: f32| (a - b).abs() < 1.5;
                let there = near(x, 100.0) && near(y, 100.0);
                let there = there && near(right, 316.0) && near(bottom, 214.0);
                assert!(there, "on a {surface}: {x} {y} {right} {bottom}");
                // Both ways from the point pressed, up and to the left.
                editor.start_table_drawing();
                draw((300.0, 350.0), (228.0, 327.0), true);
                let table = editor.table_of(last(editor)).unwrap();
                assert_eq!((table.rows(), table.cols()), (2, 2), "on a {surface}");
                // A click and Escape draw nothing.
                editor.start_table_drawing();
                draw((200.0, 300.0), (201.0, 300.0), false);
                editor.start_table_drawing();
                assert!(editor.table_drawing_key(gdk::Key::Escape));
                assert!(!editor.draws_table());
                assert!(!editor.table_drawing_key(gdk::Key::Escape));
                assert_eq!(count(), before + 2, "on a {surface}");
            });
        });
    }
}

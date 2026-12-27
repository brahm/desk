// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! A table or a chart drawn with the pointer (TAB-01, KTAB-01, B-346, GRF-03,
//! KGRF-01): a drag over the page, the sheet or the slide draws its frame. The
//! rows and columns of a table are as many as fit in it.

use desk_model::Frame;
use desk_model::chart::Chart;
use gtk::gdk;
use gtk::prelude::WidgetExt;

use super::TextEditor;
use super::tables::new_table;
use crate::chart_types::ChartType;
use crate::view::Marquee;

/// The width of a column and the height of a row that count how many the
/// table gets, in points: those of a new table have no less.
const CELL: (f64, f64) = (72.0, 22.73);

/// The least side of a drag that draws one, in points: a click draws none.
const LEAST: f64 = 6.0;

/// A table or a chart being drawn.
#[derive(Debug, Default)]
pub(super) struct FrameDrawing {
    /// The chart; none for a table.
    chart: Option<Chart>,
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
        self.start_drawing_frame(None);
    }

    /// Makes the next drag draw a chart of a type, of the cells that are
    /// selected now or of the sample data, in the look of a chart style.
    pub fn start_chart_drawing(&self, of: ChartType, style: Option<usize>) {
        let page = self.view.current_page().unwrap_or(0);
        let (chart, _) = self.new_chart(of, style, page, Frame::default());
        self.start_drawing_frame(Some(chart));
    }

    fn start_drawing_frame(&self, chart: Option<Chart>) {
        self.finish_pen(false);
        self.finish_drawing();
        self.stop_instant_alpha();
        self.leave_story(None);
        self.select_objects(Vec::new());
        self.state.borrow_mut().frame_drawing = Some(FrameDrawing {
            chart,
            ..FrameDrawing::default()
        });
        self.view.area().set_cursor_from_name(Some("crosshair"));
        self.focus();
    }

    /// Whether the next drag draws a table or a chart.
    pub fn draws_frame(&self) -> bool {
        self.state.borrow().frame_drawing.is_some()
    }

    /// Takes the pointer and the frame away, and gives the frame with the
    /// chart to put in it.
    pub(super) fn stop_frame_drawing(&self) -> Option<(Marquee, Option<Chart>)> {
        let drawing = self.state.borrow_mut().frame_drawing.take()?;
        self.view.set_marquee(None);
        self.view.area().set_cursor_from_name(None);
        Some((drawing.drawn?, drawing.chart))
    }

    /// Starts to draw at a point of the area. Whether the press is used.
    pub(super) fn press_frame_drawing(&self, x: f64, y: f64) -> bool {
        if !self.draws_frame() {
            return false;
        }
        let from = self.view.page_at(x, y);
        if let Some(drawing) = self.state.borrow_mut().frame_drawing.as_mut() {
            drawing.from = from.map(|(page, x, y)| (page, (x, y)));
        }
        true
    }

    /// Draws to a point of the area: from the point pressed, or with
    /// `outward`, while Alt is held, both ways from it. Whether the drag is
    /// used.
    pub(super) fn drag_frame_drawing(&self, x: f64, y: f64, outward: bool) -> bool {
        let state = self.state.borrow();
        let Some(drawing) = state.frame_drawing.as_ref() else {
            return false;
        };
        let (from, is_table) = (drawing.from, drawing.chart.is_none());
        drop(state);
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
            cells: if is_table {
                cells_in(size.0, size.1)
            } else {
                (0, 0)
            },
        });
        if let Some(drawing) = self.state.borrow_mut().frame_drawing.as_mut() {
            drawing.drawn = drawn;
        }
        self.view.set_marquee(drawn);
        true
    }

    /// Puts the table drawn in its place, and selects its first cell, or puts
    /// the chart there.
    pub(super) fn end_frame_drawing(&self) {
        let Some((drawn, chart)) = self.stop_frame_drawing() else {
            return;
        };
        let (from, to) = (drawn.from, drawn.to);
        let (width, height) = ((to.0 - from.0).abs(), (to.1 - from.1).abs());
        if let Some(chart) = chart {
            let frame = Frame::from_pt(from.0.min(to.0), from.1.min(to.1), width, height);
            self.add_chart(chart, drawn.page, frame);
            return;
        }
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

    /// Escape draws nothing. Whether the key is used.
    pub(super) fn frame_drawing_key(&self, key: gdk::Key) -> bool {
        key == gdk::Key::Escape && self.draws_frame() && {
            self.stop_frame_drawing();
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
                    assert!(editor.press_frame_drawing(x, y), "on a {surface}");
                    let (x, y) = area(to.0, to.1);
                    assert!(editor.drag_frame_drawing(x, y, outward), "on a {surface}");
                    editor.end_frame_drawing();
                };
                let count = || editor.document().objects().iter().count();
                let before = count();
                // Without the command, a press is for what is under it.
                assert!(!editor.press_frame_drawing(0.0, 0.0));
                editor.start_table_drawing();
                changes(editor, surface, || {
                    draw((100.0, 100.0), (316.0, 214.0), false)
                });
                assert!(!editor.draws_frame());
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
                assert!(editor.frame_drawing_key(gdk::Key::Escape));
                assert!(!editor.draws_frame());
                assert!(!editor.frame_drawing_key(gdk::Key::Escape));
                assert_eq!(count(), before + 2, "on a {surface}");
            });
        });
    }

    /// T117, S129 (GRF-03, KGRF-01, C5-chart-panes AC-48): a drag draws a
    /// chart of the type chosen, on a page, a sheet and a slide.
    #[test]
    fn t117_s129_a_chart_is_drawn_with_the_pointer() {
        crate::with_gtk(|| {
            on_every_surface(|editor, surface| {
                let of = ChartType::from_action("bar-3d").unwrap();
                editor.start_chart_drawing(of, Some(1));
                let area = |x, y| editor.view.to_area(0, x, y).unwrap();
                changes(editor, surface, || {
                    let (x, y) = area(310.0, 250.0);
                    assert!(editor.press_frame_drawing(x, y));
                    let (x, y) = area(100.0, 120.0);
                    assert!(editor.drag_frame_drawing(x, y, false));
                    editor.end_frame_drawing();
                    assert_eq!(editor.selected_objects(), [last(editor)], "on a {surface}");
                });
                assert!(!editor.draws_frame());
                let id = last(editor);
                let chart = editor.chart_of(id).unwrap();
                assert_eq!(ChartType::of(&chart), of, "on a {surface}");
                assert!(editor.chart_styles()[1].look.fits(&chart), "on a {surface}");
                let state = editor.state.borrow();
                let (_, placed) = super::super::objects::find(&state.layout, id).unwrap();
                let near = |a: f32, b: f32| (a - b).abs() < 1.5;
                let (x, y, right, bottom) = placed.bounds();
                let there = near(x, 100.0) && near(y, 120.0);
                let there = there && near(right, 310.0) && near(bottom, 250.0);
                assert!(there, "on a {surface}: {x} {y} {right} {bottom}");
            });
        });
    }

    /// T117: a chart drawn on a sheet shows the cells that were selected.
    #[test]
    fn t117_a_chart_drawn_on_a_sheet_shows_the_cells() {
        crate::with_gtk(|| {
            let document = desk_model::Document::new_spreadsheet("Sheet 1", "Table 1");
            let editor = TextEditor::new(&crate::view::DocumentView::new(), document);
            let table = editor.document().objects().iter().next().unwrap().id;
            editor.select_cell(table, (1, 0));
            assert!(editor.paste_in_cells("5"));
            editor.start_chart_drawing(desk_model::chart::ChartKind::Column.into(), None);
            let (x, y) = editor.view.to_area(0, 300.0, 300.0).unwrap();
            assert!(editor.press_frame_drawing(x, y));
            let (x, y) = editor.view.to_area(0, 500.0, 450.0).unwrap();
            assert!(editor.drag_frame_drawing(x, y, false));
            editor.end_frame_drawing();
            let chart = editor.chart_of(last(&editor)).unwrap();
            assert!(chart.cells.is_some());
        });
    }
}

// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The reference tabs of a table: the letters of its columns over it and
//! the numbers of its rows beside it, which formulas use, with those of the
//! selected cells lit (T058, NTAB-07). The view draws them over the sheet
//! as mockup `tables/01-window` does, with the range outlined and the cell
//! where it started left clear.

use desk_model::table::{Area, CellRef};

use crate::geometry::PageRect;

/// The height of the bar of letters over a table, and the gap under it, in
/// points.
pub(crate) const COLUMN_TAB: f64 = 15.0;
/// The narrowest bar of numbers beside a table, in points.
const ROW_TAB: f64 = 18.0;
/// The gap between a bar and the table.
const GAP: f64 = 1.5;
/// The size of the letters and the numbers.
const FONT_SIZE: f64 = 8.25;

/// The left, top, right and bottom of a box, in points on the page.
type Box = (f64, f64, f64, f64);

/// The tabs of a table on a page, in points.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct ReferenceTabs {
    /// The page it is on.
    pub page: usize,
    /// The left and the right edge of each column.
    pub columns: Vec<(f64, f64)>,
    /// The top and the bottom edge of each row.
    pub rows: Vec<(f64, f64)>,
    /// The cells selected.
    pub lit: Area,
    /// Their box.
    pub range: Box,
    /// The box of the cell where the selection started.
    pub start: Box,
}

impl ReferenceTabs {
    /// How wide the bar of numbers is, with its gap: enough for the number
    /// of the last row.
    fn row_tab(&self) -> f64 {
        let digits = self.rows.len().to_string().len();
        ROW_TAB.max(6.0 + 5.0 * digits as f64)
    }

    /// The cells of the table, without the bars.
    fn grid(&self) -> Option<Box> {
        let left = self.columns.iter().map(|c| c.0).reduce(f64::min)?;
        let right = self.columns.iter().map(|c| c.1).reduce(f64::max)?;
        Some((left, self.rows.first()?.0, right, self.rows.last()?.1))
    }

    /// Whether a point of the page is on one of the bars.
    pub fn contains(&self, x: f64, y: f64) -> bool {
        let Some((left, top, right, bottom)) = self.grid() else {
            return false;
        };
        let over = (left..right).contains(&x) && (top - COLUMN_TAB..top).contains(&y);
        let beside = (left - self.row_tab()..left).contains(&x) && (top..bottom).contains(&y);
        over || beside
    }

    /// Draws them, and the cells selected, on the page at `rect`.
    pub fn draw(&self, cr: &gtk::cairo::Context, rect: &PageRect, scale: f64) {
        let Some((left, top, right, bottom)) = self.grid() else {
            return;
        };
        let columns = self.lit.col as usize..self.lit.col_end() as usize;
        let rows = self.lit.row as usize..self.lit.row_end() as usize;
        let row_tab = self.row_tab();
        cr.save().ok();
        cr.translate(rect.x, rect.y);
        cr.scale(scale, scale);
        // The other cells of the range, tinted.
        let fill = |(x0, y0, x1, y1): Box| cr.rectangle(x0, y0, x1 - x0, y1 - y0);
        cr.set_source_rgba(0.21, 0.52, 0.89, 0.14);
        cr.set_fill_rule(gtk::cairo::FillRule::EvenOdd);
        fill(self.range);
        fill(self.start);
        cr.fill().ok();
        cr.set_fill_rule(gtk::cairo::FillRule::Winding);
        cr.set_source_rgb(0.21, 0.52, 0.89);
        cr.set_line_width(1.5);
        fill(self.range);
        cr.stroke().ok();
        // The bars.
        cr.set_source_rgb(0.902, 0.910, 0.933);
        fill((left, top - COLUMN_TAB, right, top - GAP));
        fill((left - row_tab, top, left - GAP, bottom));
        cr.fill().ok();
        cr.set_source_rgb(0.706, 0.800, 0.925);
        for &(x0, x1) in &self.columns[columns] {
            fill((x0, top - COLUMN_TAB, x1, top - GAP));
        }
        for &(y0, y1) in &self.rows[rows] {
            fill((left - row_tab, y0, left - GAP, y1));
        }
        cr.fill().ok();
        cr.set_source_rgb(0.33, 0.33, 0.36);
        cr.select_font_face(
            "Adwaita Sans",
            gtk::cairo::FontSlant::Normal,
            gtk::cairo::FontWeight::Normal,
        );
        cr.set_font_size(FONT_SIZE);
        // Only the tabs in sight: a table has thousands of rows.
        let (_, first, _, last) =
            cr.clip_extents()
                .unwrap_or((f64::MIN, f64::MIN, f64::MAX, f64::MAX));
        for (column, &(x0, x1)) in self.columns.iter().enumerate() {
            let name = CellRef::column_name(column as u32);
            centered(cr, &name, (x0 + x1) / 2.0, top - (COLUMN_TAB + GAP) / 2.0);
        }
        for (row, &(y0, y1)) in self.rows.iter().enumerate() {
            if y1 >= first && y0 <= last {
                let number = (row + 1).to_string();
                centered(cr, &number, left - (row_tab + GAP) / 2.0, (y0 + y1) / 2.0);
            }
        }
        cr.restore().ok();
    }
}

/// Draws text centered on a point.
fn centered(cr: &gtk::cairo::Context, text: &str, x: f64, y: f64) {
    if let (Ok(text_size), Ok(font)) = (cr.text_extents(text), cr.font_extents()) {
        cr.move_to(
            x - text_size.width() / 2.0 - text_size.x_bearing(),
            y + (font.ascent() - font.descent()) / 2.0,
        );
        cr.show_text(text).ok();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ntab_07_the_bars_are_over_and_beside_the_cells() {
        let tabs = ReferenceTabs {
            page: 0,
            columns: vec![(36.0, 108.0), (108.0, 180.0)],
            rows: vec![(50.0, 64.0), (64.0, 78.0)],
            lit: Area {
                row: 0,
                col: 0,
                rows: 1,
                cols: 1,
            },
            range: (36.0, 50.0, 108.0, 64.0),
            start: (36.0, 50.0, 108.0, 64.0),
        };
        assert!(tabs.contains(40.0, 40.0), "the letter A");
        assert!(tabs.contains(25.0, 60.0), "the number 1");
        assert!(!tabs.contains(40.0, 60.0), "the cell A1");
        assert!(!tabs.contains(25.0, 40.0), "the corner has no tab");
        assert!(!tabs.contains(40.0, 30.0), "above the letters");
        let long = ReferenceTabs {
            rows: vec![(0.0, 1.0); 10_000],
            ..tabs.clone()
        };
        assert!(long.row_tab() > tabs.row_tab());
    }
}

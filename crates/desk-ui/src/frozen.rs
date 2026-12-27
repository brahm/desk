// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The headers of a table that stay in sight while its sheet scrolls, as
//! Freeze Header Rows and Freeze Header Columns of Numbers 16.0 keep them
//! (T055, B-122). The view draws them again at the edge of what is in
//! sight, over the cells that go under them, and takes a point there to
//! the header it shows.

use crate::reference_tabs::Box;

/// A table with headers that stay, in points on its page.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct FrozenTable {
    /// The page it is on.
    pub page: usize,
    /// Its cells.
    pub grid: Box,
    /// The bottom of its header rows, when they stay.
    pub rows: Option<f64>,
    /// The edge of its header columns next to the body, when they stay.
    pub columns: Option<f64>,
    /// Whether the columns go from the right to the left.
    pub rtl: bool,
}

/// How much of the cells next to the headers goes with them, in points: the
/// other half of the line between them.
const LINE: f64 = 1.0;

/// What is drawn again: a part of the page, and how far from its place.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Strip {
    /// The part of the page, with the bars around the table.
    pub part: Box,
    /// How far to the right and down it is drawn.
    pub by: (f64, f64),
}

fn holds((x0, y0, x1, y1): Box, (x, y): (f64, f64)) -> bool {
    (x0..x1).contains(&x) && (y0..y1).contains(&y)
}

impl Strip {
    /// Where it is drawn.
    pub fn shown(&self) -> Box {
        let ((x0, y0, x1, y1), (dx, dy)) = (self.part, self.by);
        (x0 + dx, y0 + dy, x1 + dx, y1 + dy)
    }
}

/// How far to the right and down the part of a page drawn at a point is from
/// its place: the last strip drawn there is on top.
pub(crate) fn shift_under(strips: &[Strip], at: (f64, f64)) -> (f64, f64) {
    let on_top = strips.iter().rfind(|strip| holds(strip.shown(), at));
    on_top.map_or((0.0, 0.0), |strip| strip.by)
}

/// How far a point of the page is drawn from its place.
pub(crate) fn shift_of(strips: &[Strip], at: (f64, f64)) -> (f64, f64) {
    let drawn = strips.iter().rfind(|strip| holds(strip.part, at));
    drawn.map_or((0.0, 0.0), |strip| strip.by)
}

impl FrozenTable {
    /// The headers that left `sight`, a part of the page, and are drawn at
    /// its edge as long as the table is in sight. `around` is the room of
    /// the bars at the left, over and after the table.
    pub fn strips(&self, sight: Box, (left, over, after): (f64, f64, f64)) -> Vec<Strip> {
        let (x0, y0, x1, y1) = self.grid;
        let down = self
            .rows
            .map_or(0.0, |end| (sight.1 + over - y0).min(y1 - end).max(0.0));
        let across = self.columns.map_or(0.0, |edge| {
            if self.rtl {
                -(x1 - sight.2).min(edge - x0).max(0.0)
            } else {
                (sight.0 + left - x0).min(x1 - edge).max(0.0)
            }
        });
        let whole = (x0 - left, y0 - over, x1 + after, y1 + after);
        let rows = (whole.0, whole.1, whole.2, self.rows.unwrap_or(y0) + LINE);
        let edge = self.columns.unwrap_or(x0);
        let columns = if self.rtl {
            (edge - LINE, whole.1, whole.2, whole.3)
        } else {
            (whole.0, whole.1, edge + LINE, whole.3)
        };
        let corner = (columns.0, rows.1, columns.2, rows.3);
        let (down_moves, across_moves) = (down > 0.0, across != 0.0);
        [
            (down_moves, rows, (0.0, down)),
            (across_moves, columns, (across, 0.0)),
            (down_moves && across_moves, corner, (across, down)),
        ]
        .into_iter()
        .filter_map(|(shows, part, by)| shows.then_some(Strip { part, by }))
        .collect()
    }

    /// How much the headers hide of the cells of the body, at the left, over
    /// and at the right of them, when they stay.
    pub fn covers(&self, at: (f64, f64)) -> (f64, f64, f64) {
        let (x0, y0, x1, _) = self.grid;
        let below = self.rows.filter(|end| holds(self.grid, at) && at.1 >= *end);
        let beside = self.columns.filter(|edge| {
            let body = if self.rtl {
                at.0 < *edge
            } else {
                at.0 >= *edge
            };
            holds(self.grid, at) && body
        });
        let over = below.map_or(0.0, |end| end - y0);
        let side = beside.unwrap_or(if self.rtl { x1 } else { x0 });
        if self.rtl {
            (0.0, over, x1 - side)
        } else {
            (side - x0, over, 0.0)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn table(rtl: bool) -> FrozenTable {
        FrozenTable {
            page: 0,
            grid: (100.0, 100.0, 500.0, 1100.0),
            rows: Some(130.0),
            columns: Some(if rtl { 440.0 } else { 160.0 }),
            rtl,
        }
    }

    /// T055 (AC-17): the headers move only while they are out of sight, and
    /// not beyond the table.
    #[test]
    fn t055_the_headers_stay_at_the_edge_of_what_is_in_sight() {
        let bars = (24.0, 20.0, 22.0);
        let shown = |rtl, sight| table(rtl).strips(sight, bars);
        assert_eq!(shown(false, (0.0, 0.0, 400.0, 300.0)), []);
        // Down: the letters and the header row at the top.
        let down = shown(false, (0.0, 400.0, 400.0, 700.0));
        assert_eq!(down.len(), 1);
        assert_eq!(down[0].shown(), (76.0, 400.0, 522.0, 451.0));
        // Both ways: the corner over the other two.
        let both = shown(false, (200.0, 400.0, 600.0, 700.0));
        assert_eq!(both.len(), 3);
        assert_eq!(both[2].shown(), (200.0, 400.0, 285.0, 451.0));
        // A point of each is one of the headers.
        assert_eq!(shift_under(&both, (230.0, 430.0)), (124.0, 320.0));
        assert_eq!(shift_under(&both, (400.0, 430.0)), (0.0, 320.0));
        assert_eq!(shift_under(&both, (230.0, 600.0)), (124.0, 0.0));
        assert_eq!(shift_under(&both, (400.0, 600.0)), (0.0, 0.0));
        assert_eq!(shift_of(&both, (110.0, 110.0)), (124.0, 320.0));
        assert_eq!(shift_of(&both, (400.0, 110.0)), (0.0, 320.0));
        assert_eq!(shift_of(&both, (400.0, 600.0)), (0.0, 0.0));
        // The end of the table takes its headers along.
        let end = shown(false, (0.0, 1090.0, 400.0, 1400.0));
        assert_eq!(end[0].by, (0.0, 970.0));
        // From the right to the left, they stay at the right.
        let rtl = shown(true, (0.0, 0.0, 300.0, 300.0));
        assert_eq!(rtl.len(), 1);
        assert_eq!(rtl[0].shown(), (239.0, 80.0, 322.0, 1122.0));
        assert_eq!(table(false).covers((300.0, 500.0)), (60.0, 30.0, 0.0));
        assert_eq!(table(true).covers((300.0, 500.0)), (0.0, 30.0, 60.0));
        assert_eq!(table(false).covers((110.0, 110.0)), (0.0, 0.0, 0.0));
    }
}

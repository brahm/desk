// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! What a table shows while its cells are selected, as mockup
//! `tables/522-table-bars` draws it: the letters of its columns over it and
//! the numbers of its rows beside it, which formulas use, with those of the
//! selected cells lit (T058, NTAB-07); a round button at each corner, which
//! selects and moves the table or adds rows and columns; and dots on the
//! range, which extend it and fill the cells beside it (B-122). The view
//! draws them over the page, as big at any zoom, and the editor asks here
//! which of them is under a point.

use std::f64::consts::{FRAC_PI_2, FRAC_PI_4, PI};
use std::rc::Rc;

use desk_model::table::{Area, CellRef, Rgba};
use gtk::cairo::Context;

use crate::geometry::PageRect;

/// The height of the bar of letters over a table, with the gap under it, in
/// pixels, as every size here.
const COLUMN_TAB: f64 = 20.0;
/// The narrowest bar of numbers beside a table, with its gap.
const ROW_TAB: f64 = 24.0;
/// The gap between a bar and the table.
const GAP: f64 = 2.0;
/// The size of the letters and the numbers.
const FONT_SIZE: f64 = 11.0;
/// The radius of the round buttons, and how far the middle of one is from
/// the corner of the table.
const BUTTON: f64 = 9.0;
const BUTTON_AWAY: f64 = 13.0;
/// The radius of the dots, and how near a press takes one.
const DOT: f64 = 4.5;
const DOT_REACH: f64 = 7.0;
/// How near the edge of a letter or a number a press takes the edge.
const EDGE_REACH: f64 = 4.0;
/// The room of the arrow that opens the menu of a letter or a number, and
/// the least that is left for the name beside it.
const ARROW: f64 = 11.0;
/// The side of the sample of the color of a series, and its gap before it.
const SAMPLE: f64 = 10.0;
const SAMPLE_GAP: f64 = 5.0;
/// The accent color of GNOME.
const ACCENT: (f64, f64, f64) = (0.21, 0.52, 0.89);

/// The left, top, right and bottom of a box, in points on the page.
pub(crate) type Box = (f64, f64, f64, f64);

/// How far a table draws its name up from it, in points, for the letters of
/// its columns at `scale` pixels per point.
pub(crate) fn raise(scale: f64) -> f64 {
    COLUMN_TAB / scale
}

/// A part of what a table shows around its cells.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Part {
    /// The button that selects the table and moves it.
    Table,
    /// The button that adds columns, and takes them.
    AddColumns,
    /// The button that adds rows, and takes them.
    AddRows,
    /// The button that does both.
    AddBoth,
    /// The letter of a column.
    Column(u32),
    /// The number of a row.
    Row(u32),
    /// The arrow in the letter of a column, which opens its menu.
    ColumnMenu(u32),
    /// The arrow by the number of a row.
    RowMenu(u32),
    /// The edge after a column, which resizes it.
    ColumnEdge(u32),
    /// The edge under a row.
    RowEdge(u32),
    /// The dot at the top left corner of the range.
    Start,
    /// The dot at its bottom right corner.
    End,
    /// The yellow dot, which fills the cells beside the range.
    Fill,
}

impl Part {
    /// The column or the row that the pointer is on the name of.
    fn name(self) -> Option<(bool, u32)> {
        match self {
            Part::Column(index) | Part::ColumnMenu(index) => Some((false, index)),
            Part::Row(index) | Part::RowMenu(index) => Some((true, index)),
            _ => None,
        }
    }
}

/// The side of the range with the yellow dot: under the pointer, or below
/// (NS-1110).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Side {
    /// Below.
    #[default]
    Bottom,
    /// Above.
    Top,
    /// At the left.
    Left,
    /// At the right.
    Right,
}

/// The samples of the colors of the series that a table holds, which is that of
/// the data of a chart: it has no round buttons and no dots
/// (C5-chart-data AC-4).
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Samples {
    /// Whether the rows are the series, and not the columns.
    pub rows: bool,
    /// The color of each, from the one after the names; none for one that is
    /// not drawn, as the x values.
    pub colors: Vec<Option<Rgba>>,
}

/// The series of the chart whose cells are being chosen, in the table that shows
/// its tabs: nothing is selected in it, and it has no round buttons and no dots
/// (C5-chart-references AC-6).
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Plotted {
    /// Whether the rows are the series, and not the columns.
    pub rows: bool,
    /// The lines that are series: where each is, its color and which series.
    pub lines: Vec<(u32, Rgba, usize)>,
}

/// The tabs of a table on a page, in points.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct ReferenceTabs {
    /// The page it is on.
    pub page: usize,
    /// The left and the right edge of each column.
    pub columns: Vec<(f64, f64)>,
    /// The top and the bottom edge of each row.
    pub rows: Vec<(f64, f64)>,
    /// Whether the columns go from the right to the left.
    pub rtl: bool,
    /// The cells selected.
    pub lit: Area,
    /// The cells selected in other places, which leave the first with no dots.
    pub others: Vec<Area>,
    /// The box of the first ones.
    pub range: Box,
    /// The box of the cell where the selection started.
    pub start: Box,
    /// Whether the text of the cell is being edited, which has no dots.
    pub typing: bool,
    /// The part under the pointer.
    pub hover: Option<Part>,
    /// Where the yellow dot is.
    pub side: Side,
    /// What a drag would leave: the outline of the cells, or a line where
    /// one goes.
    pub hint: Option<Box>,
    /// The colors of its series, for the table of the data of a chart.
    pub samples: Option<Rc<Samples>>,
    /// The series of a chart, while its cells are being chosen.
    pub plotted: Option<Plotted>,
}

impl ReferenceTabs {
    /// The room of the bars at the left, over and after the table, in points.
    pub fn around_grid(&self, scale: f64) -> (f64, f64, f64) {
        let sizes = (self.row_tab(), COLUMN_TAB, BUTTON_AWAY + BUTTON);
        (sizes.0 / scale, sizes.1 / scale, sizes.2 / scale)
    }

    /// How wide the bar of numbers is, with its gap, in pixels: enough for
    /// the number of the last row.
    fn row_tab(&self) -> f64 {
        let digits = self.rows.len().to_string().len();
        ROW_TAB.max(8.0 + 6.7 * digits as f64) + self.sample_room()
    }

    /// The room of the samples in the bar of numbers.
    fn sample_room(&self) -> f64 {
        let has = self.samples.as_ref().is_some_and(|samples| samples.rows);
        if has { SAMPLE_GAP + SAMPLE } else { 0.0 }
    }

    /// The cells of the table, without the bars.
    pub fn grid(&self) -> Option<Box> {
        let left = self.columns.iter().map(|c| c.0).reduce(f64::min)?;
        let right = self.columns.iter().map(|c| c.1).reduce(f64::max)?;
        Some((left, self.rows.first()?.0, right, self.rows.last()?.1))
    }

    /// The middle of each round button.
    fn buttons(&self, scale: f64) -> Option<[(Part, (f64, f64)); 4]> {
        if self.samples.is_some() || self.plotted.is_some() {
            return None;
        }
        let (left, top, right, bottom) = self.grid()?;
        let left = left - (self.row_tab() + GAP) / 2.0 / scale;
        let top = top - (COLUMN_TAB + GAP) / 2.0 / scale;
        let right = right + BUTTON_AWAY / scale;
        let bottom = bottom + BUTTON_AWAY / scale;
        Some([
            (Part::Table, (left, top)),
            (Part::AddColumns, (right, top)),
            (Part::AddRows, (left, bottom)),
            (Part::AddBoth, (right, bottom)),
        ])
    }

    /// The middle of each dot: none while a text is edited, or with cells
    /// selected in other places.
    fn dots(&self) -> Vec<(Part, (f64, f64))> {
        let alone = self.others.is_empty() && self.samples.is_none() && self.plotted.is_none();
        if self.typing || !alone {
            return Vec::new();
        }
        let (x0, y0, x1, y1) = self.range;
        let fill = match self.side {
            Side::Bottom => ((x0 + x1) / 2.0, y1),
            Side::Top => ((x0 + x1) / 2.0, y0),
            Side::Left => (x0, (y0 + y1) / 2.0),
            Side::Right => (x1, (y0 + y1) / 2.0),
        };
        vec![
            (Part::Start, (x0, y0)),
            (Part::End, (x1, y1)),
            (Part::Fill, fill),
        ]
    }

    /// The part under a point of the page, at `scale` pixels per point.
    pub fn at(&self, x: f64, y: f64, scale: f64) -> Option<Part> {
        let (left, top, right, bottom) = self.grid()?;
        let near = |parts: &[(Part, (f64, f64))], reach: f64| {
            let away = |at: (f64, f64)| (at.0 - x).hypot(at.1 - y) * scale;
            let nearest = parts.iter().min_by(|a, b| away(a.1).total_cmp(&away(b.1)));
            nearest.filter(|p| away(p.1) <= reach).map(|p| p.0)
        };
        // The dots of a small cell leave its middle to the cell.
        let (x0, y0, x1, y1) = self.range;
        let small = (x1 - x0).min(y1 - y0) * scale;
        if let Some(dot) = near(&self.dots(), DOT_REACH.min(small * 0.3)) {
            return Some(dot);
        }
        let buttons = self.buttons(scale);
        if let Some(button) = buttons.and_then(|all| near(&all, BUTTON + 1.0)) {
            return Some(button);
        }
        // The lines keep their sizes while the cells of a chart are chosen.
        let reach = EDGE_REACH / scale;
        let sizes = self.plotted.is_none();
        if (top - COLUMN_TAB / scale..top).contains(&y) {
            // The edge after a column is at its left when they go that way.
            let after = |c: &(f64, f64)| if self.rtl { c.0 } else { c.1 };
            if let Some(at) = nearest(self.columns.iter().map(after), x, reach).filter(|_| sizes) {
                return Some(Part::ColumnEdge(at));
            }
            let at = (left..right).contains(&x).then(|| self.column_at(x))?;
            let edges = self.columns.get(at as usize)?;
            return Some(if has_arrow(*edges, x, scale) {
                Part::ColumnMenu(at)
            } else {
                Part::Column(at)
            });
        }
        let bar = (left - self.row_tab() / scale, left - GAP / scale);
        if (bar.0..left).contains(&x) {
            if let Some(at) = nearest(self.rows.iter().map(|r| r.1), y, reach).filter(|_| sizes) {
                return Some(Part::RowEdge(at));
            }
            let at = (top..bottom).contains(&y).then(|| self.row_at(y))?;
            return Some(if has_arrow(bar, x, scale) {
                Part::RowMenu(at)
            } else {
                Part::Row(at)
            });
        }
        None
    }

    /// The column over or under a point, the nearest one beside the table.
    pub fn column_at(&self, x: f64) -> u32 {
        let away = |c: &(f64, f64)| (c.0 - x).max(x - c.1).max(0.0);
        let columns = self.columns.iter().enumerate();
        let nearest = columns.min_by(|a, b| away(a.1).total_cmp(&away(b.1)));
        nearest.map_or(0, |(index, _)| index as u32)
    }

    /// The row beside a point, the nearest one over or under the table.
    pub fn row_at(&self, y: f64) -> u32 {
        let after = self.rows.partition_point(|row| row.1 <= y);
        after.min(self.rows.len().saturating_sub(1)) as u32
    }

    /// The box of some cells.
    pub fn around(&self, area: Area) -> Option<Box> {
        let (a, b) = (
            self.columns.get(area.col as usize)?,
            self.columns
                .get((area.col_end() as usize).checked_sub(1)?)?,
        );
        let (first, last) = (
            self.rows.get(area.row as usize)?,
            self.rows.get((area.row_end() as usize).checked_sub(1)?)?,
        );
        Some((a.0.min(b.0), first.0, a.1.max(b.1), last.1))
    }

    /// The side of the range nearest to a point that is on one, or below.
    pub fn side_at(&self, x: f64, y: f64, scale: f64) -> Side {
        let (x0, y0, x1, y1) = self.range;
        let reach = DOT_REACH / scale;
        let across = (x0..=x1).contains(&x);
        let along = (y0..=y1).contains(&y);
        // The side below comes first: it has the dot at rest.
        [
            (across, (y - y1).abs(), Side::Bottom),
            (across, (y - y0).abs(), Side::Top),
            (along, (x - x0).abs(), Side::Left),
            (along, (x - x1).abs(), Side::Right),
        ]
        .into_iter()
        .find(|(over, away, _)| *over && *away <= reach)
        .map_or(Side::Bottom, |(.., side)| side)
    }

    /// Draws them, and the cells selected, on the page at `rect`.
    pub fn draw(&self, cr: &Context, rect: &PageRect, scale: f64) {
        let Some((left, top, right, bottom)) = self.grid() else {
            return;
        };
        let areas = || std::iter::once(&self.lit).chain(&self.others);
        let boxes = || self.others.iter().filter_map(|area| self.around(*area));
        cr.save().ok();
        cr.translate(rect.x, rect.y);
        cr.scale(scale, scale);
        let px = 1.0 / scale;
        let row_tab = self.row_tab() * px;
        let column_tab = COLUMN_TAB * px;
        let gap = GAP * px;
        // The other cells of the range, tinted.
        let fill = |(x0, y0, x1, y1): Box| cr.rectangle(x0, y0, x1 - x0, y1 - y0);
        let (r, g, b) = ACCENT;
        let selects = self.plotted.is_none();
        if selects {
            cr.set_source_rgba(r, g, b, 0.14);
            cr.set_fill_rule(gtk::cairo::FillRule::EvenOdd);
            fill(self.range);
            fill(self.start);
            boxes().for_each(fill);
            cr.fill().ok();
            cr.set_fill_rule(gtk::cairo::FillRule::Winding);
            cr.set_source_rgb(r, g, b);
            cr.set_line_width(2.0 * px);
            fill(self.range);
            boxes().for_each(fill);
            cr.stroke().ok();
        }
        // The bars.
        cr.set_source_rgb(0.902, 0.910, 0.933);
        fill((left, top - column_tab, right, top - gap));
        fill((left - row_tab, top, left - gap, bottom));
        cr.fill().ok();
        cr.set_source_rgb(0.706, 0.800, 0.925);
        for area in areas().filter(|_| selects) {
            let columns = self.columns.get(area.col as usize..area.col_end() as usize);
            for &(x0, x1) in columns.unwrap_or_default() {
                fill((x0, top - column_tab, x1, top - gap));
            }
            let rows = self.rows.get(area.row as usize..area.row_end() as usize);
            for &(y0, y1) in rows.unwrap_or_default() {
                fill((left - row_tab, y0, left - gap, y1));
            }
        }
        cr.fill().ok();
        cr.set_source_rgb(0.33, 0.33, 0.36);
        cr.select_font_face(
            "Adwaita Sans",
            gtk::cairo::FontSlant::Normal,
            gtk::cairo::FontWeight::Normal,
        );
        cr.set_font_size(FONT_SIZE * px);
        // Only the tabs in sight: a table has thousands of rows.
        let (_, first, _, last) =
            cr.clip_extents()
                .unwrap_or((f64::MIN, f64::MIN, f64::MAX, f64::MAX));
        let hover = self.hover.and_then(Part::name);
        let y = top - (column_tab + gap) / 2.0;
        for (column, &(x0, x1)) in self.columns.iter().enumerate() {
            let name = CellRef::column_name(column as u32);
            let open = hover == Some((false, column as u32));
            self.name(cr, &name, (x0, x1), y, (open, scale));
        }
        for (row, &(y0, y1)) in self.rows.iter().enumerate() {
            if y1 >= first && y0 <= last {
                let number = (row + 1).to_string();
                let open = hover == Some((true, row as u32));
                let bar = (left - row_tab + self.sample_room() * px, left - gap);
                self.name(cr, &number, bar, (y0 + y1) / 2.0, (open, scale));
            }
        }
        self.draw_buttons(cr, scale);
        self.draw_samples(cr, scale);
        self.draw_plotted(cr, scale);
        if let Some(hint) = self.hint {
            cr.set_source_rgb(r, g, b);
            cr.set_line_width(2.0 * px);
            fill(hint);
            cr.stroke().ok();
        }
        cr.set_line_width(1.5 * px);
        for (part, (x, y)) in self.dots() {
            cr.arc(x, y, DOT * px, 0.0, 2.0 * PI);
            if part == Part::Fill {
                cr.set_source_rgb(0.96, 0.76, 0.07);
            } else {
                cr.set_source_rgb(1.0, 1.0, 1.0);
            }
            cr.fill_preserve().ok();
            cr.set_source_rgb(r, g, b);
            cr.stroke().ok();
        }
        cr.restore().ok();
    }

    /// Draws the colors of the series, before their numbers or letters.
    fn draw_samples(&self, cr: &Context, scale: f64) {
        let Some((samples, (left, top, ..))) = self.samples.as_ref().zip(self.grid()) else {
            return;
        };
        let px = 1.0 / scale;
        for (color, line) in samples.colors.iter().zip(1..) {
            let Some(color) = color else { continue };
            let (x, y) = if samples.rows {
                let Some((y0, y1)) = self.rows.get(line) else {
                    break;
                };
                (left - self.row_tab() * px, (y0 + y1) / 2.0)
            } else {
                let Some((x0, x1)) = self.columns.get(line) else {
                    break;
                };
                (x0.min(*x1), top - (COLUMN_TAB + GAP) / 2.0 * px)
            };
            let [r, g, b] = [color.r, color.g, color.b].map(|part| f64::from(part) / 255.0);
            cr.set_source_rgb(r, g, b);
            let (x, y) = (x + SAMPLE_GAP * px, y - SAMPLE / 2.0 * px);
            crate::trim_bar::rounded(cr, (x, y, SAMPLE * px, SAMPLE * px), 2.0 * px);
            cr.fill().ok();
        }
    }

    /// Draws the letter or the number of each series in its color, with the
    /// arrow of its menu.
    fn draw_plotted(&self, cr: &Context, scale: f64) {
        let Some((plotted, (left, top, ..))) = self.plotted.as_ref().zip(self.grid()) else {
            return;
        };
        let px = 1.0 / scale;
        let gap = GAP * px;
        for (line, color, _) in &plotted.lines {
            let (name, across, (y0, y1)) = if plotted.rows {
                let Some(down) = self.rows.get(*line as usize) else {
                    continue;
                };
                let across = (left - self.row_tab() * px, left - gap);
                ((line + 1).to_string(), across, *down)
            } else {
                let Some(across) = self.columns.get(*line as usize) else {
                    continue;
                };
                let down = (top - COLUMN_TAB * px, top - gap);
                (CellRef::column_name(*line), *across, down)
            };
            let [r, g, b] = [color.r, color.g, color.b].map(|part| f64::from(part) / 255.0);
            cr.set_source_rgb(r, g, b);
            cr.rectangle(across.0, y0, across.1 - across.0, y1 - y0);
            cr.fill().ok();
            // White on a dark color, and black on a light one.
            let light = 0.299 * r + 0.587 * g + 0.114 * b > 0.6;
            let ink = if light { 0.0 } else { 1.0 };
            cr.set_source_rgb(ink, ink, ink);
            self.name(cr, &name, across, f64::midpoint(y0, y1), (true, scale));
        }
    }

    /// Draws a name between two edges, with the arrow of its menu while the
    /// pointer is on it (NS-1105).
    fn name(
        &self,
        cr: &Context,
        name: &str,
        (x0, x1): (f64, f64),
        y: f64,
        (open, scale): (bool, f64),
    ) {
        let px = 1.0 / scale;
        if !open || x1 - x0 < 2.0 * ARROW * px {
            centered(cr, name, (x0 + x1) / 2.0, y);
            return;
        }
        let end = x1 - ARROW * px;
        centered(cr, name, (x0 + end) / 2.0, y);
        let (middle, half) = (end + ARROW * px / 2.0, 3.0 * px);
        cr.set_line_width(1.5 * px);
        cr.move_to(middle - half, y - half / 2.0);
        cr.line_to(middle, y + half / 2.0);
        cr.line_to(middle + half, y - half / 2.0);
        cr.stroke().ok();
    }

    /// Draws the four round buttons, each with the mark of what its drag
    /// does.
    fn draw_buttons(&self, cr: &Context, scale: f64) {
        let px = 1.0 / scale;
        let radius = BUTTON * px;
        for (part, (x, y)) in self.buttons(scale).into_iter().flatten() {
            let light = if self.hover == Some(part) { 0.82 } else { 0.90 };
            cr.set_source_rgb(light, light + 0.01, light + 0.03);
            cr.arc(x, y, radius, 0.0, 2.0 * PI);
            cr.fill().ok();
            cr.set_source_rgb(0.3, 0.3, 0.3);
            cr.set_line_width(1.4 * px);
            let turn = match part {
                Part::AddColumns => 0.0,
                Part::AddRows => FRAC_PI_2,
                Part::AddBoth => FRAC_PI_4,
                _ => {
                    cr.arc(x, y, radius * 0.45, 0.0, 2.0 * PI);
                    cr.stroke().ok();
                    continue;
                }
            };
            // A line the way of the drag, with a bar across each end.
            cr.save().ok();
            cr.translate(x, y);
            cr.rotate(turn);
            let (half, bar) = (radius * 0.5, radius * 0.35);
            cr.move_to(-half, 0.0);
            cr.line_to(half, 0.0);
            for end in [-half, half] {
                cr.move_to(end, -bar);
                cr.line_to(end, bar);
            }
            cr.stroke().ok();
            cr.restore().ok();
        }
    }
}

/// The place of the edge nearest to a point, within `reach` of it.
fn nearest(edges: impl Iterator<Item = f64>, at: f64, reach: f64) -> Option<u32> {
    let away = edges.map(|edge| (edge - at).abs()).enumerate();
    let nearest = away.min_by(|a, b| a.1.total_cmp(&b.1))?;
    (nearest.1 <= reach).then_some(nearest.0 as u32)
}

/// Whether a point between two edges is on the arrow of the menu of the
/// name between them, which a narrow one does not have.
fn has_arrow((x0, x1): (f64, f64), x: f64, scale: f64) -> bool {
    (x1 - x0) * scale >= 2.0 * ARROW && x >= x1 - ARROW / scale
}

/// Draws text centered on a point.
fn centered(cr: &Context, text: &str, x: f64, y: f64) {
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

    fn tabs() -> ReferenceTabs {
        ReferenceTabs {
            page: 0,
            columns: vec![(36.0, 108.0), (108.0, 180.0)],
            rows: vec![(50.0, 80.0), (80.0, 110.0)],
            rtl: false,
            others: Vec::new(),
            lit: Area {
                row: 0,
                col: 0,
                rows: 1,
                cols: 1,
            },
            range: (36.0, 50.0, 108.0, 80.0),
            start: (36.0, 50.0, 108.0, 80.0),
            typing: false,
            hover: None,
            side: Side::Bottom,
            hint: None,
            samples: None,
            plotted: None,
        }
    }

    /// AC-7 of docs/specs/B-122-rows-columns-bars.md.
    #[test]
    fn ntab_07_each_part_is_where_it_is_drawn() {
        let tabs = tabs();
        for (x, y, part) in [
            (60.0, 40.0, Some(Part::Column(0))),
            (100.0, 40.0, Some(Part::ColumnMenu(0))),
            (108.0, 40.0, Some(Part::ColumnEdge(0))),
            (178.0, 40.0, Some(Part::ColumnEdge(1))),
            (16.0, 95.0, Some(Part::Row(1))),
            (30.0, 95.0, Some(Part::RowMenu(1))),
            (20.0, 80.0, Some(Part::RowEdge(0))),
            (23.0, 39.0, Some(Part::Table)),
            (193.0, 39.0, Some(Part::AddColumns)),
            (23.0, 123.0, Some(Part::AddRows)),
            (193.0, 123.0, Some(Part::AddBoth)),
            (36.0, 50.0, Some(Part::Start)),
            (109.0, 81.0, Some(Part::End)),
            (72.0, 82.0, Some(Part::Fill)),
            (60.0, 60.0, None),
            (60.0, 10.0, None),
        ] {
            assert_eq!(tabs.at(x, y, 1.0), part, "{x}, {y}");
        }
        // They are as big at any zoom, and so nearer in points.
        assert_eq!(tabs.at(60.0, 35.0, 2.0), None);
        assert_eq!(tabs.at(60.0, 45.0, 2.0), Some(Part::Column(0)));
        // The middle of a small cell is the cell.
        assert_eq!(tabs.at(72.0, 80.0, 0.4), Some(Part::Fill));
        assert_eq!(tabs.at(72.0, 65.0, 0.4), None);
        // The cell being typed in has no dots.
        let typed = ReferenceTabs {
            typing: true,
            ..tabs.clone()
        };
        assert_eq!(typed.at(72.0, 82.0, 1.0), None);
        // Nor do cells in several places, whose bars stay.
        let many = ReferenceTabs {
            others: vec![Area::cell(1, 1)],
            ..tabs.clone()
        };
        assert_eq!(many.at(72.0, 82.0, 1.0), None);
        assert_eq!(many.at(60.0, 45.0, 2.0), Some(Part::Column(0)));
        // The edge after a column is at its left from the right to the left.
        let turned = ReferenceTabs {
            rtl: true,
            columns: vec![(108.0, 180.0), (36.0, 108.0)],
            ..tabs.clone()
        };
        assert_eq!(turned.at(108.0, 40.0, 1.0), Some(Part::ColumnEdge(0)));
        // A long table makes room for its numbers.
        let long = ReferenceTabs {
            rows: vec![(0.0, 1.0); 10_000],
            ..tabs.clone()
        };
        assert!(long.row_tab() > tabs.row_tab());
    }

    #[test]
    fn b122_the_yellow_dot_goes_to_the_side_under_the_pointer() {
        let tabs = tabs();
        for (x, y, side) in [
            (70.0, 65.0, Side::Bottom),
            (50.0, 52.0, Side::Top),
            (35.0, 60.0, Side::Left),
            (110.0, 60.0, Side::Right),
            (300.0, 300.0, Side::Bottom),
        ] {
            assert_eq!(tabs.side_at(x, y, 1.0), side, "{x}, {y}");
        }
        assert_eq!((tabs.column_at(-5.0), tabs.column_at(500.0)), (0, 1));
        assert_eq!((tabs.row_at(-5.0), tabs.row_at(500.0)), (0, 1));
    }
}

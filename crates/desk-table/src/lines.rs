// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The lines of a table (TAB-25, T065): those of its look, which are the
//! outline and the gridlines of each of its parts, and the ones that a cell
//! has of its own in their place.

use crate::cell::{CellText, Rgba};
use crate::look::most;
use crate::table::{Area, Region, Table};

/// How a border line is drawn.
#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize,
)]
pub enum LineStyle {
    /// Solid.
    #[default]
    Solid,
    /// Dashed.
    Dashed,
    /// Dotted.
    Dotted,
}

impl LineStyle {
    /// The lengths of the dashes and gaps of a line `width` wide, empty for
    /// a solid one.
    pub fn dashes(self, width: f32) -> Vec<f32> {
        let width = width.max(0.5);
        match self {
            Self::Solid => Vec::new(),
            Self::Dashed => vec![2.0 * width, 2.0 * width],
            Self::Dotted => vec![width, width],
        }
    }
}

/// What an end of a line ends in, as the endpoints of Pages (OBJ-10).
#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize,
)]
pub enum LineEnd {
    /// Nothing: the line stops there.
    #[default]
    None,
    /// A filled arrowhead.
    Arrow,
    /// A filled circle.
    Circle,
    /// A filled square that stands on a corner.
    Diamond,
    /// An arrowhead of two strokes.
    OpenArrow,
    /// A filled arrowhead cut in at its back.
    NotchedArrow,
    /// A filled square.
    Square,
    /// The outline of a square.
    OpenSquare,
    /// The outline of a circle.
    OpenCircle,
    /// A filled arrowhead that points back along the line.
    ReversedArrow,
    /// A short bar across the line.
    Bar,
}

impl LineEnd {
    /// Every end, in the order of their menus.
    pub const ALL: [Self; 11] = [
        Self::None,
        Self::Arrow,
        Self::Circle,
        Self::Diamond,
        Self::OpenArrow,
        Self::NotchedArrow,
        Self::Square,
        Self::OpenSquare,
        Self::OpenCircle,
        Self::ReversedArrow,
        Self::Bar,
    ];
}

/// A border of a cell (TAB-25).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct Border {
    /// The width, in thousandths of a point.
    pub width: u32,
    /// The color.
    pub color: Rgba,
    /// The style.
    pub style: LineStyle,
}

impl Border {
    /// A solid line.
    pub const fn solid(width: u32, color: Rgba) -> Self {
        Self {
            width,
            color,
            style: LineStyle::Solid,
        }
    }
}

/// The default border of new tables: a thin gray line.
pub const DEFAULT_BORDER: Border = Border::solid(1_000, Rgba::rgb(0xa6, 0xa6, 0xa6));

/// The lines of one kind in the look of a table. Those that do not show keep
/// how they are drawn, for when they show again.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct Line {
    /// How they are drawn.
    pub border: Border,
    /// Whether they show.
    pub shown: bool,
}

impl Line {
    /// Lines that show.
    pub const fn new(border: Border) -> Self {
        Self {
            border,
            shown: true,
        }
    }

    /// The line drawn, if any.
    pub fn drawn(self) -> Option<Border> {
        self.shown.then_some(self.border)
    }

    /// Draws a line, or none.
    pub fn draw(&mut self, border: Option<Border>) {
        self.shown = border.is_some();
        self.border = border.unwrap_or(self.border);
    }
}

/// The lines of the look of a table.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct Lines {
    /// The line around the table.
    pub outline: Line,
    /// Those between the headers or the footer and the body.
    pub separators: Line,
    /// Those between the rows of the body.
    pub body_rows: Line,
    /// Those between the columns of the body.
    pub body_columns: Line,
    /// Those between the cells of the header rows.
    pub header_rows: Line,
    /// Those between the cells of the header columns.
    pub header_columns: Line,
    /// Those between the cells of the footer rows.
    pub footer_rows: Line,
}

impl Lines {
    /// The same line everywhere.
    pub const fn all(line: Line) -> Self {
        Self {
            outline: line,
            separators: line,
            body_rows: line,
            body_columns: line,
            header_rows: line,
            header_columns: line,
            footer_rows: line,
        }
    }

    /// Each of them.
    pub fn each(&self) -> [Line; 7] {
        [
            self.outline,
            self.separators,
            self.body_rows,
            self.body_columns,
            self.header_rows,
            self.header_columns,
            self.footer_rows,
        ]
    }

    /// The lines drawn, those of a file that says these alone: the ones that
    /// do not show are as others are, for when they are turned on.
    pub fn of(drawn: [Option<Border>; 7]) -> Self {
        let known = drawn.iter().copied().flatten().next();
        let mut lines = Self::all(Line::new(known.unwrap_or(DEFAULT_BORDER)));
        for (line, border) in lines.each_mut().into_iter().zip(drawn) {
            line.draw(border);
        }
        lines
    }

    /// The same, to change them.
    pub fn each_mut(&mut self) -> [&mut Line; 7] {
        [
            &mut self.outline,
            &mut self.separators,
            &mut self.body_rows,
            &mut self.body_columns,
            &mut self.header_rows,
            &mut self.header_columns,
            &mut self.footer_rows,
        ]
    }
}

impl Default for Lines {
    fn default() -> Self {
        Self::all(Line::new(DEFAULT_BORDER))
    }
}

/// A side of a cell.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub(crate) enum Edge {
    /// The line that the look of the table has there.
    #[default]
    Look,
    /// A line, or none, of its own.
    Own(Option<Border>),
}

/// Which borders of an area a change sets (TAB-25).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BorderSet {
    /// Every line, outside and between the cells.
    All,
    /// The outline.
    Outside,
    /// The lines between the cells.
    Inside,
    /// The lines between the rows.
    InsideRows,
    /// The lines between the columns.
    InsideColumns,
    /// The top line.
    Top,
    /// The bottom line.
    Bottom,
    /// The left line.
    Left,
    /// The right line.
    Right,
}

/// A side of a cell: the one above a row, or left of a column.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Side {
    Above(u32, u32),
    Left(u32, u32),
}

impl BorderSet {
    /// The borders of a table that are at these sides as it is seen: with the
    /// columns from the right, the first one is on the right (W139).
    pub fn seen_in<T: CellText>(self, table: &Table<T>) -> Self {
        match self {
            Self::Left if table.options.right_to_left => Self::Right,
            Self::Right if table.options.right_to_left => Self::Left,
            other => other,
        }
    }

    /// The sides of an area that are in the set, each once.
    fn sides(self, area: Area) -> impl Iterator<Item = Side> {
        let outer = matches!(self, Self::All | Self::Outside);
        let rows = matches!(self, Self::All | Self::Inside | Self::InsideRows);
        let columns = matches!(self, Self::All | Self::Inside | Self::InsideColumns);
        let above = (area.row..=area.row_end()).filter(move |&row| match row {
            row if row == area.row => outer || self == Self::Top,
            row if row == area.row_end() => outer || self == Self::Bottom,
            _ => rows,
        });
        let left = (area.col..=area.col_end()).filter(move |&col| match col {
            col if col == area.col => outer || self == Self::Left,
            col if col == area.col_end() => outer || self == Self::Right,
            _ => columns,
        });
        let above = above.flat_map(move |r| (area.col..area.col_end()).map(move |c| (r, c)));
        let left = left.flat_map(move |c| (area.row..area.row_end()).map(move |r| (r, c)));
        above
            .map(|(r, c)| Side::Above(r, c))
            .chain(left.map(|(r, c)| Side::Left(r, c)))
    }
}

impl<T: CellText> Table<T> {
    /// The line of the look of the table between two parts, beside each other
    /// or one over another.
    fn line_between(&self, one: Region, other: Region, rows: bool) -> usize {
        match (one, other) {
            (Region::Body, Region::Body) if rows => 2,
            (Region::Body, Region::Body) => 3,
            (Region::HeaderRow, Region::HeaderRow) => 4,
            (Region::HeaderColumn, Region::HeaderColumn) => 5,
            (Region::Footer, Region::Footer) => 6,
            _ => 1,
        }
    }

    /// Which of [`Lines::each`] a side has.
    fn line_at(&self, side: Side) -> usize {
        match side {
            Side::Above(row, _) if row == 0 || row >= self.rows() => 0,
            Side::Left(_, col) if col == 0 || col >= self.cols() => 0,
            Side::Above(row, col) => {
                self.line_between(self.region(row - 1, col), self.region(row, col), true)
            }
            Side::Left(row, col) => {
                self.line_between(self.region(row, col - 1), self.region(row, col), false)
            }
        }
    }

    fn look_of(&self, side: Side) -> Option<Border> {
        self.style.lines.each()[self.line_at(side)].drawn()
    }

    fn edge(&self, side: Side) -> Option<Edge> {
        let (lines, at) = match side {
            Side::Above(row, col) if row == self.rows() => (&self.below, col),
            Side::Above(row, col) => (&self.rows.get(row as usize)?.above, col),
            Side::Left(row, col) => (&self.rows.get(row as usize)?.left, col),
        };
        lines.get(at as usize).copied()
    }

    fn set_edge(&mut self, side: Side, edge: Edge) {
        if self.edge(side).is_none_or(|was| was == edge) {
            return;
        }
        match side {
            Side::Above(row, col) if row == self.rows() => self.below[col as usize] = edge,
            Side::Above(row, col) => self.row_mut(row).above[col as usize] = edge,
            Side::Left(row, col) => self.row_mut(row).left[col as usize] = edge,
        }
    }

    fn border(&self, side: Side) -> Option<Border> {
        match self.edge(side)? {
            Edge::Look => self.look_of(side),
            Edge::Own(border) => border,
        }
    }

    fn set_border(&mut self, side: Side, border: Option<Border>) {
        let edge = match self.look_of(side) == border {
            true => Edge::Look,
            false => Edge::Own(border),
        };
        self.set_edge(side, edge);
    }

    /// The line above a row (or below the last, for `row == rows`) over a
    /// column.
    pub fn h_border(&self, row: u32, col: u32) -> Option<Border> {
        self.border(Side::Above(row, col))
    }

    /// The line left of a column (or right of the last) beside a row.
    pub fn v_border(&self, row: u32, col: u32) -> Option<Border> {
        self.border(Side::Left(row, col))
    }

    /// Sets the line above a row over a column (TAB-25).
    pub fn set_h_border(&mut self, row: u32, col: u32, border: Option<Border>) {
        self.set_border(Side::Above(row, col), border);
    }

    /// Sets the line left of a column beside a row (TAB-25).
    pub fn set_v_border(&mut self, row: u32, col: u32, border: Option<Border>) {
        self.set_border(Side::Left(row, col), border);
    }

    /// Changes some of the borders of an area.
    pub fn change_borders(
        &mut self,
        area: Area,
        which: BorderSet,
        change: impl Fn(Option<Border>) -> Option<Border>,
    ) {
        for side in which.sides(self.clamped(area)) {
            self.set_border(side, change(self.border(side)));
        }
    }

    /// Sets some of the borders of an area.
    pub fn set_borders(&mut self, area: Area, which: BorderSet, border: Option<Border>) {
        self.change_borders(area, which, |_| border);
    }

    /// Gives some of the borders of an area the lines of the look of the
    /// table again.
    pub fn reset_borders(&mut self, area: Area, which: BorderSet) {
        for side in which.sides(self.clamped(area)) {
            self.set_edge(side, Edge::Look);
        }
    }

    /// Gives the cells of this table the lines that those of `area` of
    /// another have of their own.
    pub(crate) fn take_own_lines(&mut self, from: &Self, area: Area) {
        for side in BorderSet::All.sides(area) {
            let to = match side {
                Side::Above(row, col) => Side::Above(row - area.row, col - area.col),
                Side::Left(row, col) => Side::Left(row - area.row, col - area.col),
            };
            self.set_edge(to, from.edge(side).unwrap_or_default());
        }
    }

    /// Gives the cells from `at` on the lines that those of `area` of another
    /// table have of their own. The lines around them stay as they are where
    /// those have none.
    pub(crate) fn put_own_lines(&mut self, at: (u32, u32), from: &Self, area: Area) {
        let outer = |side: Side| match side {
            Side::Above(row, _) => row == area.row || row == area.row_end(),
            Side::Left(_, col) => col == area.col || col == area.col_end(),
        };
        for side in BorderSet::All.sides(area) {
            let edge = from.edge(side).unwrap_or_default();
            if edge == Edge::Look && outer(side) {
                continue;
            }
            let to = |row: u32, col: u32| (at.0 + row - area.row, at.1 + col - area.col);
            let side = match side {
                Side::Above(row, col) => Side::Above(to(row, col).0, to(row, col).1),
                Side::Left(row, col) => Side::Left(to(row, col).0, to(row, col).1),
            };
            self.set_edge(side, edge);
        }
    }

    /// Some of the borders of an area, but for those inside merged cells,
    /// which do not show.
    pub fn borders(&self, area: Area, which: BorderSet) -> impl Iterator<Item = Option<Border>> {
        let sides = which.sides(self.clamped(area));
        let seen = sides.filter(|side| self.shows(*side));
        seen.map(|side| self.border(side))
    }

    /// Whether a side is on the edge of a cell, and not inside merged ones.
    fn shows(&self, side: Side) -> bool {
        let (before, after) = match side {
            Side::Above(row, col) if row > 0 && row < self.rows() => ((row - 1, col), (row, col)),
            Side::Left(row, col) if col > 0 && col < self.cols() => ((row, col - 1), (row, col)),
            _ => return true,
        };
        let merge = self.merge_at(before.0, before.1);
        merge.is_none() || merge != self.merge_at(after.0, after.1)
    }

    /// Whether a cell has a border of its own.
    pub(crate) fn has_own_lines(&self) -> bool {
        let mut rows = self.rows.iter();
        let own = |edge: &Edge| *edge != Edge::Look;
        rows.any(|row| row.above.iter().chain(&row.left).any(own)) || self.below.iter().any(own)
    }

    /// Gives the look of the table the lines that most of the cells have in
    /// each of its parts, which these have as their own no more, as in a file
    /// that says the lines of each cell alone.
    pub fn settle_lines(&mut self) {
        let area = self.whole();
        let mut found: [Vec<Option<Border>>; 7] = Default::default();
        let mut merged = Vec::new();
        for side in BorderSet::All.sides(area) {
            match self.shows(side) {
                true => found[self.line_at(side)].push(self.border(side)),
                false => merged.push(side),
            }
        }
        let most = found.map(|of| most(of.into_iter()));
        let borders: Vec<(Side, Option<Border>)> = BorderSet::All
            .sides(area)
            .map(|side| (side, self.border(side)))
            .collect();
        // A part that the table does not have is as it was.
        let was = self.style.lines.each().map(Line::drawn);
        let parts = most.into_iter().zip(was);
        let drawn: Vec<_> = parts.map(|(most, was)| most.unwrap_or(was)).collect();
        if let Ok(drawn) = drawn.try_into() {
            self.style.lines = Lines::of(drawn);
        }
        for (side, border) in borders {
            self.set_border(side, border);
        }
        for side in merged {
            self.set_edge(side, Edge::Look);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Locale;

    const RED: Border = Border::solid(2_000, Rgba::rgb(255, 0, 0));

    fn area(row: u32, col: u32, rows: u32, cols: u32) -> Area {
        Area {
            row,
            col,
            rows,
            cols,
        }
    }

    /// A table of 5 rows and 4 columns, with a header row, a header column
    /// and a footer row, each of whose lines has a width of its own.
    fn table() -> Table<String> {
        let mut table = Table::new(5, 4);
        table.set_footer_rows(1).unwrap();
        for (line, width) in table.style.lines.each_mut().into_iter().zip(1..) {
            line.border.width = width;
        }
        table
    }

    /// T065 (B-122-look-of-tables AC-13, NS-0350): each part of the table
    /// has its lines.
    #[test]
    fn b122_t065_the_look_of_a_table_has_the_lines_of_its_parts() {
        let mut table = table();
        let above = |table: &Table<String>, col| -> Vec<u32> {
            let of = |row| table.h_border(row, col).map_or(0, |line| line.width);
            (0..=5).map(of).collect()
        };
        let left = |table: &Table<String>, row| -> Vec<u32> {
            let of = |col| table.v_border(row, col).map_or(0, |line| line.width);
            (0..=4).map(of).collect()
        };
        // The outline is 1, the separators 2.
        assert_eq!(above(&table, 0), [1, 2, 6, 6, 2, 1]);
        assert_eq!(above(&table, 2), [1, 2, 3, 3, 2, 1]);
        assert_eq!(left(&table, 0), [1, 5, 5, 5, 1]);
        assert_eq!(left(&table, 2), [1, 2, 4, 4, 1]);
        assert_eq!(left(&table, 4), [1, 7, 7, 7, 1]);
        table.style.lines.body_rows.shown = false;
        table.style.lines.header_rows.shown = false;
        assert_eq!(above(&table, 2), [1, 2, 0, 0, 2, 1]);
        assert_eq!(left(&table, 0), [1, 0, 0, 0, 1]);
        // The parts change with the headers, and rows have their lines where
        // they are added.
        table.set_header_rows(2).unwrap();
        assert_eq!(above(&table, 2), [1, 0, 2, 0, 2, 1]);
        table.insert_rows(5, 1).unwrap();
        assert_eq!(table.h_border(6, 0).unwrap().width, 1);
        assert_eq!(table.h_border(5, 0).unwrap().width, 7);
    }

    /// T065 (AC-13): a cell keeps a line of its own over that of the look,
    /// until it is taken away.
    #[test]
    fn b122_t065_a_cell_has_lines_of_its_own() {
        let mut table = table();
        let cell = area(2, 1, 1, 2);
        table.set_borders(cell, BorderSet::Bottom, Some(RED));
        table.set_borders(cell, BorderSet::Top, None);
        table.style.lines.body_rows.border.width = 9;
        table.style.lines.outline.shown = false;
        let row = |table: &Table<String>, row| -> Vec<Option<u32>> {
            let of = |col| table.h_border(row, col).map(|line| line.width);
            (1..4).map(of).collect()
        };
        assert_eq!(row(&table, 3), [Some(2_000), Some(2_000), Some(9)]);
        assert_eq!(row(&table, 2), [None, None, Some(9)]);
        assert_eq!(row(&table, 0), [None; 3]);
        assert_eq!(table.sub_table(area(2, 1, 2, 2)).h_border(1, 0), Some(RED));
        // The same as that of the look is none of its own.
        table.set_h_border(2, 1, table.h_border(2, 3));
        table.style.lines.body_rows.shown = false;
        assert_eq!(row(&table, 2), [None; 3]);
        table.reset_borders(cell, BorderSet::Outside);
        assert_eq!(row(&table, 3), [None; 3]);
    }

    /// T065 (AC-15, NS-0394): the nine buttons of the borders.
    #[test]
    fn b122_t065_each_set_of_borders_has_its_sides() {
        for (set, rows, columns) in [
            (BorderSet::All, vec![1, 2, 3], vec![1, 2, 3]),
            (BorderSet::Inside, vec![2], vec![2]),
            (BorderSet::Outside, vec![1, 3], vec![1, 3]),
            (BorderSet::Left, vec![], vec![1]),
            (BorderSet::InsideColumns, vec![], vec![2]),
            (BorderSet::Right, vec![], vec![3]),
            (BorderSet::Top, vec![1], vec![]),
            (BorderSet::InsideRows, vec![2], vec![]),
            (BorderSet::Bottom, vec![3], vec![]),
        ] {
            let mut table = table();
            table.set_borders(area(1, 1, 2, 2), set, Some(RED));
            let red = |row: bool, at: u32| {
                [1, 2].map(|other| match row {
                    true => table.h_border(at, other) == Some(RED),
                    false => table.v_border(other, at) == Some(RED),
                })
            };
            for at in 0..5 {
                assert_eq!(red(true, at), [rows.contains(&at); 2], "{set:?}");
                assert_eq!(red(false, at), [columns.contains(&at); 2], "{set:?}");
            }
            let borders = table.borders(area(1, 1, 2, 2), set);
            assert!(borders.collect::<Vec<_>>().iter().all(|b| *b == Some(RED)));
        }
        // A line inside merged cells does not show.
        let mut table = table();
        table.merge(area(1, 1, 2, 2), &Locale::en_us()).unwrap();
        assert_eq!(
            table.borders(area(1, 1, 2, 2), BorderSet::Inside).count(),
            0
        );
        assert_eq!(table.borders(area(1, 1, 2, 2), BorderSet::All).count(), 8);
    }

    /// T065: the lines of each cell, all that an older file has, become those
    /// of the look, but for the few that differ.
    #[test]
    fn b122_t065_the_lines_of_a_file_become_those_of_the_look() {
        let mut table = Table::<String>::new(6, 4);
        let all = area(0, 0, 6, 4);
        let thin = Border::solid(500, Rgba::BLACK);
        table.set_borders(all, BorderSet::All, Some(thin));
        table.set_borders(all, BorderSet::Outside, None);
        table.set_borders(area(1, 1, 5, 3), BorderSet::InsideColumns, None);
        table.set_borders(area(3, 2, 1, 1), BorderSet::All, Some(RED));
        let mut settled = table.clone();
        settled.settle_lines();
        for (row, col) in all.cells() {
            let of = |table: &Table<String>| (table.h_border(row, col), table.v_border(row, col));
            assert_eq!(of(&settled), of(&table), "{row}, {col}");
        }
        let lines = settled.style.lines;
        assert_eq!(
            (lines.outline.shown, lines.body_columns.shown),
            (false, false)
        );
        assert_eq!(lines.outline.border, thin);
        assert_eq!(lines.body_rows, Line::new(thin));
        settled.style.lines.body_rows.shown = false;
        assert_eq!(
            (settled.h_border(2, 1), settled.h_border(3, 2)),
            (None, Some(RED))
        );
    }
}

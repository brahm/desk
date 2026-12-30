// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The look that a table takes from a table style: how it follows the style
//! when that changes, and what of it the cells have of their own (NEST-01 to
//! NEST-03, B-122-look-of-tables).

use serde::{Deserialize, Serialize};

use crate::cell::{Cell, CellText, Rgba};
use crate::fill::Fill;
use crate::lines::BorderSet;
use crate::table::{Area, Region, Table, TableStyle};

/// How the text of a part of a table looks.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct PartText {
    /// Its color.
    pub color: Rgba,
    /// Whether it is bold.
    pub bold: bool,
}

impl PartText {
    /// Black, and not bold.
    pub const PLAIN: Self = Self {
        color: Rgba::BLACK,
        bold: false,
    };
}

/// How the text of each part of a table looks.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct PartTexts {
    /// That of the header rows.
    pub header_row: PartText,
    /// That of the header columns.
    pub header_column: PartText,
    /// That of the footer rows.
    pub footer: PartText,
    /// That of the body.
    pub body: PartText,
}

impl Default for PartTexts {
    fn default() -> Self {
        Self {
            header_row: PartText::PLAIN,
            header_column: PartText::PLAIN,
            footer: PartText::PLAIN,
            body: PartText::PLAIN,
        }
    }
}

impl PartTexts {
    /// That of a part.
    pub fn of(&self, part: Region) -> PartText {
        match part {
            Region::HeaderRow => self.header_row,
            Region::HeaderColumn => self.header_column,
            Region::Footer => self.footer,
            Region::Body => self.body,
        }
    }

    /// The same, to change it.
    pub fn of_mut(&mut self, part: Region) -> &mut PartText {
        match part {
            Region::HeaderRow => &mut self.header_row,
            Region::HeaderColumn => &mut self.header_column,
            Region::Footer => &mut self.footer,
            Region::Body => &mut self.body,
        }
    }
}

impl TableStyle {
    /// The look of a table that had `old` and what was changed over it, now
    /// that the style is `new`: what was changed stays (NEST-03).
    #[must_use]
    pub fn followed(&self, old: &Self, new: &Self) -> Self {
        /// What the table has, or what the style has now where it had that.
        fn take<V: Clone + PartialEq>(own: &V, old: &V, new: &V) -> V {
            if own == old { new } else { own }.clone()
        }
        let mut lines = self.lines;
        let styles = old.lines.each().into_iter().zip(new.lines.each());
        for (line, (old, new)) in lines.each_mut().into_iter().zip(styles) {
            *line = take(line, &old, &new);
        }
        let text = |part| {
            take(
                &self.texts.of(part),
                &old.texts.of(part),
                &new.texts.of(part),
            )
        };
        Self {
            header_row_fill: take(
                &self.header_row_fill,
                &old.header_row_fill,
                &new.header_row_fill,
            ),
            header_column_fill: take(
                &self.header_column_fill,
                &old.header_column_fill,
                &new.header_column_fill,
            ),
            footer_fill: take(&self.footer_fill, &old.footer_fill, &new.footer_fill),
            body_fill: take(&self.body_fill, &old.body_fill, &new.body_fill),
            alternating: take(&self.alternating, &old.alternating, &new.alternating),
            texts: PartTexts {
                header_row: text(Region::HeaderRow),
                header_column: text(Region::HeaderColumn),
                footer: text(Region::Footer),
                body: text(Region::Body),
            },
            font: take(&self.font, &old.font, &new.font),
            font_size: take(&self.font_size, &old.font_size, &new.font_size),
            padding: take(&self.padding, &old.padding, &new.padding),
            lines,
        }
    }
}

/// The value that most have, and the first of those as many; none of none.
pub fn most<V: PartialEq>(values: impl Iterator<Item = V>) -> Option<V> {
    let mut found: Vec<(V, usize)> = Vec::new();
    for value in values {
        // A part has few that differ, and one more than these is not what
        // most of its cells have.
        match found.iter().position(|(known, _)| *known == value) {
            Some(at) => found[at].1 += 1,
            None if found.len() < 64 => found.push((value, 1)),
            None => {}
        }
    }
    let most = found.into_iter().rev().max_by_key(|(_, count)| *count);
    most.map(|(value, _)| value)
}

impl<T: CellText> Table<T> {
    /// All of its cells.
    pub fn whole(&self) -> Area {
        Area {
            row: 0,
            col: 0,
            rows: self.rows(),
            cols: self.cols(),
        }
    }

    /// Whether a cell shows something else than the look of the table: a fill,
    /// a look of its text or a border of its own.
    pub fn has_own_looks(&self) -> bool {
        let plain = Cell::<T>::default().style;
        let styled = |(row, col)| self.cell(row, col).style != plain;
        self.has_own_lines() || self.whole().cells().any(styled)
    }

    /// Takes away what the cells of an area have over the look of the table:
    /// their fills, borders, and the look and the place of their text. Their
    /// formats and rules stay (NEST-02).
    pub fn clear_looks(&mut self, area: Area) {
        self.reset_borders(area, BorderSet::All);
        let plain = Cell::<T>::default().style;
        for (row, col) in area.cells() {
            if self.cell(row, col).style != plain {
                self.cell_mut(row, col).style = plain.clone();
            }
        }
    }

    /// Gives the look of the table the color that most of the cells of each
    /// part have, which these have as their own no more. A gradient or a
    /// picture stays of its cell.
    pub fn settle_fills(&mut self) {
        let shown: Vec<((u32, u32), Option<Fill>)> = (self.whole().cells())
            .map(|(row, col)| ((row, col), self.cell_fill(row, col)))
            .collect();
        let most_of = |table: &Self, part: Region, second: Option<bool>| {
            let cells = shown.iter().filter(|((row, col), _)| {
                let is_second = |second| ((row - table.body_start()) % 2 == 1) == second;
                table.region(*row, *col) == part
                    && !table.is_covered(*row, *col)
                    && second.is_none_or(is_second)
            });
            match most(cells.map(|(_, fill)| fill))? {
                None => Some(None),
                Some(Fill::Color(color)) => Some(Some(*color)),
                Some(_) => None,
            }
        };
        let alternates = self.style.alternating.is_some();
        let header_row = most_of(self, Region::HeaderRow, None);
        let header_column = most_of(self, Region::HeaderColumn, None);
        let footer = most_of(self, Region::Footer, None);
        let body = most_of(self, Region::Body, alternates.then_some(false));
        let second = most_of(self, Region::Body, Some(true)).filter(|_| alternates);
        let style = &mut self.style;
        for (fill, found) in [
            (&mut style.header_row_fill, header_row),
            (&mut style.header_column_fill, header_column),
            (&mut style.footer_fill, footer),
            (&mut style.body_fill, body),
            (&mut style.alternating, second),
        ] {
            if let Some(found) = found {
                *fill = found;
            }
        }
        for ((row, col), fill) in shown {
            self.set_cell_fill(row, col, fill);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Border, Locale};

    const RED: Rgba = Rgba::rgb(255, 0, 0);
    const BLUE: Rgba = Rgba::rgb(0, 0, 255);

    /// NEST-03 (B-122-look-of-tables AC-28): a table whose style changes takes
    /// what it had of it, and keeps what was changed over it.
    #[test]
    fn nest_03_a_table_follows_its_style_and_keeps_its_own() {
        let old = TableStyle::default();
        let mut own = old.clone();
        own.header_row_fill = Some(RED);
        own.lines.outline.draw(None);
        let mut new = old.clone();
        new.header_row_fill = Some(BLUE);
        new.footer_fill = Some(BLUE);
        new.texts.footer.bold = true;
        new.lines.outline.draw(Some(Border::solid(3_000, BLUE)));
        new.lines.body_rows.draw(None);
        let followed = own.followed(&old, &new);
        let mut wanted = new.clone();
        wanted.header_row_fill = Some(RED);
        wanted.lines.outline = own.lines.outline;
        assert_eq!(followed, wanted);
        assert_eq!(old.followed(&old, &new), new);
    }

    /// NEST-02 (B-122-look-of-tables AC-27): cleared, the cells show the look
    /// of the table, with their values, formats and merges.
    #[test]
    fn nest_02_cleared_cells_show_the_look_of_the_table() {
        let locale = Locale::en_us();
        let mut plain = Table::<String>::new(3, 3);
        plain.type_text(1, 1, "$5", &locale);
        plain.merge(Area::between((2, 1), (2, 2)), &locale).unwrap();
        let mut table = plain.clone();
        assert!(!table.has_own_looks());
        table.set_cell_fill(1, 1, Some(Fill::Color(RED)));
        table.set_cell_fill(1, 2, Some(Fill::Color(RED)));
        assert!(table.has_own_looks());
        table.clear_looks(Area::between((1, 1), (1, 1)));
        assert_eq!(table.cell_fill(1, 1), plain.cell_fill(1, 1));
        assert_eq!(table.cell_fill(1, 2), Some(Fill::Color(RED)));
        let around = Area::between((1, 1), (2, 2));
        table.set_borders(around, BorderSet::All, Some(Border::solid(2_000, RED)));
        table.clear_looks(table.whole());
        assert_eq!(table, plain);
    }

    /// NEST-03 (B-122-look-of-tables AC-28): the look of a table takes the
    /// color that most of the cells of a part have, and all look the same.
    #[test]
    fn nest_03_the_look_takes_the_fills_of_the_cells() {
        let mut table = Table::<String>::new(5, 4);
        table.style.alternating = Some(BLUE);
        for col in 0..4 {
            table.set_cell_fill(0, col, Some(Fill::Color(RED)));
            table.set_cell_fill(2, col, Some(Fill::Color(RED)));
        }
        table.set_cell_fill(4, 1, None);
        let before = table.clone();
        table.settle_fills();
        assert_eq!(table.style.header_row_fill, Some(RED));
        assert_eq!(table.style.body_fill, before.style.body_fill);
        assert_eq!(table.style.alternating, Some(RED));
        assert_eq!(table.cell(0, 1).style.fill, None);
        for (row, col) in table.whole().cells() {
            assert_eq!(
                table.cell_fill(row, col),
                before.cell_fill(row, col),
                "{row} {col}"
            );
        }
    }
}

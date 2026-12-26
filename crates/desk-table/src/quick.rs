// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Formulas made from the selected cells in one step, and the instant
//! calculations of these cells (T105-quick-formulas).

use desk_formula::{CellRef, Expr, Formula};

use crate::book::Names;
use crate::cell::{CellText, Content};
use crate::table::{Area, MAX_HEADERS, Table, TableError};

/// The functions of the quick formulas.
pub const QUICK_FUNCTIONS: [&str; 6] = ["SUM", "AVERAGE", "MIN", "MAX", "COUNT", "PRODUCT"];

/// The names of the instant calculations. All are functions but RANGE, the
/// largest value less the smallest.
pub const CALCULATIONS: [&str; 17] = [
    "SUM",
    "AVERAGE",
    "MIN",
    "MAX",
    "COUNTA",
    "COUNT",
    "COUNTBLANK",
    "MEDIAN",
    "MODE",
    "PRODUCT",
    "RANGE",
    "STDEV",
    "VAR",
    "AND",
    "OR",
    "GCD",
    "LCM",
];

/// The formula of an instant calculation of some cells, given as a formula
/// names them.
pub fn calculation(name: &str, cells: &[String]) -> String {
    let all = cells.join(",");
    match name {
        "RANGE" => format!("=MAX({all})-MIN({all})"),
        // It takes one range.
        "COUNTBLANK" => {
            let each: Vec<String> = cells.iter().map(|c| format!("COUNTBLANK({c})")).collect();
            format!("={}", each.join("+"))
        }
        _ => format!("={name}({all})"),
    }
}

/// Some cells as a formula of their table names them.
pub fn cells_text(area: &Area) -> String {
    let first = CellRef::new(area.col, area.row);
    let last = CellRef::new(area.col_end() - 1, area.row_end() - 1);
    text_of(match first == last {
        true => Expr::Cell(first),
        false => Expr::Range(first, last),
    })
}

fn text_of(expr: Expr) -> String {
    Formula { expr }.to_string().split_off(1)
}

/// A cell for the result of a formula, and the cells that it reads.
type Place = ((u32, u32), String);

/// The places of the results of quick formulas.
#[derive(Clone, Debug, PartialEq)]
pub struct QuickPlaces {
    /// Each cell, and the cells that its formula reads.
    pub formulas: Vec<Place>,
    /// All of them.
    pub area: Area,
}

impl<T: CellText> Table<T> {
    /// Where the results of the quick formulas of some cells go, with the rows
    /// or the columns that they need added (T105, AC-2 to AC-7). None for one
    /// empty cell with nothing beside it.
    pub fn make_quick_places(&mut self, area: Area) -> Result<Option<QuickPlaces>, TableError> {
        if area == self.span(area.row, area.col) && self.is_free(area.row, area.col) {
            return Ok(self.cells_before(area).map(|read| QuickPlaces {
                formulas: vec![((area.row, area.col), cells_text(&read))],
                area,
            }));
        }
        let whole_rows = area.cols == self.cols();
        let read = self.without_headers(area);
        let places = if area.rows == self.rows() {
            self.places_in_footer(read)
        } else if whole_rows || (read.rows == 1 && read.cols > 1) {
            self.places_after(read, whole_rows)
        } else {
            self.places_below(read)
        };
        places.map(Some)
    }

    /// Whether a cell can take a result: it shows, and is empty.
    fn is_free(&self, row: u32, col: u32) -> bool {
        !self.is_covered(row, col) && self.cell(row, col).content.is_empty()
    }

    /// An area without its header cells, unless they are all that it has.
    fn without_headers(&self, area: Area) -> Area {
        let mut out = area;
        if area.row_end() > self.header_rows() {
            out.row = area.row.max(self.header_rows());
        }
        if area.col_end() > self.header_cols() {
            out.col = area.col.max(self.header_cols());
        }
        out.rows = area.row_end() - out.row;
        out.cols = area.col_end() - out.col;
        out
    }

    /// The filled cells right above one, or else right before it.
    fn cells_before(&self, at: Area) -> Option<Area> {
        let filled = |row, col| !self.is_covered(row, col) && !self.is_free(row, col);
        let above = (self.header_rows()..at.row).rev();
        let above = above.take_while(|row| filled(*row, at.col)).last();
        if let Some(row) = above {
            return Some(Area {
                row,
                rows: at.row - row,
                cols: 1,
                ..at
            });
        }
        let before = (self.header_cols()..at.col).rev();
        let col = before.take_while(|col| filled(at.row, *col)).last()?;
        Some(Area {
            col,
            cols: at.col - col,
            rows: 1,
            ..at
        })
    }

    /// Whether every cell of an area can take a result.
    fn all_free(&self, area: Area) -> bool {
        area.cells().all(|(row, col)| self.is_free(row, col))
    }

    /// Empties cells just added, which keep the look of those beside them.
    fn empty(&mut self, area: Area) {
        for (row, col) in area.cells() {
            self.cell_mut(row, col).content = Content::Empty;
        }
    }

    /// The places under each column of some cells.
    fn places_below(&mut self, read: Area) -> Result<QuickPlaces, TableError> {
        let under = |row| Area {
            row,
            rows: 1,
            ..read
        };
        let row = (read.row_end()..self.rows()).find(|row| self.all_free(under(*row)));
        let row = match row {
            Some(row) => row,
            None => {
                let end = self.body_end().max(read.row_end());
                self.insert_rows(end, 1)?;
                self.empty(under(end));
                end
            }
        };
        let of = |col| Area {
            col,
            cols: 1,
            ..read
        };
        let cols = read.col..read.col_end();
        Ok(QuickPlaces {
            formulas: cols.map(|c| ((row, c), cells_text(&of(c)))).collect(),
            area: under(row),
        })
    }

    /// The places after each row of some cells, in a new column for whole rows.
    fn places_after(&mut self, read: Area, whole: bool) -> Result<QuickPlaces, TableError> {
        let after = |col| Area {
            col,
            cols: 1,
            ..read
        };
        let col = (read.col_end()..self.cols()).find(|col| !whole && self.all_free(after(*col)));
        let col = match col {
            Some(col) => col,
            None => {
                let end = self.cols();
                self.insert_cols(end, 1)?;
                self.empty(after(end));
                end
            }
        };
        let of = |row| Area {
            row,
            rows: 1,
            ..read
        };
        let rows = read.row..read.row_end();
        Ok(QuickPlaces {
            formulas: rows.map(|r| ((r, col), cells_text(&of(r)))).collect(),
            area: after(col),
        })
    }

    /// The places in the footer of whole columns.
    fn places_in_footer(&mut self, read: Area) -> Result<QuickPlaces, TableError> {
        let under = |row| Area {
            row,
            rows: 1,
            ..read
        };
        let row = (self.body_end()..self.rows()).find(|row| self.all_free(under(*row)));
        let row = match row {
            Some(row) => row,
            None => {
                let (end, footer) = (self.rows(), self.footer_rows() + 1);
                if footer > MAX_HEADERS {
                    return Err(TableError::BadSize);
                }
                self.insert_rows(end, 1)?;
                self.set_footer_rows(footer)?;
                self.empty(under(end));
                end
            }
        };
        let names = Names::of(self);
        let of = |col| text_of(names.letters(col, col));
        let cols = read.col..read.col_end();
        Ok(QuickPlaces {
            formulas: cols.map(|col| ((row, col), of(col))).collect(),
            area: under(row),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::format::Locale;

    /// A table of 6 rows and 4 columns with a header row and column, and some
    /// numbers.
    fn table(cells: &[(u32, u32, &str)]) -> Table<String> {
        let mut table = Table::new(6, 4);
        for (row, col, text) in cells {
            table.type_text(*row, *col, text, &Locale::en_us());
        }
        table
    }

    fn area(row: u32, col: u32, rows: u32, cols: u32) -> Area {
        Area {
            row,
            col,
            rows,
            cols,
        }
    }

    fn places(table: &mut Table<String>, area: Area) -> Vec<Place> {
        let places = table.make_quick_places(area).unwrap();
        places.map(|places| places.formulas).unwrap_or_default()
    }

    // T105 AC-2, T105 AC-7.
    #[test]
    fn t105_columns_put_their_results_below() {
        let mut t = table(&[(1, 1, "1"), (2, 1, "2"), (3, 2, "x")]);
        let of =
            |row, text: [&str; 2]| vec![((row, 1), text[0].into()), ((row, 2), text[1].into())];
        assert_eq!(places(&mut t, area(1, 1, 2, 1)), [((3, 1), "B2:B3".into())]);
        // The first row where every column is free.
        let read = ["B2:B3", "C2:C3"];
        assert_eq!(places(&mut t, area(1, 1, 2, 2)), of(4, read));
        // The header column stays out.
        assert_eq!(places(&mut t, area(1, 0, 2, 3)), of(4, read));
        assert_eq!(t.rows(), 6);
        // With no room, a row is added after the body.
        t.set_footer_rows(1).unwrap();
        for row in 3..6 {
            t.type_text(row, 1, "9", &Locale::en_us());
        }
        t.cell_mut(4, 1).style.fill = Some(crate::fill::Fill::NOTHING);
        assert_eq!(places(&mut t, area(1, 1, 2, 1)), [((5, 1), "B2:B3".into())]);
        assert_eq!((t.rows(), t.footer_rows()), (7, 1));
        assert!(t.cell(5, 1).content.is_empty() && t.cell(5, 1).style.fill.is_some());
        // Cells of the footer keep their place.
        t.type_text(6, 1, "8", &Locale::en_us());
        assert_eq!(places(&mut t, area(6, 1, 1, 1)), [((7, 1), "B7".into())]);
    }

    // T105 AC-3, T105 AC-5.
    #[test]
    fn t105_rows_put_their_results_after() {
        let mut t = table(&[(1, 1, "1"), (1, 2, "2")]);
        assert_eq!(places(&mut t, area(1, 1, 1, 2)), [((1, 3), "B2:C2".into())]);
        t.type_text(1, 3, "3", &Locale::en_us());
        assert_eq!(places(&mut t, area(1, 1, 1, 2)), [((1, 4), "B2:C2".into())]);
        assert_eq!(t.cols(), 5);
        // Whole rows, with a new column always.
        let whole = [((1, 5), "B2:E2".into()), ((2, 5), "B3:E3".into())];
        assert_eq!(places(&mut t, area(1, 0, 2, 5)), whole);
        assert_eq!(t.cols(), 6);
    }

    // T105 AC-4.
    #[test]
    fn t105_whole_columns_put_their_results_in_the_footer() {
        let mut t = table(&[(1, 1, "1"), (5, 1, "2")]);
        let whole = [((6, 1), "B".into()), ((6, 2), "C".into())];
        assert_eq!(places(&mut t, area(0, 1, 6, 2)), whole);
        assert_eq!((t.rows(), t.footer_rows()), (7, 1));
        // The footer that is there, when it has room.
        assert_eq!(places(&mut t, area(0, 1, 7, 1)), [((6, 1), "B".into())]);
        t.type_text(6, 1, "=SUM(B)", &Locale::en_us());
        assert_eq!(places(&mut t, area(0, 1, 7, 1)), [((7, 1), "B".into())]);
        assert_eq!((t.rows(), t.footer_rows()), (8, 2));
        t.set_footer_rows(MAX_HEADERS).unwrap();
        for row in 3..8 {
            t.type_text(row, 1, "7", &Locale::en_us());
        }
        assert!(t.make_quick_places(area(0, 1, 8, 1)).is_err());
    }

    // T105 AC-6.
    #[test]
    fn t105_an_empty_cell_reads_the_cells_beside_it() {
        let mut t = table(&[
            (0, 1, "Jan"),
            (1, 1, "1"),
            (2, 1, "2"),
            (1, 2, "3"),
            (5, 3, "4"),
        ]);
        assert_eq!(places(&mut t, area(3, 1, 1, 1)), [((3, 1), "B2:B3".into())]);
        assert_eq!(places(&mut t, area(1, 3, 1, 1)), [((1, 3), "B2:C2".into())]);
        assert_eq!(places(&mut t, area(4, 2, 1, 1)), []);
        // A cell with something is what the formula reads.
        assert_eq!(places(&mut t, area(1, 1, 1, 1)), [((3, 1), "B2".into())]);
    }

    // T105 AC-8.
    #[test]
    fn t008_a_calculation_reads_every_place() {
        let cells = [cells_text(&area(1, 1, 2, 1)), cells_text(&area(4, 2, 1, 1))];
        assert_eq!(calculation("SUM", &cells), "=SUM(B2:B3,C5)");
        assert_eq!(calculation("RANGE", &cells), "=MAX(B2:B3,C5)-MIN(B2:B3,C5)");
        let blank = "=COUNTBLANK(B2:B3)+COUNTBLANK(C5)";
        assert_eq!(calculation("COUNTBLANK", &cells), blank);
        for name in CALCULATIONS {
            assert!(Formula::parse(&calculation(name, &cells)).is_ok(), "{name}");
        }
    }
}

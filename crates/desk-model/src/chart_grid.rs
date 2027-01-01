// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The data of a chart as a table, with the names in its headers and empty
//! rows and columns after the values, which the panel Chart Data edits, and
//! back (C5-chart-data).

use desk_chart::{Chart, ChartData, SeriesStyle};
use desk_table::{
    Axis, Border, CellText, Content, HAlign, Line, LineChange, Lines, Locale, MAX_CELLS, Num,
    PartText, PartTexts, Rgba, TableStyle, Value, Values,
};

use crate::{RichText, Table};

/// How many empty rows and columns follow the data.
const SPARE: (usize, usize) = (24, 12);

/// The width of a column and the height of a row, in thousandths of a point.
const CELL: (u32, u32) = (64_000, 18_000);

/// The fill of the names, and the lines between the cells.
const NAMES: Rgba = Rgba::rgb(0xf6, 0xf6, 0xf9);
const LINES: Rgba = Rgba::rgb(0xd8, 0xd8, 0xdc);

/// How the panel draws the table.
fn look() -> TableStyle {
    let bold = PartText {
        bold: true,
        ..PartText::PLAIN
    };
    TableStyle {
        header_row_fill: Some(NAMES),
        header_column_fill: Some(NAMES),
        font: "Adwaita Sans".to_owned(),
        font_size: 9_500,
        texts: PartTexts {
            header_row: bold,
            header_column: bold,
            ..PartTexts::default()
        },
        padding: 3_000,
        lines: Lines::all(Line::new(Border::solid(500, LINES))),
        ..TableStyle::default()
    }
}

/// The most cells that the table of the data has, so that a chart of a file
/// does not fill the memory.
const MOST_CELLS: usize = 1 << 20;

/// Whether a table holds the data of a chart.
pub fn has_chart_grid(chart: &Chart) -> bool {
    let lines = chart.data.rows.len() + 1 + SPARE.0;
    let columns = chart.data.cols.len() + 1 + SPARE.1;
    lines.max(columns) <= MAX_CELLS as usize && lines * columns <= MOST_CELLS
}

/// The table of the data of a chart, for which [`has_chart_grid`]. Its columns
/// are as wide as those of `was`, the table that it takes the place of.
pub fn chart_grid(chart: &Chart, was: Option<&Table>) -> Table {
    let data = &chart.data;
    let mut grid = Table::new(
        (data.rows.len() + 1 + SPARE.0) as u32,
        (data.cols.len() + 1 + SPARE.1) as u32,
    );
    grid.style = look();
    grid.options.freeze_rows = true;
    grid.options.freeze_columns = true;
    for col in 0..grid.cols() {
        let kept = was.filter(|was| col < was.cols());
        grid.set_width(col, kept.map_or(CELL.0, |was| was.width(col)));
    }
    for row in 0..grid.rows() {
        grid.set_height(row, CELL.1);
        for col in 0..grid.cols() {
            grid.cell_mut(row, col).style.h_align = HAlign::Left;
        }
    }
    let across = (1..).zip(&data.cols).map(|(col, name)| (0, col, name));
    let down = (1..).zip(&data.rows).map(|(row, name)| (row, 0, name));
    for (row, col, name) in across.chain(down).filter(|(.., name)| !name.is_empty()) {
        grid.set_content(row, col, Content::Text(RichText::from_plain(name)));
    }
    for (row, values) in (1..).zip(&data.values) {
        for (col, value) in (1..).zip(values) {
            let Some(value) = *value else { continue };
            let series = if chart.series_in_rows { row } else { col } as usize - 1;
            let format = data.formats.get(series).cloned().flatten();
            let cell = grid.cell_mut(row, col);
            cell.content = match format.as_ref().map(|format| format.value_of(value.0)) {
                Some(Value::Date(_)) => Content::Date(value),
                Some(Value::Duration(_)) => Content::Duration(value),
                _ => Content::Number(value),
            };
            cell.format = format.unwrap_or_default();
        }
    }
    grid
}

/// Gives a chart the data of its table, whose cells have `values`. A series
/// keeps its look where its line went since the table was as `was`. False for a
/// table that is no longer one of the data of a chart, which changes nothing.
pub fn read_chart_grid(
    chart: &mut Chart,
    grid: &Table,
    was: &Table,
    values: &Values,
    locale: &Locale,
) -> bool {
    if (grid.header_rows(), grid.header_cols()) != (1, 1) {
        return false;
    }
    follow_series(chart, &grid.changes_since(was));
    let name = |row, col| grid.shown(values, row, col, locale).text;
    let mut data = ChartData {
        rows: (1..grid.rows()).map(|row| name(row, 0)).collect(),
        cols: (1..grid.cols()).map(|col| name(0, col)).collect(),
        values: Vec::new(),
        formats: Vec::new(),
    };
    let series_in_rows = chart.series_in_rows;
    let mut formats = vec![
        None;
        if series_in_rows {
            &data.rows
        } else {
            &data.cols
        }
        .len()
    ];
    let mut seen = vec![false; formats.len()];
    data.values = (1..grid.rows())
        .map(|row| {
            let number = |col| {
                let value = values.get(row, col);
                let (Value::Number(n) | Value::Date(n) | Value::Duration(n)) = value else {
                    return None;
                };
                let series = if series_in_rows { row } else { col } as usize - 1;
                // The first number of a series says how the chart writes them.
                if !std::mem::replace(&mut seen[series], true) {
                    formats[series] = grid.format(values, row, col).of_number_of(value);
                }
                Some(Num(*n))
            };
            (1..grid.cols()).map(number).collect()
        })
        .collect();
    let used = |names: &[String], any: &dyn Fn(usize) -> bool| {
        let last = (0..names.len()).rfind(|&at| !names[at].is_empty() || any(at));
        last.map_or(0, |last| last + 1)
    };
    let rows = used(&data.rows, &|row| {
        data.values[row].iter().any(Option::is_some)
    });
    let cols = used(&data.cols, &|col| {
        data.values.iter().any(|row| row[col].is_some())
    });
    data.rows.truncate(rows);
    data.cols.truncate(cols);
    data.normalize();
    formats.truncate(if series_in_rows { rows } else { cols });
    if formats.iter().any(Option::is_some) {
        data.formats = formats;
    }
    chart.data = data;
    true
}

/// Takes the looks of the series to where their lines went.
fn follow_series(chart: &mut Chart, changes: &[LineChange]) {
    let lines = if chart.series_in_rows {
        Axis::Rows
    } else {
        Axis::Columns
    };
    chart.styles_mut();
    let looks = &mut chart.series;
    for change in changes {
        match *change {
            LineChange::Shift { axis, at, count } if axis == lines && at > 0 => {
                let at = at as usize - 1;
                if count < 0 {
                    let end = (at + count.unsigned_abs() as usize).min(looks.len());
                    looks.drain(at.min(end)..end);
                } else if at < looks.len() {
                    let first = looks.len();
                    let new = (0..count as usize).map(|n| SeriesStyle::nth(first + n));
                    looks.splice(at..at, new);
                }
            }
            LineChange::Reorder(order) if order.axis == lines && order.from > 0 && order.to > 0 => {
                // One taken past the last series leaves the looks between.
                let last = (order.from + order.count).max(order.to + order.count) as usize - 1;
                for n in looks.len()..last {
                    looks.push(SeriesStyle::nth(n));
                }
                let from = order.from as usize - 1;
                let taken: Vec<_> = looks.drain(from..from + order.count as usize).collect();
                let to = order.to as usize - 1;
                looks.splice(to..to, taken);
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use desk_chart::ChartKind;
    use desk_table::Format;

    use super::*;

    /// What a chart takes from its table after `change`.
    fn changed(chart: &Chart, change: impl FnOnce(&mut Table)) -> Chart {
        let was = chart_grid(chart, None);
        let mut grid = was.clone();
        change(&mut grid);
        let mut new = chart.clone();
        let locale = Locale::default();
        let values = grid.values(0.0, &locale);
        assert!(read_chart_grid(&mut new, &grid, &was, &values, &locale));
        new
    }

    /// A chart of four series of three values, each series with a size of
    /// symbols of its own.
    fn chart(series_in_rows: bool) -> Chart {
        let mut chart = Chart::new(ChartKind::Line);
        chart.series_in_rows = series_in_rows;
        let (rows, cols) = if series_in_rows { (4, 3) } else { (3, 4) };
        let names = |what: &str, count: usize| (0..count).map(|n| format!("{what}{n}")).collect();
        chart.data = ChartData {
            rows: names("r", rows),
            cols: names("c", cols),
            values: (0..rows)
                .map(|row| {
                    let number = |col| Some(Num((row * 10 + col) as f64));
                    (0..cols).map(number).collect()
                })
                .collect(),
            formats: Vec::new(),
        };
        for (s, style) in chart.styles_mut().iter_mut().enumerate() {
            style.symbol_size = 10 + s as u8;
        }
        chart
    }

    fn sizes(chart: &Chart) -> Vec<u8> {
        let count = chart.series_count();
        (0..count).map(|s| chart.style(s).symbol_size).collect()
    }

    #[test]
    fn b217_ac7_the_table_gives_the_data_back() {
        for series_in_rows in [true, false] {
            let mut chart = chart(series_in_rows);
            assert_eq!(changed(&chart, |_| {}), chart);
            // An empty cell, a date and money, and a name of no letters.
            chart.data.values[1][1] = None;
            chart.data.rows[2] = String::new();
            chart.data.formats = vec![None; 4];
            chart.data.formats[0] = Format::Automatic.of_number_of(&Value::Date(45_000.0));
            chart.data.formats[2] = Some(Format::Percent {
                decimals: Some(1),
                thousands: false,
                negative: Default::default(),
            });
            assert!(chart.data.formats[0].is_some());
            assert_eq!(changed(&chart, |_| {}), chart);
        }
    }

    /// S-042: a file of another program can have a chart of more points than a
    /// table has rows.
    #[test]
    fn b217_ac7_a_chart_of_too_many_points_has_no_table() {
        let mut chart = chart(false);
        assert!(has_chart_grid(&chart));
        let data = |rows: usize, cols: usize| ChartData {
            rows: vec![String::new(); rows],
            cols: vec![String::new(); cols],
            values: vec![vec![None; cols]; rows],
            formats: Vec::new(),
        };
        chart.data = data(MAX_CELLS as usize - 25, 1);
        assert!(has_chart_grid(&chart));
        assert_eq!(chart_grid(&chart, None).rows(), MAX_CELLS);
        for (rows, cols) in [(MAX_CELLS as usize, 1), (1, 70_000), (2000, 2000)] {
            chart.data = data(rows, cols);
            assert!(!has_chart_grid(&chart), "{rows} by {cols}");
        }
    }

    #[test]
    fn b217_ac7_a_cell_takes_numbers_dates_and_durations_alone() {
        let locale = Locale::default();
        let chart = chart(true);
        let new = changed(&chart, |grid| {
            grid.type_text(1, 1, "2.5", &locale);
            grid.type_text(1, 2, "a word", &locale);
            grid.type_text(2, 1, "=B4*2", &locale);
            grid.type_text(3, 1, "1h 30m", &locale);
            grid.type_text(0, 1, "2027", &locale);
        });
        assert_eq!(new.data.values[0][0], Some(Num(2.5)));
        assert_eq!(new.data.values[0][1], None);
        assert_eq!(new.data.values[1][0], Some(Num(1.5 / 24.0 * 2.0)));
        assert_eq!(new.data.values[2][0], Some(Num(1.5 / 24.0)));
        assert!(matches!(new.data.formats[2], Some(Format::Duration { .. })));
        assert_eq!(new.data.cols[0], "2027");
    }

    #[test]
    fn b217_ac8_what_follows_the_data_makes_it_larger() {
        let locale = Locale::default();
        let new = changed(&chart(true), |grid| {
            grid.type_text(6, 4, "7", &locale);
            grid.type_text(0, 5, "last", &locale);
        });
        assert_eq!((new.data.rows.len(), new.data.cols.len()), (6, 5));
        assert!(new.data.is_consistent());
        assert_eq!(new.data.get(5, 3), Some(7.0));
        // Emptied again, it is as it was.
        let back = changed(&new, |grid| {
            grid.set_content(6, 4, Content::Empty);
            grid.set_content(0, 5, Content::Empty);
        });
        assert_eq!(back.data, chart(true).data);
        // With nothing left, there are no data.
        let none = changed(&new, |grid| *grid = Table::new(9, 9));
        assert_eq!((none.series_count(), none.category_count()), (0, 0));
    }

    #[test]
    fn b217_ac11_a_series_keeps_its_look() {
        for series_in_rows in [true, false] {
            let chart = chart(series_in_rows);
            let looks = |change: &dyn Fn(&mut Table)| {
                let new = changed(&chart, |grid| change(grid));
                (sizes(&new), new)
            };
            let size = |s: usize| chart.style(s).symbol_size;
            let own = SeriesStyle::nth(4).symbol_size;
            let done = "the change is allowed";
            let (left, _) = looks(&|grid| {
                if series_in_rows {
                    grid.delete_rows(2, 1).expect(done);
                } else {
                    grid.delete_cols(2, 1).expect(done);
                }
            });
            assert_eq!(left, [size(0), size(2), size(3)]);
            let (more, _) = looks(&|grid| {
                if series_in_rows {
                    grid.insert_rows(2, 1).expect(done);
                } else {
                    grid.insert_cols(2, 1).expect(done);
                }
            });
            assert_eq!(more, [size(0), own, size(1), size(2), size(3)]);
            let (moved, new) = looks(&|grid| {
                if series_in_rows {
                    grid.move_rows(1, 1, 3).expect(done);
                } else {
                    grid.move_cols(1, 1, 3).expect(done);
                }
            });
            assert_eq!(moved, [size(1), size(2), size(0), size(3)]);
            assert_eq!(new.series_name(2), chart.series_name(0));
            // One taken past the empty lines after the data.
            let (far, new) = looks(&|grid| {
                if series_in_rows {
                    grid.move_rows(1, 1, 6).expect(done);
                } else {
                    grid.move_cols(1, 1, 6).expect(done);
                }
            });
            assert_eq!((far.len(), far[5]), (6, size(0)));
            assert_eq!(new.series_name(5), chart.series_name(0));
            // The categories have no look.
            let (same, _) = looks(&|grid| {
                if series_in_rows {
                    grid.delete_cols(1, 1).expect(done);
                } else {
                    grid.move_rows(1, 1, 2).expect(done);
                }
            });
            assert_eq!(same, sizes(&chart));
        }
    }

    #[test]
    fn b217_ac10_a_table_without_its_names_changes_nothing() {
        let chart = chart(true);
        let was = chart_grid(&chart, None);
        let mut grid = was.clone();
        grid.delete_rows(0, 1).expect("the names go away");
        let locale = Locale::default();
        let mut new = chart.clone();
        let values = grid.values(0.0, &locale);
        assert!(!read_chart_grid(&mut new, &grid, &was, &values, &locale));
        assert_eq!(new, chart);
    }
}

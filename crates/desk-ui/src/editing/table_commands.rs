// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The commands of the rows, the columns and the cells of a table, the same
//! on a page, a sheet and a slide: delete, merge, sort, fill, resize, select
//! (B-122, SF-47).

use std::collections::BTreeSet;

use desk_model::table::{
    Area, Content, DateStyle, FillDirection, Format, Num, Split, Step, TimeStyle,
};

use super::TextEditor;
use super::objects::find;
use super::tables::{CellSelection, lines};

/// Rows, or columns, that follow one another: the first and how many.
fn runs(lines: &BTreeSet<u32>) -> Vec<(u32, u32)> {
    let mut runs: Vec<(u32, u32)> = Vec::new();
    for &line in lines {
        match runs.last_mut() {
            Some((first, count)) if *first + *count == line => *count += 1,
            _ => runs.push((line, 1)),
        }
    }
    runs
}

impl TextEditor {
    /// The rows, or the columns, that a command deletes: those selected, or
    /// the last one of a table selected whole (PS-2238, PS-2239).
    fn lines_to_delete(&self, rows: bool) -> BTreeSet<u32> {
        let mut found = lines(&self.areas_to_change(), rows);
        if self.selected_cells().is_none()
            && let Some(last) = found.pop_last()
        {
            found = BTreeSet::from([last]);
        }
        found
    }

    /// Deletes the selected rows (TAB-11). A table of a slide keeps its
    /// height.
    pub fn delete_rows(&self) {
        let rows = self.lines_to_delete(true);
        let heights = self.heights_to_keep();
        self.rearrange_table("Delete Row", |table, _| {
            if rows.len() < table.rows() as usize {
                for (row, count) in runs(&rows).into_iter().rev() {
                    let _ = table.delete_rows(row, count);
                }
                if let Some(heights) = heights {
                    let left = heights
                        .iter()
                        .zip(0..)
                        .filter(|(_, row)| !rows.contains(row));
                    let left: Vec<u32> = left.map(|(height, _)| *height).collect();
                    table.share_height(&left, heights.iter().map(|h| u64::from(*h)).sum());
                }
            }
        });
    }

    /// Deletes the selected columns (TAB-11). A table of a page or of a slide
    /// keeps its width.
    pub fn delete_cols(&self) {
        let columns = self.lines_to_delete(false);
        let on_sheet = self.is_spreadsheet();
        self.rearrange_table("Delete Column", |table, _| {
            if columns.len() < table.cols() as usize {
                let width = table.total_width();
                for (column, count) in runs(&columns).into_iter().rev() {
                    let _ = table.delete_cols(column, count);
                }
                if !on_sheet {
                    table.scale_width(width);
                }
            }
        });
    }

    /// The heights of the rows of a table on a slide, which keeps its height
    /// when rows are added or deleted, as in Keynote.
    pub(super) fn heights_to_keep(&self) -> Option<Vec<u32>> {
        let heights = self.is_presentation().then(|| self.row_heights());
        // None are known of a table that is not laid out.
        heights.filter(|heights| !heights.is_empty())
    }

    /// Merges the selected cells, or unmerges a merged cell (TAB-23, TAB-24).
    pub fn merge_cells(&self) {
        let locale = self.locale();
        self.rearrange_table("Merge Cells", |table, cells| {
            let area = cells.area(table);
            if area.rows == 1 && area.cols == 1 {
                return;
            }
            if table.merge_at(area.row, area.col) == Some(area) {
                table.unmerge(area.row, area.col);
            } else if table.merge(area, &locale).is_ok() {
                cells.anchor = (area.row, area.col);
                cells.focus = cells.anchor;
            }
        });
    }

    /// Unmerges the selected merged cells (TAB-24).
    pub fn unmerge_cells(&self) {
        let areas = self.areas_to_change();
        self.rearrange_table("Unmerge Cells", |table, _| {
            for (r, c) in areas.iter().flat_map(Area::cells) {
                if table
                    .merge_at(r, c)
                    .is_some_and(|m| (m.row, m.col) == (r, c))
                {
                    table.unmerge(r, c);
                }
            }
        });
    }

    /// Splits the selected cell into two rows or two columns, which the other
    /// cells of its row or its column go across (T063).
    pub fn split_cell(&self, how: Split) {
        self.rearrange_table("Split Cell", |table, cells| {
            let area = cells.area(table);
            if table.split(area.row, area.col, how).is_ok() {
                cells.anchor = (area.row, area.col);
                cells.focus = cells.anchor;
            }
        });
    }

    /// Sorts the body rows by the column of the cell selected (TAB-15).
    pub fn sort_rows(&self, ascending: bool) {
        self.leave_cell_for_change();
        let Some((table, _)) = self.table_selection() else {
            return;
        };
        let values = self.table_values(&table);
        self.rearrange_table("Sort", |table, cells| {
            let rows = super::tables::rows_to_sort(cells.area(table));
            table.sort(cells.focus.1, ascending, rows, &values);
        });
    }

    /// Fills the selected cells from the first row or column of them
    /// (TAB-19).
    pub fn fill_cells(&self, direction: FillDirection) {
        self.rearrange_table("Fill", |table, cells| {
            let area = cells.area(table);
            let (source, count) = match direction {
                FillDirection::Down => (Area { rows: 1, ..area }, area.rows - 1),
                FillDirection::Right => (Area { cols: 1, ..area }, area.cols - 1),
                FillDirection::Up => (
                    Area {
                        row: area.row_end() - 1,
                        rows: 1,
                        ..area
                    },
                    area.rows - 1,
                ),
                FillDirection::Left => (
                    Area {
                        col: area.col_end() - 1,
                        cols: 1,
                        ..area
                    },
                    area.cols - 1,
                ),
            };
            if count > 0 {
                table.fill(source, direction, count);
            }
        });
    }

    /// Empties the selected cells; `all` takes their formatting too.
    pub fn clear_cells(&self, all: bool) {
        let areas = self.areas_to_change();
        self.change_table("Clear", |table, _| {
            for area in areas {
                table.clear(area, all);
            }
        });
    }

    /// Fills the selected cells from the row above them, or from the column
    /// before them (NS-0139, NS-0140).
    pub fn fill_cells_from_beside(&self, above: bool) {
        self.rearrange_table("Fill", |table, cells| {
            let area = cells.area(table);
            // The first row has none above it, and the first column none
            // before it.
            if above && area.row > 0 {
                let source = Area {
                    row: area.row - 1,
                    rows: 1,
                    ..area
                };
                table.fill(source, FillDirection::Down, area.rows);
            } else if !above && area.col > 0 {
                let source = Area {
                    col: area.col - 1,
                    cols: 1,
                    ..area
                };
                table.fill(source, FillDirection::Right, area.cols);
            }
        });
    }

    /// Makes the selected rows or columns as high or wide as each other
    /// (TAB-13).
    pub fn distribute_cells(&self, rows: bool) {
        let areas = self.areas_to_change();
        let heights = self.row_heights();
        self.rearrange_table("Distribute", |table, _| {
            let lines: Vec<u32> = lines(&areas, rows).into_iter().collect();
            if rows {
                // As high as they show: text makes a row higher than it is
                // set to be.
                for row in &lines {
                    if let Some(height) = heights.get(*row as usize) {
                        table.set_height(*row, *height);
                    }
                }
                table.distribute_rows(&lines);
            } else {
                table.distribute_cols(&lines);
            }
        });
    }

    /// The height of the selected rows, or the width of the selected columns,
    /// in points: none when they differ (PS-0520, PS-0521).
    pub fn cells_size(&self, rows: bool) -> Option<f64> {
        let (table, areas) = self.table_areas(true)?;
        let lines = lines(&areas, rows).into_iter();
        let size = if rows {
            let shown = self.row_heights();
            let mut sizes = lines.map(|row| {
                let set = table.height(row);
                let shown = shown.get(row as usize).copied();
                shown.filter(|_| !table.options.fixed_rows).unwrap_or(set)
            });
            let first = sizes.next()?;
            sizes.all(|size| size.abs_diff(first) < 10).then_some(first)
        } else {
            let mut sizes = lines.map(|col| table.width(col));
            let first = sizes.next()?;
            sizes.all(|size| size == first).then_some(first)
        };
        size.map(|size| f64::from(size) / 1000.0)
    }

    /// Gives the selected rows a height, or the selected columns a width, in
    /// points.
    pub fn set_cells_size(&self, rows: bool, points: f64) {
        let size = (points * 1000.0).round() as u32;
        let name = if rows { "Row Height" } else { "Column Width" };
        let areas = self.areas_to_change();
        self.rearrange_table(name, |table, _| {
            for line in lines(&areas, rows) {
                if rows {
                    table.set_height(line, size);
                } else {
                    table.set_width(line, size);
                }
            }
        });
    }

    /// Makes the rows of the selected table grow with the text of their
    /// cells, or keep the height they show (PS-0522).
    pub fn set_rows_grow(&self, grow: bool) {
        self.leave_cell_for_change();
        let heights = self.row_heights();
        self.rearrange_table("Row Height", |table, _| {
            if !grow && !table.options.fixed_rows {
                for (row, height) in (0..).zip(&heights) {
                    table.set_height(row, *height);
                }
            }
            table.options.fixed_rows = !grow;
        });
    }

    /// Whether the rows, or the columns, selected are all headers, where one
    /// more is a header too (PS-1050, PS-1053).
    pub fn header_selected(&self, rows: bool) -> bool {
        self.table_selection().is_some_and(|(table, area)| {
            if rows {
                area.row_end() <= table.header_rows()
            } else {
                area.col_end() <= table.header_cols()
            }
        })
    }

    /// How high the rows of the selected table show, in thousandths of a
    /// point.
    fn row_heights(&self) -> Vec<u32> {
        let id = self.shown_cells().map(|cells| cells.id);
        let state = self.state.borrow();
        let id = id.or(state.objects.first().copied());
        let layout = Self::main_layout(&state);
        let placed = id.and_then(|id| find(layout, id));
        let laid = placed.and_then(|(_, placed)| placed.table.clone());
        laid.map_or_else(Vec::new, |laid| {
            let height = |edges: &[f32]| ((edges[1] - edges[0]) * 1000.0).round() as u32;
            laid.rows.windows(2).map(height).collect()
        })
    }

    /// Makes the selected rows as low, or the selected columns as wide, as
    /// their cells need (NS-0123, NS-0124). Those with nothing in them stay
    /// as they are.
    pub fn fit_cells(&self, rows: bool) {
        let lines = lines(&self.areas_to_change(), rows);
        self.fit_lines(rows, lines);
    }

    /// The same with some rows, or columns, of the selected table.
    pub(super) fn fit_lines(&self, rows: bool, lines: impl IntoIterator<Item = u32>) {
        let Some((table, _)) = self.table_selection() else {
            return;
        };
        let fixed = table.options.fixed_rows;
        if rows {
            let needs = if fixed {
                let document = self.document();
                crate::with_text_system(|system| desk_layout::row_needs(&document, &table, system))
            } else {
                Vec::new()
            };
            let filled =
                |row: &u32| (0..table.cols()).any(|col| !table.cell(*row, col).content.is_empty());
            let rows: Vec<u32> = lines.into_iter().filter(filled).collect();
            self.rearrange_table("Row Height", |table, _| {
                // The text makes the row as high as it needs, unless the rows
                // keep their height.
                for row in rows {
                    let need = needs.get(row as usize).copied().unwrap_or_default();
                    table.set_height(row, (need * 1000.0).ceil() as u32);
                }
            });
            return;
        }
        let document = self.document();
        let widths: Vec<(u32, u32)> = crate::with_text_system(|system| {
            lines
                .into_iter()
                .filter_map(|col| {
                    let need = desk_layout::column_need(&document, &table, col, system)?;
                    // Not a hair less, which would break the longest line.
                    Some((col, (need * 1000.0).ceil() as u32 + 10))
                })
                .collect()
        });
        self.rearrange_table("Column Width", |table, _| {
            for (col, width) in widths {
                table.set_width(col, width);
            }
        });
    }

    /// Puts the date of today, or the time now, in the selected cell
    /// (NS-0142, NS-0143).
    pub fn insert_now_in_cell(&self, time: bool) {
        let now = desk_model::table::now();
        self.change_table("Insert", |table, cells| {
            let (row, col) = cells.focus;
            let (value, date, time) = if time {
                (now, DateStyle::None, TimeStyle::Short)
            } else {
                (now.floor(), DateStyle::Short, TimeStyle::None)
            };
            table.set_content(row, col, Content::Date(Num(value)));
            let cell = table.cell_mut(row, col);
            if cell.format.is_automatic() {
                cell.format = Format::Typed(Box::new(Format::DateTime { date, time }));
            }
        });
    }

    /// Whether the text of the selected cells wraps, all of it.
    pub fn cells_wrap(&self) -> bool {
        self.table_areas(true).is_some_and(|(table, areas)| {
            let mut cells = areas.iter().flat_map(Area::cells);
            cells.all(|(row, col)| table.cell(row, col).style.wrap)
        })
    }

    /// Wraps the text of the selected cells, or lets it run on when all of it
    /// wraps (NS-0148).
    pub fn toggle_cells_wrap(&self) {
        let wrap = !self.cells_wrap();
        self.set_cell_style("Wrap Text", |style| style.wrap = wrap);
    }

    /// Whether the header rows, or the header columns, of the table stay in
    /// sight while its sheet scrolls.
    pub fn headers_stay(&self, rows: bool) -> bool {
        self.table_shown(true).is_some_and(|(table, _)| {
            if rows {
                table.options.freeze_rows
            } else {
                table.options.freeze_columns
            }
        })
    }

    /// Makes them stay, or go with the rest (T055).
    pub fn toggle_headers_stay(&self, rows: bool) {
        let name = if rows {
            "Freeze Header Rows"
        } else {
            "Freeze Header Columns"
        };
        self.change_table(name, |table, _| {
            let stay = if rows {
                &mut table.options.freeze_rows
            } else {
                &mut table.options.freeze_columns
            };
            *stay = !*stay;
        });
    }

    /// Turns the columns of the table to run the other way (NS-0147).
    pub fn reverse_table(&self) {
        self.change_table("Table Direction", |table, _| {
            table.options.right_to_left = !table.options.right_to_left;
        });
    }

    /// Selects the whole rows, or the whole columns, of the selected cells
    /// (NS-0131, NS-0132).
    pub fn select_whole(&self, rows: bool) {
        self.leave_cell_for_change();
        let Some(((table, area), cells)) = self.table_selection().zip(self.selected_cells()) else {
            return;
        };
        let (anchor, focus) = if rows {
            ((area.row, 0), (area.row_end() - 1, table.cols() - 1))
        } else {
            ((0, area.col), (table.rows() - 1, area.col_end() - 1))
        };
        self.mark_cells(CellSelection {
            anchor,
            focus,
            ..cells
        });
    }

    /// Selects all of the cells of the table; the first one stays the one of
    /// the keyboard.
    pub(super) fn select_table_cells(&self) {
        if let Some(((table, _), cells)) = self.table_selection().zip(self.selected_cells()) {
            self.mark_cells(CellSelection {
                anchor: (table.rows() - 1, table.cols() - 1),
                focus: (0, 0),
                ..cells
            });
        }
    }

    /// Goes to the first or the last cell with something in the row or the
    /// column of the cell in focus, or takes the selection there with
    /// `extend` (NS-0133 to NS-0136).
    pub fn select_end(&self, step: Step, extend: bool) {
        self.leave_cell_for_change();
        let Some(((table, _), cells)) = self.table_selection().zip(self.selected_cells()) else {
            return;
        };
        let values = self.table_values(&table);
        let Some(focus) = table.end_value(cells.focus, step, &values) else {
            return;
        };
        let anchor = if extend { cells.anchor } else { focus };
        self.put_cells(CellSelection {
            anchor,
            focus,
            ..cells
        });
    }
}

#[cfg(test)]
mod tests {
    use desk_model::table::{Content, Locale, Step, TableKind, Value};
    use gtk::gdk;

    use super::super::cell_typing::tests::{CONTROL, press, with_table};
    use super::super::formula_test::fill;
    use super::super::surfaces_test::{changes, select_cells};
    use super::*;

    /// The cells selected: the first, by row and column, and the one in
    /// focus.
    fn at(editor: &TextEditor) -> ((u32, u32), (u32, u32)) {
        let cells = editor.selected_cells().unwrap();
        (cells.anchor, cells.focus)
    }

    /// Fills cells of the table with text.
    fn hold(editor: &TextEditor, texts: &[(u32, u32, &str)]) {
        let locale = editor.locale();
        editor.change_table("Test", |table, _| {
            for (row, col, text) in texts {
                table.type_text(*row, *col, text, &locale);
            }
        });
    }

    fn number(editor: &TextEditor, id: desk_model::NodeId, row: u32, col: u32) -> f64 {
        let table = editor.table_of(id).unwrap();
        match table.values(0.0, &editor.locale()).get(row, col) {
            Value::Number(n) => *n,
            other => panic!("{other:?} at {row}, {col}"),
        }
    }

    /// AC-20 of docs/specs/B-122-rows-columns-bars.md, T063.
    #[test]
    fn b122_ac20_t063_a_cell_is_split_in_two() {
        with_table(|editor, id| {
            let room = || {
                let mut state = crate::commands::State::default();
                editor.selected_cell_state(&mut state);
                (state.split_rows, state.split_columns)
            };
            // A row as low as its text has no room for two.
            editor.select_cell(id, (2, 1));
            editor.change_table("Test", |table, _| table.set_height(2, 15_000));
            assert_eq!(room(), (false, true));
            editor.change_table("Test", |table, _| {
                table.set_height(2, 60_000);
                table.set_width(1, 12_000);
            });
            assert_eq!(room(), (true, false));
            editor.change_table("Test", |table, _| table.set_width(1, 90_000));
            assert_eq!(room(), (true, true));
            let size = || {
                let table = editor.table_of(id).unwrap();
                (table.rows(), table.cols())
            };
            let (rows, cols) = size();
            changes(editor, "rows", || editor.split_cell(Split::Rows));
            assert_eq!(size(), (rows + 1, cols));
            editor.select_cell(id, (2, 2));
            changes(editor, "columns", || editor.split_cell(Split::Columns));
            assert_eq!(size(), (rows + 1, cols + 1));
            let table = editor.table_of(id).unwrap();
            assert_eq!(table.span(2, 0), Area::between((2, 0), (3, 0)));
            assert_eq!((table.height(2), table.height(3)), (30_000, 30_000));
            // The merged cells beside it split too, and more than one cell not.
            select_cells(editor, id, (2, 0), (3, 0));
            assert_eq!(room(), (true, true));
            select_cells(editor, id, (4, 0), (4, 1));
            assert_eq!(room(), (false, false));
            // Five headers are the most that a table has.
            editor.change_table("Test", |table, _| {
                table
                    .set_header_rows(desk_model::table::MAX_HEADERS)
                    .unwrap();
                table.set_height(0, 60_000);
            });
            editor.select_cell(id, (0, 1));
            assert_eq!(room(), (false, true));
        });
    }

    /// AC-22 of docs/specs/B-122-rows-columns-bars.md, T051 and S122.
    #[test]
    fn b122_ac22_t051_s122_a_new_table_is_of_a_kind() {
        with_table(|editor, _| {
            for (kind, parts) in [
                (TableKind::Headers, (1, 1, 0)),
                (TableKind::Basic, (1, 0, 0)),
                (TableKind::Plain, (0, 0, 0)),
                (TableKind::Sums, (1, 1, 1)),
                (TableKind::Checklist, (1, 0, 0)),
                (TableKind::SumsChecklist, (1, 0, 1)),
            ] {
                editor.select_objects(Vec::new());
                changes(editor, "a kind", || {
                    editor.insert_table_of(None, Some(kind))
                });
                let id = super::super::surfaces_test::last(editor);
                let table = editor.table_of(id).unwrap();
                let is = (
                    table.header_rows(),
                    table.header_cols(),
                    table.footer_rows(),
                );
                assert_eq!(is, parts, "{kind:?}");
                let foot = table.rows() - 1;
                let sum = |col| table.cell(foot, col).content.formula().map(str::to_owned);
                if matches!(kind, TableKind::Sums | TableKind::SumsChecklist) {
                    assert_eq!(sum(0), None);
                    assert_eq!(sum(1), Some(format!("=SUM(B2:B{foot})")));
                } else {
                    assert!((0..table.cols()).all(|col| sum(col).is_none()));
                }
            }
        });
    }

    /// AC-1 and AC-2 of docs/specs/B-122-rows-columns-bars.md, T074.
    #[test]
    fn b122_ac1_ac2_rows_columns_and_values_are_selected() {
        with_table(|editor, id| {
            let (rows, cols) = {
                let table = editor.table_of(id).unwrap();
                (table.rows(), table.cols())
            };
            hold(editor, &[(2, 1, "1"), (2, 2, "=B3+1"), (4, 2, "3")]);
            select_cells(editor, id, (2, 1), (3, 2));
            editor.select_whole(true);
            assert_eq!(at(editor), ((2, 0), (3, cols - 1)));
            select_cells(editor, id, (2, 1), (3, 2));
            editor.select_whole(false);
            assert_eq!(at(editor), ((0, 1), (rows - 1, 2)));
            // The first and the last cell with something in them.
            editor.select_cell(id, (2, 3));
            editor.select_end(Step::Left, false);
            assert_eq!(at(editor), ((2, 1), (2, 1)));
            editor.select_end(Step::Right, true);
            assert_eq!(at(editor), ((2, 1), (2, 2)));
            // Ctrl and an arrow, as in the spreadsheets of GNOME.
            press(editor, gdk::Key::Down, CONTROL);
            assert_eq!(at(editor), ((4, 2), (4, 2)));
            press(
                editor,
                gdk::Key::Up,
                CONTROL | gdk::ModifierType::SHIFT_MASK,
            );
            assert_eq!(at(editor), ((4, 2), (2, 2)));
            // An empty row keeps the selection.
            editor.select_cell(id, (3, 0));
            press(editor, gdk::Key::Right, CONTROL);
            assert_eq!(at(editor), ((3, 0), (3, 0)));
            // From right to left, the arrows go the way they point.
            editor.reverse_table();
            editor.select_cell(id, (2, 3));
            press(editor, gdk::Key::Right, CONTROL);
            assert_eq!(at(editor), ((2, 1), (2, 1)));
        });
    }

    /// AC-5, T057, S123: as many as are selected, and one with the whole
    /// table selected.
    #[test]
    fn b122_ac5_rows_and_columns_are_added_and_deleted() {
        with_table(|editor, id| {
            let size = || {
                let table = editor.table_of(id).unwrap();
                (table.rows(), table.cols())
            };
            let (rows, cols) = size();
            hold(editor, &[(2, 1, "here")]);
            let found = |row, col| {
                let table = editor.table_of(id).unwrap();
                !table.cell(row, col).content.is_empty()
            };
            select_cells(editor, id, (2, 1), (3, 2));
            changes(editor, "two rows above", || editor.add_rows(false));
            assert!(size() == (rows + 2, cols) && found(4, 1));
            select_cells(editor, id, (4, 1), (5, 2));
            changes(editor, "two columns before", || editor.add_cols(false));
            assert!(size() == (rows + 2, cols + 2) && found(4, 3));
            select_cells(editor, id, (2, 1), (3, 2));
            changes(editor, "two rows less", || editor.delete_rows());
            select_cells(editor, id, (2, 1), (3, 2));
            changes(editor, "two columns less", || editor.delete_cols());
            assert!(size() == (rows, cols) && found(2, 1));
            editor.select_objects(vec![id]);
            changes(editor, "a row", || editor.add_rows(true));
            editor.select_objects(vec![id]);
            changes(editor, "a column", || editor.add_cols(false));
            assert!(size() == (rows + 1, cols + 1) && found(2, 2));
            // The only row stays, and so does the only column.
            let offered = || {
                use crate::commands::When;
                let mut state = crate::commands::State {
                    objects: 1,
                    tables: 1,
                    ..Default::default()
                };
                editor.selected_cell_state(&mut state);
                [
                    When::Rows,
                    When::Columns,
                    When::RowsAbove,
                    When::MoreColumns,
                ]
                .map(|when| when.holds(&state))
            };
            assert_eq!(offered(), [true; 4]);
            editor.change_table("One", |table, _| {
                let _ = table.set_header_rows(0);
                let _ = table.set_header_cols(0);
                table.delete_rows(1, rows).unwrap();
                table.delete_cols(1, cols).unwrap();
            });
            assert_eq!((size(), offered()), ((1, 1), [false, false, true, true]));
        });
    }

    /// AC-5, PS-2238, PS-2239, W128, S123: a table selected whole takes a row
    /// after its headers and one at the end, and loses the last row and the
    /// last column. On a page and on a slide it keeps its width, and on a slide
    /// its height.
    #[test]
    fn b161_ac5_a_whole_table_loses_its_last_row_and_its_last_column() {
        with_table(|editor, id| {
            let table = || editor.table_of(id).unwrap();
            let (rows, cols) = (table().rows(), table().cols());
            assert_eq!((table().header_rows(), table().footer_rows()), (1, 0));
            let last = (rows - 1, cols - 1);
            hold(editor, &[(1, 1, "first"), (last.0, last.1, "last")]);
            // Rows higher than their texts, which can be made lower.
            editor.change_table("Rows", |table, _| {
                (0..rows).for_each(|row| table.set_height(row, 60_000));
            });
            let holds = |row: u32, col: u32| !table().cell(row, col).content.is_empty();
            let tall = || editor.row_heights().iter().sum::<u32>();
            let whole = || editor.select_objects(vec![id]);
            let on_slide = editor.is_presentation();
            let keeps = |before: u32| tall().abs_diff(before) < 200;

            whole();
            let height = tall();
            changes(editor, "a row over the body", || editor.add_rows(false));
            assert!(holds(2, 1) && !holds(1, 1) && table().header_rows() == 1);
            assert_eq!(keeps(height), on_slide);
            assert_eq!(editor.selected_objects(), [id]);
            changes(editor, "a row at the end", || editor.add_rows(true));
            assert!(holds(rows, cols - 1) && table().rows() == rows + 2);

            let height = tall();
            changes(editor, "the last row", || editor.delete_rows());
            assert!(holds(rows, cols - 1) && table().rows() == rows + 1);
            assert_eq!(keeps(height), on_slide);
            let width = table().total_width();
            changes(editor, "the last column", || editor.delete_cols());
            assert!(holds(2, 1) && !holds(rows, cols - 2) && table().cols() == cols - 1);
            let same = table().total_width().abs_diff(width) < 100;
            assert_eq!(same, !editor.is_spreadsheet());
        });
    }

    /// AC-3, T078.
    #[test]
    fn b122_ac3_cells_are_filled_each_way_and_from_beside() {
        with_table(|editor, id| {
            hold(editor, &[(1, 1, "5"), (2, 1, "=B2*2"), (3, 3, "7")]);
            select_cells(editor, id, (2, 2), (2, 3));
            changes(editor, "from the column before", || {
                editor.fill_cells_from_beside(false);
            });
            // The formula reads the cell beside the one that it read.
            assert_eq!(number(editor, id, 2, 2), 0.0);
            select_cells(editor, id, (3, 1), (4, 1));
            changes(editor, "from the row above", || {
                editor.fill_cells_from_beside(true);
            });
            assert_eq!(number(editor, id, 4, 1), 40.0);
            select_cells(editor, id, (1, 3), (3, 3));
            changes(editor, "up", || editor.fill_cells(FillDirection::Up));
            assert_eq!(number(editor, id, 1, 3), 7.0);
            select_cells(editor, id, (3, 2), (3, 3));
            changes(editor, "left", || editor.fill_cells(FillDirection::Left));
            assert_eq!(number(editor, id, 3, 2), 7.0);
            // There is nothing above the first row.
            let before = editor.document();
            select_cells(editor, id, (0, 0), (0, 2));
            editor.fill_cells_from_beside(true);
            assert!(editor.document().objects() == before.objects());
        });
    }

    /// AC-4, T061.
    #[test]
    fn b122_ac4_rows_and_columns_take_the_size_of_what_they_hold() {
        with_table(|editor, id| {
            let long = &"A text that is much longer than its column is wide. ".repeat(4);
            hold(editor, &[(1, 1, long), (2, 1, "short"), (3, 2, "x")]);
            let shown = |row: usize| editor.row_heights()[row];
            let (tall, one) = (shown(1), shown(2));
            assert!(tall > one);
            let table = editor.table_of(id).unwrap();
            let (wide, empty) = (table.width(1), table.width(3));
            select_cells(editor, id, (1, 1), (1, 3));
            changes(editor, "the width", || editor.fit_cells(false));
            let table = editor.table_of(id).unwrap();
            assert!(table.width(1) <= wide && table.width(1) > wide / 2);
            assert!(table.width(2) < 40_000);
            assert_eq!(table.width(3), empty);
            assert_eq!(shown(1), tall);
            // With no wrap, the whole text is one line.
            editor.toggle_cells_wrap();
            changes(editor, "the width of one line", || editor.fit_cells(false));
            assert!(editor.table_of(id).unwrap().width(1) > 150_000);
            assert!(shown(1) < tall, "{} {tall}", shown(1));
            // A row set higher than its text goes back to it.
            select_cells(editor, id, (1, 1), (4, 1));
            editor.change_table("Test", |table, _| {
                for row in 1..5 {
                    table.set_height(row, 90_000);
                }
            });
            changes(editor, "the height", || editor.fit_cells(true));
            assert!(shown(1) < 40_000 && shown(3) < 40_000);
            assert_eq!(shown(4), 90_000);
            // Even rows are as high as what they showed, taken together.
            let all: u32 = (1..5).map(shown).sum();
            changes(editor, "even rows", || editor.distribute_cells(true));
            for row in 1..5 {
                assert!(shown(row).abs_diff(all / 4) < 20, "{row}");
            }
        });
    }

    /// NS-0053, NS-1595, NS-1616, NS-1626 (T074): Ctrl+Return goes from the
    /// text of a cell to the cell, and from the cells to their table.
    #[test]
    fn b122_ctrl_return_selects_the_table_of_the_cells() {
        with_table(|editor, id| {
            select_cells(editor, id, (1, 1), (1, 1));
            editor.edit_cell(None);
            let control = gtk::gdk::ModifierType::CONTROL_MASK;
            assert!(editor.cell_text_key(gtk::gdk::Key::Return, control));
            assert!(editor.selected_cells().is_some());
            assert!(editor.table_key(gtk::gdk::Key::Return, control));
            assert_eq!(editor.selected_objects(), [id]);
            assert!(editor.selected_cells().is_none());
        });
    }

    /// AC-5, T062, S124, T071, T084.
    #[test]
    fn b122_ac5_the_other_commands_of_cells() {
        with_table(|editor, id| {
            let cell = |row, col| editor.table_of(id).unwrap().cell(row, col).clone();
            editor.select_cell(id, (1, 1));
            changes(editor, "the date", || editor.insert_now_in_cell(false));
            let (Content::Date(day), today) = (cell(1, 1).content, desk_model::table::now()) else {
                panic!("a date")
            };
            assert!(day.0 == day.0.floor() && (today - day.0).abs() < 1.1);
            editor.select_cell(id, (2, 1));
            changes(editor, "the time", || editor.insert_now_in_cell(true));
            assert!(matches!(
                cell(2, 1).format.written(),
                Format::DateTime {
                    date: DateStyle::None,
                    time: TimeStyle::Short
                }
            ));
            // Text wraps or not in all the cells selected.
            select_cells(editor, id, (1, 1), (2, 2));
            assert!(editor.cells_wrap());
            editor.toggle_cells_wrap();
            assert!(!cell(2, 2).style.wrap && !editor.cells_wrap());
            editor.select_cell(id, (1, 2));
            editor.toggle_cells_wrap();
            select_cells(editor, id, (1, 1), (2, 2));
            editor.toggle_cells_wrap();
            assert!(cell(1, 1).style.wrap && editor.cells_wrap());
            // The merged cells among those selected come apart.
            changes(editor, "merge", || editor.merge_cells());
            select_cells(editor, id, (1, 0), (3, 3));
            changes(editor, "unmerge", || editor.unmerge_cells());
            assert!(editor.table_of(id).unwrap().merges().is_empty());
        });
    }

    /// T095 AC-1, T095 AC-3, T095 AC-4 and T095 AC-5: a sort on a page, a sheet
    /// and a slide, and where it is off.
    #[test]
    fn t095_the_rows_are_sorted_by_a_column() {
        with_table(|editor, id| {
            let words = ["lime", "Água", "fig", "apple"];
            for (row, word) in (1..).zip(words) {
                fill(editor, id, &[(row, 1, word), (row, 2, &row.to_string())]);
            }
            let order = || {
                let table = editor.table_of(id).unwrap();
                let numbers = (1..5).map(|row| table.source_text(row, 2, &Locale::en_us()));
                numbers.collect::<String>()
            };
            let sorts = || {
                let mut state = crate::commands::State::default();
                editor.selected_cell_state(&mut state);
                state.sorts
            };
            editor.select_cell(id, (2, 1));
            assert!(sorts());
            changes(editor, "sort", || editor.sort_rows(true));
            assert_eq!(order(), "2431");
            editor.sort_rows(false);
            assert_eq!(order(), "1342");
            // The rows of the cells selected alone.
            select_cells(editor, id, (3, 1), (4, 1));
            editor.sort_rows(true);
            assert_eq!(order(), "1324");
            // Off while merged cells cross them.
            select_cells(editor, id, (1, 3), (2, 3));
            editor.merge_cells();
            assert!(!sorts());
            editor.select_cell(id, (3, 1));
            assert!(!sorts());
            select_cells(editor, id, (3, 1), (4, 1));
            assert!(sorts());
        });
    }
}

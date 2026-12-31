// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! What the commands of tables do to them: sorting, filling, merging and
//! splitting cells, clearing, sizes and converting text.

use desk_formula::{CellRef, Formula, Value};

use crate::cell::{Cell, CellText, Content, Num};
use crate::format::Format;
use crate::table::{Area, MAX_HEADERS, Region, Table, TableError};

/// Which way cells are filled (TAB-19).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FillDirection {
    /// To the right.
    Right,
    /// To the left.
    Left,
    /// Down.
    Down,
    /// Up.
    Up,
}

/// The width of the column of the checkboxes of a checklist, in thousandths
/// of a point.
const CHECKBOX_COLUMN: u32 = 30_000;

/// The kinds of a new table, by its headers and its footer (T051).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TableKind {
    /// A header row and a header column.
    Headers,
    /// A header row.
    Basic,
    /// Neither.
    Plain,
    /// A header row, a header column and a footer row with the sum of each
    /// other column.
    Sums,
    /// A header row, and checkboxes in a narrow first column.
    Checklist,
    /// The same, with a footer row that has the sum of each other column.
    SumsChecklist,
}

/// How a cell is split (TAB-24).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Split {
    /// Into two rows.
    Rows,
    /// Into two columns.
    Columns,
}

/// What a value is sorted by: numbers first, then text, then true and false,
/// and empty cells last (TAB-15).
fn sort_key(value: &Value) -> (u8, f64, (String, String)) {
    let (rank, text) = match value {
        Value::Number(_) | Value::Date(_) | Value::Duration(_) => (0, None),
        Value::Text(text) => (1, Some(desk_formula::text_key(text))),
        Value::Bool(_) => (2, None),
        Value::Error(_) => (3, None),
        Value::Empty => (4, None),
    };
    let number = match value {
        Value::Bool(value) => f64::from(u8::from(*value)),
        _ if rank == 0 => value.to_number().unwrap_or(0.0),
        _ => 0.0,
    };
    (rank, number, text.unwrap_or_default())
}

/// A series of names that a fill continues: months or weekdays of a
/// language, in full or short.
struct Series {
    /// The names, in lower case.
    names: Vec<String>,
    /// Whether the names are of Portuguese or English, which one cell
    /// alone starts, as before the other languages.
    familiar: bool,
    /// Whether the names are in full. Of the other languages, one cell
    /// alone starts only a series of full names, with a name longer than
    /// three letters, so that a short word of one language, as "do" or
    /// "h", is not taken for a day of another.
    full: bool,
}

/// The names of months and weekdays that a fill continues, in every
/// language Desk has the words of, in full and short (B-043). Portuguese
/// and English come first, as they did before the other languages, so
/// that a lone "jan" goes on as it did.
static SERIES: std::sync::LazyLock<Vec<Series>> = std::sync::LazyLock::new(|| {
    let first = |w: &&crate::Words| match w.code {
        "pt" => 0,
        "en" => 1,
        _ => 2,
    };
    let mut languages: Vec<&crate::Words> = crate::WORDS.to_vec();
    languages.sort_by_key(first);
    let mut series: Vec<Series> = Vec::new();
    for words in languages {
        let familiar = matches!(words.code, "pt" | "en");
        for (names, full) in [
            (&words.months[..], true),
            (&words.months_of[..], true),
            (&words.short_months[..], false),
            (&words.weekdays[..], true),
            (&words.short_weekdays[..], false),
        ] {
            let names: Vec<String> = names.iter().map(|n| n.to_lowercase()).collect();
            if !series.iter().any(|s| s.names == names) {
                series.push(Series {
                    names,
                    familiar,
                    full,
                });
            }
        }
    }
    series
});

/// Where a name is in a series.
fn position_in(series: usize, text: &str) -> Option<usize> {
    let lower = text.trim().to_lowercase();
    SERIES.get(series)?.names.iter().position(|n| *n == lower)
}

/// The first series that holds every name, and where each is in it. Short
/// names are shared: "jan" is Portuguese and English, so "Jan", "Feb" go
/// by the English names, where the first series holding "jan" alone,
/// the Portuguese, had no "feb".
fn series_of(texts: &[String]) -> Option<(usize, Vec<usize>)> {
    (0..SERIES.len()).find_map(|s| {
        let series = &SERIES[s];
        if let [text] = texts
            && !series.familiar
            && !(series.full && text.trim().chars().count() > 3)
        {
            return None;
        }
        let positions: Option<Vec<usize>> = texts.iter().map(|t| position_in(s, t)).collect();
        positions.map(|p| (s, p))
    })
}

/// A name of a series in the case of the example: capitalized or not.
fn in_case_of(name: &str, example: &str) -> String {
    if example.chars().next().is_some_and(char::is_uppercase) {
        let mut c = name.chars();
        c.next()
            .map(|f| f.to_uppercase().collect::<String>() + c.as_str())
            .unwrap_or_default()
    } else {
        name.to_owned()
    }
}

impl<T: CellText> Table<T> {
    /// The body rows that a sort of `rows`, or of the whole body, orders. None
    /// when there are fewer than two, or when merged cells cross some of them,
    /// which no order keeps whole (T095).
    pub fn sorted_rows(&self, rows: Option<(u32, u32)>) -> Option<(u32, u32)> {
        let (first, last) = rows.unwrap_or((0, self.rows()));
        let (start, end) = (first.max(self.body_start()), last.min(self.body_end()));
        let area = Area {
            row: start,
            col: 0,
            rows: end.checked_sub(start).filter(|rows| *rows > 1)?,
            cols: self.cols(),
        };
        let crossed = self.merges.over(&area).iter().any(|merge| merge.rows > 1);
        (!crossed).then_some((start, end))
    }

    /// Sorts the body rows of an area by the values of a column, in the
    /// order of TAB-15; `rows` none sorts the whole body. Header and
    /// footer rows stay. `values` are those of its cells.
    pub fn sort(
        &mut self,
        col: u32,
        ascending: bool,
        rows: Option<(u32, u32)>,
        values: &crate::Values,
    ) {
        if col >= self.cols() {
            return;
        }
        let Some((start, end)) = self.sorted_rows(rows) else {
            return;
        };
        let mut order: Vec<u32> = (start..end).collect();
        let keys: Vec<_> = (start..end)
            .map(|row| sort_key(values.get(row, col)))
            .collect();
        order.sort_by(|a, b| {
            let (x, y) = (&keys[(*a - start) as usize], &keys[(*b - start) as usize]);
            let o = (x.0.cmp(&y.0))
                .then(x.1.total_cmp(&y.1))
                .then_with(|| x.2.cmp(&y.2));
            // Empty cells stay last either way.
            if !ascending && x.0 != 4 && y.0 != 4 {
                o.reverse()
            } else {
                o
            }
        });
        // The cells merged in a row go along with it.
        let mut places: Vec<u32> = (0..self.rows()).collect();
        for (to, from) in (start..).zip(&order) {
            places[*from as usize] = to;
        }
        self.move_merges(|merge| {
            Some(Area {
                row: places[merge.row as usize],
                ..*merge
            })
        });
        let old = self.rows.clone();
        for (to, from) in (start..).zip(order) {
            if to == from {
                continue;
            }
            let from_row = &old[from as usize];
            let mut cells = from_row.cells.clone();
            for cell in &mut cells {
                // A formula and the rules move with their row.
                cell.move_references(0, i64::from(to) - i64::from(from));
            }
            // The lines stay where they are.
            let row = self.row_mut(to);
            row.cells = cells;
            row.height = from_row.height;
        }
    }

    /// Fills cells from the selected ones in a direction, up to `count`
    /// rows or columns beyond them, as dragging the fill handle does
    /// (TAB-19): a sequence of numbers, dates, months or weekdays when the
    /// source has one, or the source repeated otherwise. Formulas move,
    /// and the format and fill come along; comments do not.
    pub fn fill(&mut self, source: Area, direction: FillDirection, count: u32) {
        let vertical = matches!(direction, FillDirection::Down | FillDirection::Up);
        let lines = if vertical { source.cols } else { source.rows };
        let len = if vertical { source.rows } else { source.cols };
        for line in 0..lines {
            // The cells of the source along the direction, in order.
            let src: Vec<(u32, u32)> = (0..len)
                .map(|k| {
                    if vertical {
                        (source.row + k, source.col + line)
                    } else {
                        (source.row + line, source.col + k)
                    }
                })
                .collect();
            let cells: Vec<Cell<T>> = src.iter().map(|(r, c)| self.cell(*r, *c).clone()).collect();
            let backward = matches!(direction, FillDirection::Up | FillDirection::Left);
            let step = sequence_step(&cells);
            for k in 1..=count {
                let (r, c) = match direction {
                    FillDirection::Down => (source.row_end() - 1 + k, source.col + line),
                    FillDirection::Up => match source.row.checked_sub(k) {
                        Some(r) => (r, source.col + line),
                        None => break,
                    },
                    FillDirection::Right => (source.row + line, source.col_end() - 1 + k),
                    FillDirection::Left => match source.col.checked_sub(k) {
                        Some(c) => (source.row + line, c),
                        None => break,
                    },
                };
                if r >= self.rows() || c >= self.cols() {
                    break;
                }
                let from_index = if backward {
                    (len - 1 - (k - 1) % len) as usize
                } else {
                    ((k - 1) % len) as usize
                };
                let from = &cells[from_index];
                let (fr, fc) = src[from_index];
                let mut cell = from.clone();
                cell.comment = None;
                cell.objects = Default::default();
                // A cell filled is in no tracked change of the one it
                // comes from (REV-05).
                cell.tracked = None;
                let offset = |n: u32| if backward { -(n as f64) } else { n as f64 };
                cell.content = match (&step, &from.content) {
                    (Some(Step::Number(d)), Content::Number(_)) => {
                        let last = number_of(&cells[if backward { 0 } else { cells.len() - 1 }]);
                        Content::Number(Num(last + d * offset(k)))
                    }
                    (Some(Step::Date(d)), Content::Date(_)) => {
                        let last = number_of(&cells[if backward { 0 } else { cells.len() - 1 }]);
                        Content::Date(Num(last + d * offset(k)))
                    }
                    (Some(Step::Named(s, d)), Content::Text(t)) => {
                        let names = &SERIES[*s].names;
                        let last_text =
                            match &cells[if backward { 0 } else { cells.len() - 1 }].content {
                                Content::Text(t) => t.plain(),
                                _ => String::new(),
                            };
                        let last = position_in(*s, &last_text).unwrap_or(0) as i64;
                        let n = names.len() as i64;
                        let pos = (last + d * offset(k) as i64).rem_euclid(n) as usize;
                        Content::Text(T::from_plain(&in_case_of(&names[pos], &t.plain())))
                    }
                    (_, Content::Formula(f)) => match Formula::parse(f) {
                        Ok(parsed) => Content::Formula(
                            parsed
                                .moved(i64::from(c) - i64::from(fc), i64::from(r) - i64::from(fr))
                                .to_string(),
                        ),
                        Err(_) => from.content.clone(),
                    },
                    _ => from.content.clone(),
                };
                cell.rules = crate::conditional::map_rule_cells(&cell.rules, &mut |at| {
                    at.moved(i64::from(c) - i64::from(fc), i64::from(r) - i64::from(fr))
                });
                *self.cell_mut(r, c) = cell;
            }
        }
    }

    /// Merges the cells of an area into one (TAB-23). They must all be of
    /// one region. The texts are joined, with tabs across and line breaks
    /// down, as in Pages 15.4, and the merged cell takes the look of the
    /// top left cell. Numbers, dates and formulas joined with text are
    /// written as they are typed in `locale`.
    pub fn merge(&mut self, area: Area, locale: &crate::Locale) -> Result<(), TableError> {
        if area.row_end() > self.rows() || area.col_end() > self.cols() {
            return Err(TableError::OutOfRange);
        }
        if area.rows * area.cols < 2 {
            return Ok(());
        }
        let region = self.region(area.row, area.col);
        let region_of = |r, c| match self.region(r, c) {
            Region::HeaderColumn | Region::Body
                if region == Region::Body || region == Region::HeaderColumn =>
            {
                self.region(r, c) == region
            }
            other => other == region,
        };
        if !area.cells().all(|(r, c)| region_of(r, c)) {
            return Err(TableError::MixedRegions);
        }
        // Merged cells inside the area are taken in; ones that cross its
        // edge make it fail.
        let mut whole = area;
        let inside = self.merges.over(&area);
        for m in &inside {
            if !(area.contains(m.row, m.col) && area.contains(m.row_end() - 1, m.col_end() - 1)) {
                return Err(TableError::CutsMerge);
            }
            whole = whole.union(m);
        }
        let look = &self.cell(whole.row, whole.col).style;
        let mut row_texts = Vec::new();
        let mut first_value: Option<Content<T>> = None;
        for r in whole.row..whole.row_end() {
            let mut parts = Vec::new();
            for c in whole.col..whole.col_end() {
                let cell = self.cell(r, c);
                let text = match &cell.content {
                    Content::Empty => continue,
                    Content::Text(t) => t.clone(),
                    other => {
                        if first_value.is_none() {
                            first_value = Some(other.clone());
                        }
                        T::from_plain(&self.source_text(r, c, locale))
                    }
                };
                parts.push(text.in_look(&cell.style, look, self));
            }
            if !parts.is_empty() {
                row_texts.push(T::join(&parts, true));
            }
        }
        let content = match (row_texts.len(), first_value) {
            (0, _) => Content::Empty,
            (1, Some(v)) if matches!(self.count_filled(whole), 1) => v,
            (1, _) => Content::Text(row_texts.remove(0)),
            _ => Content::Text(T::join(&row_texts, false)),
        };
        // The objects in the cells go into the merged one, in order (W106).
        let objects: Vec<_> = whole
            .cells()
            .flat_map(|(r, c)| self.cell(r, c).objects.iter().copied().collect::<Vec<_>>())
            .collect();
        // The joined text goes where the first of its links goes (T093).
        let link = whole
            .cells()
            .find_map(|(r, c)| self.cell(r, c).linked().cloned());
        for (r, c) in whole.cells().collect::<Vec<_>>() {
            if (r, c) != (whole.row, whole.col) {
                let cleared = self.cell(r, c).cleared();
                *self.cell_mut(r, c) = Cell {
                    comment: None,
                    ..cleared
                };
            }
        }
        let merged = self.cell_mut(whole.row, whole.col);
        merged.content = content;
        merged.objects = objects.into();
        merged.link = link;
        let merges = self.merges_mut();
        for m in inside {
            merges.remove(m);
        }
        merges.add(whole);
        Ok(())
    }

    fn count_filled(&self, area: Area) -> usize {
        area.cells()
            .filter(|(r, c)| !self.cell(*r, *c).content.is_empty())
            .count()
    }

    /// Gives an empty table the headers and the footer of a kind (T051). One
    /// too small for them keeps those it has.
    pub fn set_kind(&mut self, kind: TableKind) {
        let (rows, cols, footer) = match kind {
            TableKind::Headers => (1, 1, 0),
            TableKind::Basic => (1, 0, 0),
            TableKind::Plain => (0, 0, 0),
            TableKind::Sums => (1, 1, 1),
            TableKind::Checklist => (1, 0, 0),
            TableKind::SumsChecklist => (1, 0, 1),
        };
        let checked = matches!(kind, TableKind::Checklist | TableKind::SumsChecklist);
        if self.rows() <= rows + footer || self.cols() <= cols {
            return;
        }
        (self.header_rows, self.header_cols, self.footer_rows) = (rows, cols, footer);
        if checked {
            self.set_width(0, CHECKBOX_COLUMN);
            for row in self.body_start()..self.body_end() {
                let cell = self.cell_mut(row, 0);
                (cell.format, cell.content) = (Format::Checkbox, Format::Checkbox.start());
            }
        }
        let first = cols.max(u32::from(checked));
        for col in (0..self.cols()).filter(|col| footer > 0 && *col >= first) {
            let ends = [self.body_start(), self.body_end() - 1].map(|row| CellRef::new(col, row));
            let sum = format!("=SUM({}:{})", ends[0], ends[1]);
            self.set_content(self.rows() - 1, col, Content::Formula(sum));
        }
    }

    /// Splits merged cells back into their cells.
    pub fn unmerge(&mut self, row: u32, col: u32) {
        if let Some(merged) = self.merge_at(row, col) {
            self.merges_mut().remove(merged);
        }
    }

    /// Splits a cell into two rows or two columns of the same size
    /// (TAB-24). Merged cells of two or more rows or columns are split in
    /// the middle; a single cell gets a new row or column beside it, and
    /// the other cells of that row or column are merged across it so they
    /// stay as they were. The text stays in the first part.
    pub fn split(&mut self, row: u32, col: u32, how: Split) -> Result<(), TableError> {
        if row >= self.rows() || col >= self.cols() {
            return Err(TableError::OutOfRange);
        }
        let span = self.span(row, col);
        let len = match how {
            Split::Rows => span.rows,
            Split::Columns => span.cols,
        };
        if len >= 2 {
            let first = len.div_ceil(2);
            self.merges_mut().remove(span);
            let (a, b) = match how {
                Split::Rows => (
                    Area {
                        rows: first,
                        ..span
                    },
                    Area {
                        row: span.row + first,
                        rows: len - first,
                        ..span
                    },
                ),
                Split::Columns => (
                    Area {
                        cols: first,
                        ..span
                    },
                    Area {
                        col: span.col + first,
                        cols: len - first,
                        ..span
                    },
                ),
            };
            for part in [a, b] {
                if part.rows * part.cols > 1 {
                    self.merges_mut().add(part);
                }
            }
            return Ok(());
        }
        // The new line is of the part of the table of the one it halves.
        let (at, headers, footers) = match how {
            Split::Rows => (span.row_end(), self.header_rows(), self.footer_rows()),
            Split::Columns => (span.col_end(), self.header_cols(), 0),
        };
        let header = at <= headers;
        let footer = footers > 0 && at > self.body_end();
        if (header && headers == MAX_HEADERS) || (footer && footers == MAX_HEADERS) {
            return Err(TableError::BadSize);
        }
        match how {
            Split::Rows => {
                let half = self.height(span.row) / 2;
                self.insert_rows(at, 1)?;
                self.set_height(span.row, half);
                self.set_height(at, half);
                if header {
                    self.set_header_rows(headers + 1)?;
                }
            }
            Split::Columns => {
                let half = self.width(span.col) / 2;
                self.insert_cols(at, 1)?;
                self.set_width(span.col, half);
                self.set_width(at, half);
                if header {
                    self.set_header_cols(headers + 1)?;
                }
            }
        }
        let new = match how {
            Split::Rows => Area { row: at, ..span },
            Split::Columns => Area { col: at, ..span },
        };
        if new.rows * new.cols > 1 {
            self.merges_mut().add(new);
        }
        // The other cells of the line grow over the new one when they end with
        // it. One that went past it was grown by the insertion already.
        let beside = match how {
            Split::Rows => Area::between((span.row, 0), (span.row, self.cols() - 1)),
            Split::Columns => Area::between((0, span.col), (self.rows() - 1, span.col)),
        };
        for (r, c) in beside.cells() {
            if span.contains(r, c) {
                continue;
            }
            let was = self.span(r, c);
            let grown = match how {
                Split::Rows if was.row_end() == at => Area {
                    rows: was.rows + 1,
                    ..was
                },
                Split::Columns if was.col_end() == at => Area {
                    cols: was.cols + 1,
                    ..was
                },
                _ => continue,
            };
            if was.rows * was.cols > 1 {
                self.merges_mut().remove(was);
            }
            self.merges_mut().add(grown);
        }
        // The insertion may have filled them with the formula of the column.
        let fresh = match how {
            Split::Rows => Area::between((at, 0), (at, self.cols() - 1)),
            Split::Columns => Area::between((0, at), (self.rows() - 1, at)),
        };
        for (r, c) in fresh.cells() {
            if !self.cell(r, c).content.is_empty() {
                let cleared = self.cell(r, c).cleared();
                *self.cell_mut(r, c) = cleared;
            }
        }
        Ok(())
    }

    /// Clears what an area holds: only the content, or with "Clear All"
    /// also the fill, format, rules and comments (TAB-16).
    pub fn clear(&mut self, area: Area, all: bool) {
        for (r, c) in area.cells().collect::<Vec<_>>() {
            if r >= self.rows() || c >= self.cols() {
                continue;
            }
            if all {
                // In the tracked change it was in, which keeps what it
                // was (REV-05).
                let tracked = self.cell(r, c).tracked.clone();
                *self.cell_mut(r, c) = Cell {
                    tracked,
                    ..Cell::default()
                };
            } else {
                let cell = self.cell_mut(r, c);
                cell.content = Content::Empty;
                if cell.format.is_automatic() || cell.format.is_control() {
                    cell.format = Format::Automatic;
                }
                // The objects in its lines are of what it holds (W106).
                cell.objects = Default::default();
                cell.link = None;
            }
        }
    }

    /// Gives some rows the same height, their average, as "Distribute
    /// Rows Evenly" (TAB-13); the rows need not be next to each other.
    pub fn distribute_rows(&mut self, rows: &[u32]) {
        let valid: Vec<u32> = rows.iter().copied().filter(|r| *r < self.rows()).collect();
        if valid.is_empty() {
            return;
        }
        let total: u64 = valid.iter().map(|r| u64::from(self.height(*r))).sum();
        let each = (total / valid.len() as u64) as u32;
        for r in valid {
            self.set_height(r, each);
        }
    }

    /// Gives some columns the same width, their average (TAB-13).
    pub fn distribute_cols(&mut self, cols: &[u32]) {
        let valid: Vec<u32> = cols.iter().copied().filter(|c| *c < self.cols()).collect();
        if valid.is_empty() {
            return;
        }
        let total: u64 = valid.iter().map(|c| u64::from(self.width(*c))).sum();
        let each = (total / valid.len() as u64) as u32;
        for c in valid {
            self.set_width(c, each);
        }
    }

    /// Makes the table as wide as `width`, keeping the proportions of the
    /// columns, as dragging its handle does (TAB-03).
    pub fn scale_width(&mut self, width: u32) {
        let total = u64::from(self.total_width().max(1));
        let widths = self.widths_mut();
        for w in widths.iter_mut() {
            *w = ((u64::from(*w) * u64::from(width) / total) as u32).max(6_000);
        }
    }

    /// The table as text, as "Convert Table to Text" makes it: a tab
    /// between cells and a line between rows (TAB-05), with formulas as
    /// their values.
    pub fn to_text(&self, values: &crate::Values, locale: &crate::Locale) -> String {
        let mut lines = Vec::new();
        for r in 0..self.rows() {
            let row: Vec<String> = (0..self.cols())
                .map(|c| match &self.cell(r, c).content {
                    Content::Text(t) => t.plain().replace(['\n', '\t'], " "),
                    _ => self.shown(values, r, c, locale).text,
                })
                .collect();
            lines.push(row.join("\t"));
        }
        lines.join("\n")
    }

    /// A table from text, as "Convert Text to Table" makes it: a row for
    /// each line and a column for each tab (TAB-05).
    pub fn from_text(text: &str, locale: &crate::Locale) -> Self {
        let rows: Vec<Vec<String>> = text
            .lines()
            .map(|l| l.split('\t').map(str::to_owned).collect())
            .collect();
        Self::from_rows(&rows, locale)
    }
}

enum Step {
    Number(f64),
    Date(f64),
    Named(usize, i64),
}

fn number_of<T: CellText>(cell: &Cell<T>) -> f64 {
    match &cell.content {
        Content::Number(n) | Content::Date(n) | Content::Duration(n) => n.0,
        _ => 0.0,
    }
}

/// The step of the sequence that cells start: the same step between
/// numbers, dates or names of months and weekdays; one cell with a month
/// or weekday steps by one, and one number repeats (TAB-19).
fn sequence_step<T: CellText>(cells: &[Cell<T>]) -> Option<Step> {
    if cells
        .iter()
        .all(|c| matches!(c.content, Content::Number(_)))
        && cells.len() >= 2
    {
        let v: Vec<f64> = cells.iter().map(number_of).collect();
        let d = v[1] - v[0];
        if v.windows(2).all(|w| ((w[1] - w[0]) - d).abs() < 1e-9) {
            return Some(Step::Number(d));
        }
        return None;
    }
    if cells.iter().all(|c| matches!(c.content, Content::Date(_))) {
        if cells.len() == 1 {
            return Some(Step::Date(1.0));
        }
        let v: Vec<f64> = cells.iter().map(number_of).collect();
        let d = v[1] - v[0];
        if v.windows(2).all(|w| ((w[1] - w[0]) - d).abs() < 1e-9) {
            return Some(Step::Date(d));
        }
        return None;
    }
    let texts: Option<Vec<String>> = cells
        .iter()
        .map(|c| match &c.content {
            Content::Text(t) => Some(t.plain()),
            _ => None,
        })
        .collect();
    let (series, positions) = series_of(&texts?)?;
    if positions.len() == 1 {
        return Some(Step::Named(series, 1));
    }
    let n = SERIES.get(series)?.names.len() as i64;
    let d = (*positions.get(1)? as i64 - *positions.first()? as i64).rem_euclid(n);
    if positions
        .windows(2)
        .all(|w| (w[1] as i64 - w[0] as i64).rem_euclid(n) == d)
    {
        Some(Step::Named(series, d))
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Locale;

    fn table(rows: &[&[&str]]) -> Table<String> {
        let rows: Vec<Vec<String>> = rows
            .iter()
            .map(|r| r.iter().map(|s| (*s).to_owned()).collect())
            .collect();
        Table::from_rows(&rows, &Locale::en_us())
    }

    fn texts(t: &Table<String>, col: u32) -> Vec<String> {
        (0..t.rows())
            .map(|r| t.source_text(r, col, &Locale::en_us()))
            .collect()
    }

    #[test]
    fn rev_05_cells_filled_or_copied_are_in_no_tracked_change() {
        let mut t = table(&[&["a", ""], &["", ""], &["", ""]]);
        t.cell_mut(0, 0).tracked = Some(std::sync::Arc::new(crate::Tracked {
            change: std::num::NonZeroU64::new(7).unwrap(),
            content: Content::Text("z".into()),
            format: crate::Format::Automatic,
            style: t.cell(0, 0).style.clone(),
            others: false,
        }));
        t.fill(Area::between((0, 0), (0, 0)), FillDirection::Down, 2);
        assert!(t.cell(0, 0).tracked.is_some());
        assert!(t.cell(1, 0).tracked.is_none() && t.cell(2, 0).tracked.is_none());
        let copied = t.copy_cells(&[Area::cell(0, 0)], &t.values(0.0, &Locale::en_us()));
        let whole = crate::Paste::Whole;
        t.paste_cells(
            &[Area::cell(0, 1)],
            &copied.unwrap(),
            whole,
            &Locale::en_us(),
        );
        assert_eq!(t.cell(0, 1).content, t.cell(0, 0).content);
        assert!(t.cell(0, 1).tracked.is_none());
        assert!(t.cell(0, 0).tracked.is_some());
        let out = t.sub_table(Area::between((0, 0), (0, 0)));
        assert!(out.cell(0, 0).tracked.is_none());
        // Moved, a cell keeps its change.
        t.move_cells(Area::between((0, 0), (0, 0)), (2, 1));
        assert!(t.cell(2, 1).tracked.is_some());
    }

    #[test]
    fn tab_15_sort_puts_numbers_text_booleans_then_empty() {
        let mut t = table(&[&["Nome"], &["b"], &[""], &["TRUE"], &["10"], &["a"], &["2"]]);
        t.set_header_rows(1).unwrap();
        let values = t.values(0.0, &Locale::en_us());
        t.sort(0, true, None, &values);
        assert_eq!(texts(&t, 0), ["Nome", "2", "10", "a", "b", "TRUE", ""]);
        let values = t.values(0.0, &Locale::en_us());
        t.sort(0, false, None, &values);
        assert_eq!(texts(&t, 0), ["Nome", "TRUE", "b", "a", "10", "2", ""]);
    }

    /// T095 AC-2: the order of the guide of Numbers, and accents, which come
    /// with their letters.
    #[test]
    fn tab_15_a_sort_puts_accents_with_their_letters() {
        let words = [
            "Zebra", "b1", "água", "2a", "Azul", "agua", "1b", "a1", "1a",
        ];
        let cells = words.map(|word| [word]);
        let mut t = table(&cells.each_ref().map(|row| &row[..]));
        let values = t.values(0.0, &Locale::en_us());
        t.sort(0, true, None, &values);
        let sorted = [
            "1a", "1b", "2a", "a1", "agua", "água", "Azul", "b1", "Zebra",
        ];
        assert_eq!(texts(&t, 0), sorted);
    }

    /// T095 AC-4: cells merged in a row go with it, and none sorts where
    /// they cross rows.
    #[test]
    fn t095_a_sort_keeps_merged_cells_whole() {
        let mut t = table(&[&["c", "", "1"], &["b", "x", "2"], &["a", "y", "3"]]);
        t.merge(Area::between((0, 0), (0, 1)), &Locale::en_us())
            .unwrap();
        let values = t.values(0.0, &Locale::en_us());
        t.sort(0, true, None, &values);
        assert_eq!(texts(&t, 2), ["3", "2", "1"]);
        assert_eq!(t.merges(), [Area::between((2, 0), (2, 1))]);
        t.merge(Area::between((0, 2), (1, 2)), &Locale::en_us())
            .unwrap();
        assert_eq!(t.sorted_rows(None), None);
        assert_eq!(t.sorted_rows(Some((1, 3))), None);
        let was = t.clone();
        t.sort(0, false, None, &values);
        assert!(t == was);
        t.set_header_rows(1).unwrap();
        assert_eq!(t.sorted_rows(None), None);
    }

    #[test]
    fn sort_takes_today_as_the_day_it_is() {
        let mut t = table(&[&["Dia"], &["=TODAY()"], &["1000"]]);
        t.set_header_rows(1).unwrap();
        // On day 45,000 TODAY is larger than 1,000, not 0.
        let values = t.values(45_000.0, &Locale::en_us());
        t.sort(0, true, None, &values);
        assert_eq!(texts(&t, 0), ["Dia", "1000", "=TODAY()"]);
    }

    #[test]
    fn tab_19_fill_continues_sequences() {
        let mut t = table(&[
            &["1", "jan", "=A1*2", "x", "Segunda-feira"],
            &["3", "", "", "", ""],
            &["", "", "", "", ""],
            &["", "", "", "", ""],
        ]);
        t.fill(Area::between((0, 0), (1, 0)), FillDirection::Down, 2);
        assert_eq!(texts(&t, 0), ["1", "3", "5", "7"]);
        t.fill(Area::cell(0, 1), FillDirection::Down, 3);
        assert_eq!(texts(&t, 1), ["jan", "fev", "mar", "abr"]);
        t.fill(Area::cell(0, 2), FillDirection::Down, 2);
        assert_eq!(texts(&t, 2), ["=A1*2", "=A2*2", "=A3*2", ""]);
        t.fill(Area::cell(0, 3), FillDirection::Down, 1);
        assert_eq!(texts(&t, 3), ["x", "x", "", ""]);
        t.fill(Area::cell(0, 4), FillDirection::Down, 1);
        assert_eq!(texts(&t, 4)[1], "Terça-feira");
        // English short months go on in English: "jan" is Portuguese too,
        // and the first series holding it has no "feb" (review RV,
        // batch 2).
        let mut t = table(&[&["Jan"], &["Feb"], &[""], &[""]]);
        t.fill(Area::between((0, 0), (1, 0)), FillDirection::Down, 2);
        assert_eq!(texts(&t, 0), ["Jan", "Feb", "Mar", "Apr"]);
        // A short word of one language alone is copied, not taken for a
        // day of another; a full name of another language goes on.
        let mut t = table(&[&["do", "Montag"], &["", ""], &["", ""]]);
        t.fill(Area::between((0, 0), (0, 1)), FillDirection::Down, 2);
        assert_eq!(texts(&t, 0), ["do", "do", "do"]);
        assert_eq!(texts(&t, 1), ["Montag", "Dienstag", "Mittwoch"]);
    }

    #[test]
    fn t093_a_link_goes_with_the_text_of_its_cell() {
        let en = Locale::en_us();
        let mut t = table(&[&["a", "b"], &["", ""], &["", ""]]);
        t.cell_mut(0, 1).link = Some("https://b.org".into());
        assert_eq!(t.linked_cells(), [(0, 1)]);
        // A copy links too, and a cell cleared or typed over does not.
        t.fill(Area::between((0, 1), (0, 1)), FillDirection::Down, 1);
        assert_eq!(t.linked_cells(), [(0, 1), (1, 1)]);
        t.clear(Area::between((0, 1), (0, 1)), false);
        t.type_text(1, 1, "c", &en);
        assert_eq!(t.linked_cells(), []);
        t.type_text(0, 1, "b", &en);
        assert_eq!(t.linked_cells(), []);
        // Only text links, and an empty row like this one does not.
        t.type_text(1, 0, "12", &en);
        for (row, col) in [(0, 1), (1, 0)] {
            t.cell_mut(row, col).link = Some("https://b.org".into());
        }
        assert_eq!(t.linked_cells(), [(0, 1)]);
        assert_eq!(t.cell(0, 1).cleared().link, None);
        // The joined text goes where the first link did.
        t.merge(Area::between((0, 0), (0, 1)), &en).unwrap();
        assert_eq!(t.source_text(0, 0, &en), "a\tb");
        assert_eq!(t.linked_cells(), [(0, 0)]);
    }

    #[test]
    fn tab_23_merge_joins_text_of_one_region() {
        let mut t = table(&[&["a", "b"], &["c", ""], &["", ""]]);
        t.set_header_rows(1).unwrap();
        assert_eq!(
            t.merge(Area::between((0, 0), (1, 1)), &Locale::en_us()),
            Err(TableError::MixedRegions)
        );
        t.merge(Area::between((1, 0), (2, 1)), &Locale::en_us())
            .unwrap();
        assert_eq!(t.span(2, 1), Area::between((1, 0), (2, 1)));
        assert!(t.is_covered(2, 1));
        assert_eq!(t.source_text(1, 0, &Locale::en_us()), "c");
        let mut u = table(&[&["a", "b"], &["c", "d"]]);
        u.merge(Area::between((0, 0), (1, 1)), &Locale::en_us())
            .unwrap();
        assert_eq!(u.source_text(0, 0, &Locale::en_us()), "a\tb\u{2028}c\td");
    }

    #[test]
    fn merge_writes_numbers_as_they_are_typed_in_the_locale() {
        let pt = Locale::pt_br();
        let mut t: Table<String> = Table::new(2, 2);
        t.set_header_rows(0).unwrap();
        t.set_header_cols(0).unwrap();
        t.type_text(0, 0, "Preço", &pt);
        t.type_text(0, 1, "2,5", &pt);
        t.merge(Area::between((0, 0), (0, 1)), &pt).unwrap();
        assert_eq!(t.source_text(0, 0, &pt), "Preço\t2,5");
    }

    #[test]
    fn tab_24_split_cells() {
        let mut t = table(&[&["a", "b"], &["c", "d"]]);
        t.split(0, 0, Split::Columns).unwrap();
        assert_eq!(t.cols(), 3);
        assert_eq!(t.source_text(0, 0, &Locale::en_us()), "a");
        assert_eq!(t.span(1, 0), Area::between((1, 0), (1, 1)));
        assert_eq!(t.width(0), 36_000);
        t.split(1, 0, Split::Columns).unwrap();
        assert_eq!(t.span(1, 0), Area::cell(1, 0));
        t.split(0, 2, Split::Rows).unwrap();
        assert_eq!(t.rows(), 3);
        assert_eq!(t.span(0, 0), Area::between((0, 0), (1, 0)));
    }

    #[test]
    fn t063_a_split_keeps_the_headers_the_merges_and_the_sums() {
        let en = Locale::en_us();
        let rows: Vec<Vec<&str>> = vec![vec!["", "", ""]; 5];
        let rows: Vec<&[&str]> = rows.iter().map(Vec::as_slice).collect();
        // The last header row, halved, is two header rows, and the first
        // footer row two of the footer.
        let mut t = table(&rows);
        t.set_header_rows(1).unwrap();
        t.set_header_cols(1).unwrap();
        t.set_footer_rows(1).unwrap();
        t.split(0, 1, Split::Rows).unwrap();
        assert_eq!((t.header_rows(), t.footer_rows(), t.rows()), (2, 1, 6));
        assert_eq!(t.span(0, 0), Area::between((0, 0), (1, 0)));
        t.split(5, 2, Split::Rows).unwrap();
        assert_eq!((t.header_rows(), t.footer_rows(), t.rows()), (2, 2, 7));
        t.split(4, 1, Split::Rows).unwrap();
        assert_eq!((t.header_rows(), t.footer_rows(), t.rows()), (2, 2, 8));
        t.split(3, 0, Split::Columns).unwrap();
        assert_eq!((t.header_cols(), t.cols()), (2, 4));
        // No more than five.
        t.set_header_rows(5).unwrap();
        assert_eq!(t.split(2, 0, Split::Rows), Err(TableError::BadSize));
        assert_eq!(t.rows(), 8);
        // A cell merged across is halved into two merged across.
        let mut t = table(&rows);
        let across = Area::between((2, 0), (2, 1));
        t.merge(across, &en).unwrap();
        t.split(2, 0, Split::Rows).unwrap();
        assert_eq!(t.span(2, 0), across);
        assert_eq!(t.span(3, 0), Area::between((3, 0), (3, 1)));
        assert_eq!(t.span(2, 2), Area::between((2, 2), (3, 2)));
        // The formula that the rows of a column repeat does not enter the
        // cells under the others, which no one would see.
        let mut t = table(&[&["1", "=A1"], &["2", "=A2"], &["3", "=A3"]]);
        t.set_header_rows(0).unwrap();
        t.split(2, 0, Split::Rows).unwrap();
        assert!(t.cell(3, 1).content.is_empty());
        assert_eq!(t.source_text(2, 1, &en), "=A3");
        // A long table is split at once.
        let mut t: Table<String> = Table::new(crate::MAX_CELLS, 2);
        let last = t.rows() - 1;
        t.split(3, 1, Split::Columns).unwrap();
        assert_eq!(t.span(last, 1), Area::between((last, 1), (last, 2)));
    }

    #[test]
    fn splitting_a_cell_keeps_the_merged_cells_beside_it() {
        // Splitting one cell broke the merges beside it: one that crossed
        // the split row shrank, one that ended on it did not grow
        // (review RV, batch 2).
        let rows: Vec<Vec<&str>> = vec![vec!["", "", ""]; 5];
        let rows: Vec<&[&str]> = rows.iter().map(Vec::as_slice).collect();
        let mut t = table(&rows);
        t.merge(Area::between((1, 2), (3, 2)), &Locale::en_us())
            .unwrap();
        t.split(1, 1, Split::Rows).unwrap();
        assert_eq!(t.span(1, 2), Area::between((1, 2), (4, 2)));
        assert_eq!(t.span(1, 0), Area::between((1, 0), (2, 0)));
        let mut t = table(&rows);
        t.merge(Area::between((1, 2), (2, 2)), &Locale::en_us())
            .unwrap();
        t.split(2, 1, Split::Rows).unwrap();
        assert_eq!(t.span(1, 2), Area::between((1, 2), (3, 2)));
        let mut t = table(&rows);
        t.merge(Area::between((0, 0), (0, 1)), &Locale::en_us())
            .unwrap();
        t.split(0, 2, Split::Columns).unwrap();
        assert_eq!(t.span(0, 0), Area::between((0, 0), (0, 1)));
        assert_eq!(t.span(1, 2), Area::between((1, 2), (1, 3)));
    }

    #[test]
    fn w106_merged_cells_keep_the_objects_of_all_of_them() {
        let mut t = table(&[&["a", "b"], &["c", "d"]]);
        let id = |n| std::num::NonZeroU64::new(n).unwrap();
        t.cell_mut(0, 0).objects = [id(1)].into();
        t.cell_mut(0, 1).objects = [id(2), id(3)].into();
        t.merge(Area::between((0, 0), (0, 1)), &Locale::en_us())
            .unwrap();
        assert_eq!(&*t.cell(0, 0).objects, [id(1), id(2), id(3)]);
        assert!(t.cell(0, 1).objects.is_empty());
    }

    #[test]
    fn tab_05_text_and_table() {
        let en = Locale::en_us();
        let t: Table<String> = Table::from_text("a\tb\n1\t2", &en);
        assert_eq!((t.rows(), t.cols()), (2, 2));
        assert_eq!(t.to_text(&t.values(0.0, &en), &en), "a\tb\n1\t2");
    }

    #[test]
    fn tab_13_tab_16_sizes_and_clearing() {
        let mut t = table(&[&["1", "2"], &["3", "4"]]);
        t.set_height(0, 10_000);
        t.set_height(1, 30_000);
        t.distribute_rows(&[0, 1]);
        assert_eq!((t.height(0), t.height(1)), (20_000, 20_000));
        t.cell_mut(0, 0).comment = std::num::NonZeroU64::new(7);
        t.clear(Area::cell(0, 0), false);
        assert!(t.cell(0, 0).comment.is_some());
        t.clear(Area::cell(0, 0), true);
        assert!(t.cell(0, 0).comment.is_none());
        t.scale_width(288_000);
        assert_eq!(t.total_width(), 288_000);
        // Widths from a file past the largest sum stop at it.
        t.set_width(0, u32::MAX);
        t.set_width(1, u32::MAX);
        assert_eq!(t.total_width(), u32::MAX);
    }
}

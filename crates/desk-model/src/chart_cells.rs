// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The charts of a spreadsheet that show the cells of its tables: which cells
//! those are, what they show, and how a chart follows them (T117).

use std::borrow::Cow;
use std::collections::HashMap;
use std::sync::Arc;

use desk_chart::{Chart, ChartCells, ChartData, SeriesCells};
use desk_table::{
    Area, Axis, CellRef, Expr, Format, Formula, Locale, Num, TableName, Value, Values, share_work,
    spend_on_charts,
};

use crate::references::FormulaNames;
use crate::{Anchor, Document, NodeId, Object, ObjectKind, Table};

/// How many cells a chart reads at most, so that the references of a file
/// cannot hold the app.
const MAX_READ: u64 = 1 << 20;

/// How many series the cells chosen for a chart make at most.
const MOST_SERIES: usize = 1000;

/// What finding the cells of a reference counts as, in cells read.
const REFERENCE: u64 = 32;

/// A chart that shows cells, with the object that is it and its sheet, by its
/// place.
pub(crate) struct ChartAt<'a> {
    pub(crate) id: NodeId,
    pub(crate) on: u32,
    pub(crate) chart: &'a Arc<Chart>,
}

impl ChartAt<'_> {
    /// Whether one of the tables of its values is there.
    pub(crate) fn reads(&self, is_there: impl Fn(&TableName) -> bool) -> bool {
        let series = self.chart.cells.iter().flat_map(|cells| &cells.series);
        series.flat_map(|series| &series.values).any(|reference| {
            Formula::parse(&format!("={reference}"))
                .is_ok_and(|formula| matches!(&formula.expr, Expr::Of(name, _) if is_there(name)))
        })
    }
}

/// The charts of a document that show cells.
pub(crate) fn charts_of(document: &Document) -> Vec<ChartAt<'_>> {
    fn add<'a>(object: &'a Object, on: u32, out: &mut Vec<ChartAt<'a>>) {
        match &object.kind {
            ObjectKind::Chart(chart) if chart.cells.is_some() => out.push(ChartAt {
                id: object.id,
                on,
                chart,
            }),
            ObjectKind::Group(members) => members.iter().for_each(|member| add(member, on, out)),
            _ => {}
        }
    }
    let mut out = Vec::new();
    if document.sheets().is_some() {
        for object in document.objects().iter() {
            if let Some(on) = sheet_of(document, object) {
                add(object, on, &mut out);
            }
        }
    }
    out
}

/// The place of the sheet that an object is on.
fn sheet_of(document: &Document, object: &Object) -> Option<u32> {
    let Anchor::Sheet(id) = object.anchor else {
        return None;
    };
    let at = document.sheets()?.iter().position(|sheet| sheet.id == id)?;
    u32::try_from(at).ok()
}

/// A reference of a chart with what names its cells changed; none when they
/// are gone.
fn changed(
    reference: &str,
    change: &mut dyn FnMut(Option<&TableName>, &Expr) -> Option<Expr>,
) -> Option<String> {
    let Ok(formula) = Formula::parse(&format!("={reference}")) else {
        return Some(reference.to_owned());
    };
    let new = formula.map_references(change);
    match &new.expr {
        Expr::Error(_) => None,
        _ => Some(new.to_string().split_off(1)),
    }
}

/// Takes the references of a chart along: `change` gives what names some
/// cells now, an error for cells that are gone, and none for a reference that
/// stays. A series whose cells are all gone goes away with its look.
pub(crate) fn follow(
    chart: &mut Chart,
    change: &mut dyn FnMut(Option<&TableName>, &Expr) -> Option<Expr>,
) {
    let Some(cells) = &mut chart.cells else {
        return;
    };
    let mut all = |references: &mut Vec<String>| {
        let new = references.iter().filter_map(|one| changed(one, change));
        *references = new.collect();
    };
    all(&mut cells.categories);
    let mut gone = Vec::new();
    for (at, series) in cells.series.iter_mut().enumerate() {
        let had = !series.values.is_empty();
        all(&mut series.values);
        if had && series.values.is_empty() {
            gone.push(at);
        }
        let mut name: Vec<String> = series.name.take().into_iter().collect();
        all(&mut name);
        series.name = name.pop();
    }
    for at in gone.into_iter().rev() {
        remove_series(chart, at);
    }
}

/// Takes a series away from a chart of cells, with its look and what it showed.
pub(crate) fn remove_series(chart: &mut Chart, at: usize) {
    if let Some(cells) = &mut chart.cells
        && at < cells.series.len()
    {
        cells.series.remove(at);
    }
    if at < chart.series.len() {
        chart.series.remove(at);
    }
    if !chart.series_in_rows {
        chart.data.delete_col(at);
        if at < chart.data.formats.len() {
            chart.data.formats.remove(at);
        }
    }
}

/// What the references of a chart show.
struct Reader<'a> {
    document: &'a Document,
    names: FormulaNames<'a>,
    values: HashMap<NodeId, Arc<Values>>,
    /// How many cells it may still read.
    left: u64,
    now: f64,
    locale: &'a Locale,
}

impl Reader<'_> {
    fn area(&mut self, reference: &str) -> Option<(NodeId, Area)> {
        let formula = Formula::parse(&format!("={reference}")).ok()?;
        self.names.cells(&formula.expr)
    }

    /// The table of an area, with its values.
    fn table(&mut self, id: NodeId) -> Option<(&Table, &Arc<Values>)> {
        let held = self.names.tables.held.iter().find(|held| held.id == id)?;
        let (document, now, locale) = (self.document, self.now, self.locale);
        let values = (self.values.entry(id))
            .or_insert_with(|| document.table_values(held.table, now, locale));
        Some((held.table, values))
    }

    /// Reads the cells of some references, one after another; none when one
    /// names nothing.
    fn read<T>(
        &mut self,
        references: &[String],
        mut read: impl FnMut(&Table, &Values, (u32, u32)) -> T,
    ) -> Option<Vec<T>> {
        let mut out = Vec::new();
        for reference in references {
            let (id, area) = self.area(reference)?;
            let cells = REFERENCE + u64::from(area.rows) * u64::from(area.cols);
            self.left = self.left.checked_sub(cells)?;
            if !spend_on_charts(cells) {
                return None;
            }
            let (table, values) = self.table(id)?;
            out.extend(area.cells().map(|cell| read(table, values, cell)));
        }
        Some(out)
    }

    /// What some cells show.
    fn texts(&mut self, references: &[String]) -> Option<Vec<String>> {
        let locale = self.locale;
        self.read(references, |table, values, (row, col)| {
            table.shown(values, row, col, locale).text
        })
    }

    /// The numbers of some cells, and the format of the first.
    fn numbers(&mut self, references: &[String]) -> Option<(Vec<Option<f64>>, Option<Format>)> {
        let mut format = None;
        let mut any = false;
        let numbers = self.read(references, |table, values, (row, col)| {
            let value = values.get(row, col);
            let (Value::Number(n) | Value::Date(n) | Value::Duration(n)) = value else {
                return None;
            };
            if !any {
                format = table.cell(row, col).format.of_number_of(value);
                any = true;
            }
            Some(*n)
        })?;
        Some((numbers, format))
    }

    /// The name of a series: the text of its cell, or the letters of its column
    /// or the number of its row when it has none.
    fn name(&mut self, series: &SeriesCells) -> Option<String> {
        if let Some(name) = &series.name {
            return Some(self.texts(std::slice::from_ref(name))?.concat());
        }
        let (_, area) = self.area(series.values.first()?)?;
        Some(if area.cols == 1 && area.rows > 1 {
            CellRef::column_name(area.col)
        } else {
            (area.row + 1).to_string()
        })
    }
}

impl Document {
    /// A chart of an object with what its cells show now. A series whose cells
    /// are not there keeps what it showed, and so does a chart in a document
    /// that is no spreadsheet.
    pub fn chart_shown<'a>(
        &self,
        id: NodeId,
        chart: &'a Chart,
        now: f64,
        locale: &Locale,
    ) -> Cow<'a, Chart> {
        if chart.cells.is_none() {
            return Cow::Borrowed(chart);
        }
        let objects = self.objects();
        let top = objects.group_of(id).or_else(|| objects.get(id));
        match top.and_then(|object| sheet_of(self, object)) {
            Some(on) => self.chart_shown_on(on, chart, now, locale),
            None => Cow::Borrowed(chart),
        }
    }

    fn chart_shown_on<'a>(
        &self,
        on: u32,
        chart: &'a Chart,
        now: f64,
        locale: &Locale,
    ) -> Cow<'a, Chart> {
        let Some(cells) = &chart.cells else {
            return Cow::Borrowed(chart);
        };
        let _work = share_work();
        let mut reader = Reader {
            document: self,
            names: self.chart_names(Some(on)),
            values: HashMap::new(),
            left: MAX_READ,
            now,
            locale,
        };
        let categories = reader.texts(&cells.categories);
        let kept = |s: usize| -> (String, Vec<Option<f64>>, Option<Format>) {
            let values = (0..chart.category_count()).map(|c| chart.value(s, c));
            let format = chart.data.formats.get(s).cloned().flatten();
            (chart.series_name(s).to_owned(), values.collect(), format)
        };
        let series: Vec<_> = (cells.series.iter().enumerate())
            .map(|(s, own)| {
                let read = reader.numbers(&own.values);
                let Some((read, format)) = read.filter(|_| !own.values.is_empty()) else {
                    return kept(s);
                };
                let name = reader.name(own);
                let name = name.unwrap_or_else(|| chart.series_name(s).to_owned());
                (name, read, format)
            })
            .collect();
        let count = series.iter().map(|(_, values, _)| values.len()).max();
        let mut rows: Vec<String> = match categories {
            Some(categories) => categories,
            None => (0..chart.category_count())
                .map(|c| chart.category_name(c).to_owned())
                .collect(),
        };
        // Categories with no name go by their number.
        let count = count.unwrap_or(0);
        rows.truncate(count);
        rows.extend((rows.len()..count).map(|c| (c + 1).to_string()));
        let values = (0..count).map(|c| {
            let value = |(_, values, _): &(_, Vec<Option<f64>>, _)| {
                values.get(c).copied().flatten().map(Num)
            };
            series.iter().map(value).collect()
        });
        let mut shown = chart.clone();
        shown.data = ChartData {
            rows,
            values: values.collect(),
            formats: series.iter().map(|(_, _, format)| format.clone()).collect(),
            cols: series.into_iter().map(|(name, ..)| name).collect(),
        };
        shown.series_in_rows = false;
        Cow::Owned(shown)
    }

    /// The object with its charts apart from this document: they have what
    /// they show, and the whole names of their tables, so that a copy reads the
    /// same cells from any sheet.
    pub fn charts_apart(&self, object: &Object) -> Object {
        let mut object = object.clone();
        self.set_charts_apart(&mut object);
        object
    }

    fn set_charts_apart(&self, object: &mut Object) {
        match &mut object.kind {
            ObjectKind::Group(members) => {
                let mut own = members.to_vec();
                own.iter_mut().for_each(|one| self.set_charts_apart(one));
                *members = own.into();
            }
            ObjectKind::Chart(chart) if chart.cells.is_some() => {
                let locale = self.locale();
                let now = desk_table::now();
                let mut new = self
                    .chart_shown(object.id, chart, now, &locale)
                    .into_owned();
                let objects = self.objects();
                let top = (objects.group_of(object.id)).or_else(|| objects.get(object.id));
                let on = top.and_then(|object| sheet_of(self, object));
                let names = self.chart_names(None);
                follow(&mut new, &mut |name, part| {
                    let of = names.tables.book.find_on(on, name?)?;
                    let name = names.tables.name_on(None, of)?;
                    Some(Expr::Of(Box::new(name), Box::new(part.clone())))
                });
                *chart = Arc::new(new);
            }
            _ => {}
        }
    }

    /// A chart of the cells of some areas of the tables of a spreadsheet, for
    /// one of its sheets (T117). The rows of the areas are its series, or the
    /// columns when the first area has more rows than columns; `rows` says it
    /// instead. The headers name the series and the categories. An area that
    /// takes a whole column or row of the body goes on taking all of it. None
    /// when the areas have no cells.
    pub fn chart_cells(
        &self,
        sheet: NodeId,
        areas: &[(NodeId, Area)],
        rows: Option<bool>,
    ) -> Option<ChartCells> {
        let on = self.sheets()?.iter().position(|own| own.id == sheet)?;
        let mut names = self.chart_names(u32::try_from(on).ok());
        let mut out = ChartCells::default();
        let areas: Vec<(NodeId, Area)> = areas
            .iter()
            .filter_map(|(id, area)| {
                let held = names.tables.held.iter().find(|held| held.id == *id)?;
                Some((*id, body_of(held.table, *area)?))
            })
            .collect();
        let first = areas.first()?.1;
        let axis = if rows.unwrap_or(first.rows <= first.cols) {
            Axis::Rows
        } else {
            Axis::Columns
        };
        // The series of each table, by their lines, with the areas across.
        let mut lines: Vec<(NodeId, u32, Vec<Area>)> = Vec::new();
        let mut places: HashMap<(NodeId, u32), usize> = HashMap::new();
        for (id, area) in areas {
            let (from, to) = match axis {
                Axis::Rows => (area.row, area.row_end()),
                Axis::Columns => (area.col, area.col_end()),
            };
            for line in from..to {
                let part = match axis {
                    Axis::Rows => Area {
                        row: line,
                        rows: 1,
                        ..area
                    },
                    Axis::Columns => Area {
                        col: line,
                        cols: 1,
                        ..area
                    },
                };
                if lines.len() == MOST_SERIES && !places.contains_key(&(id, line)) {
                    continue;
                }
                let at = *places.entry((id, line)).or_insert_with(|| {
                    lines.push((id, line, Vec::new()));
                    lines.len() - 1
                });
                if let Some((_, _, parts)) = lines.get_mut(at).filter(|own| !own.2.contains(&part))
                {
                    parts.push(part);
                }
            }
        }
        for (at, (id, line, parts)) in lines.iter().enumerate() {
            let held = names.tables.held.iter().find(|held| held.id == *id)?;
            let table = held.table.clone();
            let (header_rows, header_cols) = (table.header_rows(), table.header_cols());
            let (start, end) = (table.body_start(), table.body_end());
            let whole = |area: Area| match axis {
                Axis::Rows => (area.col, area.col_end()) == (header_cols, table.cols()),
                Axis::Columns => (area.row, area.row_end()) == (start, end),
            };
            let mut named = |area: Area, whole: bool| {
                let name = names.naming(*id, area, whole.then_some(axis))?;
                Some(Formula { expr: name }.to_string().split_off(1))
            };
            if at == 0 {
                let across = |part: &Area| match axis {
                    Axis::Rows => Some(Area {
                        row: header_rows.checked_sub(1)?,
                        ..*part
                    }),
                    Axis::Columns => Some(Area {
                        col: header_cols.checked_sub(1)?,
                        ..*part
                    }),
                };
                let across = parts.iter().filter_map(across);
                out.categories = across.filter_map(|part| named(part, whole(part))).collect();
            }
            let name = match axis {
                Axis::Rows => header_cols.checked_sub(1).map(|col| (*line, col)),
                Axis::Columns => header_rows.checked_sub(1).map(|row| (row, *line)),
            };
            out.series.push(SeriesCells {
                name: name.and_then(|(row, col)| named(Area::cell(row, col), false)),
                values: parts
                    .iter()
                    .filter_map(|part| named(*part, whole(*part)))
                    .collect(),
            });
        }
        (!out.series.is_empty()).then_some(out)
    }

    /// A chart that shows some cells on a sheet, with what they show now.
    pub fn chart_with_cells(&self, sheet: NodeId, mut chart: Chart, cells: ChartCells) -> Chart {
        let at = self
            .sheets()
            .and_then(|all| all.iter().position(|own| own.id == sheet));
        chart.cells = Some(cells);
        match at.and_then(|at| u32::try_from(at).ok()) {
            Some(on) => {
                let (now, locale) = (desk_table::now(), self.locale());
                let shown = self.chart_shown_on(on, &chart, now, &locale);
                let mut shown = shown.into_owned();
                shown.give_sizes("");
                shown
            }
            None => chart,
        }
    }
}

/// The cells of the body of a table that an area has, or its own cells when it
/// has headers alone; none for an area past the table.
fn body_of(table: &Table, area: Area) -> Option<Area> {
    let clip = |(first, last): (u32, u32), (from, to): (u32, u32)| (first.max(from), last.min(to));
    let within = |rows, cols| {
        let (row, row_end) = clip((area.row, area.row_end()), rows);
        let (col, col_end) = clip((area.col, area.col_end()), cols);
        (row < row_end && col < col_end)
            .then(|| Area::between((row, col), (row_end - 1, col_end - 1)))
    };
    let body = (table.body_start(), table.body_end());
    within(body, (table.header_cols(), table.cols()))
        .or_else(|| within((0, table.rows()), (0, table.cols())))
}

/// Takes the cells out of the charts of an object that goes to another
/// document, which has other tables: they keep what they show.
pub fn without_cells(object: &mut Object) {
    match &mut object.kind {
        ObjectKind::Group(members) => {
            let mut own = members.to_vec();
            own.iter_mut().for_each(without_cells);
            *members = own.into();
        }
        ObjectKind::Chart(chart) if chart.cells.is_some() => {
            Arc::make_mut(chart).leave_cells();
        }
        _ => {}
    }
}

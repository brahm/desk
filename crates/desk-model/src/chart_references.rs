// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Where the cells of a chart are, and the chart with other cells
//! (C5-chart-references).

use desk_chart::{Chart, ChartCells, ChartKind, SeriesCells};
use desk_table::{Area, Axis, Expr, Formula};

use crate::chart_cells::remove_series;
use crate::references::FormulaNames;
use crate::{Anchor, Document, NodeId, ObjectKind};

/// Some cells: their table and their place in it.
pub type CellsAt = (NodeId, Area);

/// Where the cells of a series of a chart are.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SeriesAt {
    /// The cell with its name.
    pub name: Option<CellsAt>,
    /// The cells with its values, by the parts of its reference; none for a part
    /// that names nothing.
    pub values: Vec<Option<CellsAt>>,
}

/// What a field of the panes has the cells of (NGRF-07, C5-chart-references).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChartField {
    /// The values of a series.
    Values(usize),
    /// The name of a series.
    Name(usize),
    /// The names of the categories.
    Categories,
}

impl ChartField {
    /// The references of the field, as it shows them; none for a chart that has
    /// no such cells.
    pub fn text(self, chart: &Chart) -> Option<String> {
        let cells = chart.cells.as_ref()?;
        let series = |at: usize| cells.series.get(at);
        Some(match self {
            Self::Values(at) => series(at)?.values.join(", "),
            Self::Name(at) => series(at)?.name.clone().unwrap_or_default(),
            Self::Categories => cells.categories.join(", "),
        })
    }

    /// The references of the field in the cells of a chart.
    fn put(self, cells: &mut ChartCells, references: Vec<String>) -> Option<()> {
        match self {
            Self::Values(at) => cells.series.get_mut(at)?.values = references,
            Self::Name(at) => cells.series.get_mut(at)?.name = references.into_iter().next(),
            Self::Categories => cells.categories = references,
        }
        Some(())
    }
}

/// Takes `size` things of a list to another place, counted by as many after
/// the `first`.
fn take_to<T>(all: &mut Vec<T>, (first, size): (usize, usize), from: usize, to: usize) {
    let start = first + from * size;
    let taken: Vec<T> = all.drain(start..start + size).collect();
    let at = first + to * size;
    all.splice(at..at, taken);
}

impl Document {
    /// A chart of a sheet, with the sheet.
    fn chart_on(&self, id: NodeId) -> Option<(NodeId, &Chart)> {
        let objects = self.objects();
        let ObjectKind::Chart(chart) = &objects.get(id)?.kind else {
            return None;
        };
        let top = objects.group_of(id).or_else(|| objects.get(id))?;
        let Anchor::Sheet(sheet) = top.anchor else {
            return None;
        };
        Some((sheet, chart))
    }

    /// The references of a chart of cells, and what they name on its sheet.
    fn cells_of_chart(&self, id: NodeId) -> Option<(&ChartCells, FormulaNames<'_>)> {
        let (sheet, chart) = self.chart_on(id)?;
        let on = self.sheets()?.iter().position(|own| own.id == sheet)?;
        Some((
            chart.cells.as_ref()?,
            self.chart_names(u32::try_from(on).ok()),
        ))
    }

    /// Where the cells with the names of the categories of a chart are, by the
    /// parts of their reference; none for a part that names nothing.
    pub fn chart_categories_at(&self, id: NodeId) -> Vec<Option<CellsAt>> {
        let Some((cells, mut names)) = self.cells_of_chart(id) else {
            return Vec::new();
        };
        let categories = cells.categories.iter();
        categories.map(|one| cells_at(&mut names, one)).collect()
    }

    /// Where the cells of each series of a chart are: empty for a chart with data
    /// of its own.
    pub fn chart_references(&self, id: NodeId) -> Vec<SeriesAt> {
        let Some((cells, mut names)) = self.cells_of_chart(id) else {
            return Vec::new();
        };
        let series = cells.series.iter().map(|series| SeriesAt {
            name: (series.name.as_deref()).and_then(|name| cells_at(&mut names, name)),
            values: (series.values.iter())
                .map(|one| cells_at(&mut names, one))
                .collect(),
        });
        series.collect()
    }

    /// Whether the rows of the tables are the series of a chart of cells, and not
    /// their columns.
    pub fn chart_plots_rows(&self, id: NodeId) -> bool {
        let series = self.chart_references(id);
        let long = |area: &Area| (area.rows == 1) != (area.cols == 1);
        let mut areas = series.iter().flat_map(|own| own.values.iter().flatten());
        if let Some((_, area)) = areas.find(|(_, area)| long(area)) {
            return area.rows == 1;
        }
        // Series of one cell have their name beside it.
        series.iter().any(|own| {
            let first = own.values.iter().flatten().next();
            first
                .zip(own.name)
                .is_some_and(|((_, a), (_, b))| a.row == b.row)
        })
    }

    /// A chart of a sheet with some cells more, as new series. A chart with data
    /// of its own takes the cells in their place. None when the areas have no
    /// cells that it does not show.
    pub fn chart_with_more(&self, id: NodeId, areas: &[CellsAt]) -> Option<Chart> {
        let (sheet, chart) = self.chart_on(id)?;
        let mut cells = chart.cells.clone().unwrap_or_default();
        let rows = (!cells.series.is_empty()).then(|| self.chart_plots_rows(id));
        let more = self.chart_cells(sheet, areas, rows)?;
        let new = |series: &SeriesCells| !cells.series.contains(series);
        let new: Vec<_> = more.series.into_iter().filter(new).collect();
        if new.is_empty() {
            return None;
        }
        if cells.series.is_empty() {
            cells.categories = more.categories;
        }
        cells.series.extend(new);
        Some(self.chart_with_cells(sheet, chart.clone(), cells))
    }

    /// A chart whose series `at` has other cells in the part `part` of its
    /// values. The categories go along when they were those of the cells.
    pub fn chart_with_values(
        &self,
        id: NodeId,
        (at, part): (usize, usize),
        to: CellsAt,
    ) -> Option<Chart> {
        let (sheet, chart) = self.chart_on(id)?;
        let mut cells = chart.cells.clone()?;
        let rows = Some(self.chart_plots_rows(id));
        let was = *self.chart_references(id).get(at)?.values.get(part)?;
        let made = self.chart_cells(sheet, &[to], rows)?;
        let [made_series] = &made.series[..] else {
            return None;
        };
        let values = cells.series.get_mut(at)?.values.get_mut(part)?;
        values.clone_from(made_series.values.first()?);
        let old = was.and_then(|was| self.chart_cells(sheet, &[was], rows));
        if let Some((old, name)) = old.zip(cells.categories.get_mut(part))
            && old.categories.first() == Some(name)
            && let Some(new) = made.categories.first()
            && at == 0
        {
            name.clone_from(new);
        }
        Some(self.chart_with_cells(sheet, chart.clone(), cells))
    }

    /// A chart of cells with those of a field typed in, several of them between
    /// commas. A reference without the name of a table is of the one that the
    /// field had. No text takes the name away, or the names of the categories.
    /// None for a text that names no cells for that field.
    pub fn chart_with_field(&self, id: NodeId, field: ChartField, text: &str) -> Option<Chart> {
        let (sheet, chart) = self.chart_on(id)?;
        let mut cells = chart.cells.clone()?;
        let all = Formula::parse(&format!("=SUM({text})")).ok()?;
        let Expr::Call(_, parts) = all.expr else {
            return None;
        };
        let parts = if text.trim().is_empty() {
            Vec::new()
        } else {
            parts
        };
        let fits = match field {
            ChartField::Values(_) => !parts.is_empty(),
            ChartField::Name(_) => parts.len() < 2,
            ChartField::Categories => true,
        };
        if !fits {
            return None;
        }
        let on = self.sheets()?.iter().position(|own| own.id == sheet)?;
        let mut names = self.chart_names(u32::try_from(on).ok());
        let was = field.text(chart)?;
        let was = was
            .split(", ")
            .next()
            .and_then(|one| cells_at(&mut names, one));
        let mut near = was.and_then(|(table, _)| self.formula_names(table));
        let references = parts.iter().map(|part| {
            let found = names.cells(part);
            let (table, area) = found.or_else(|| near.as_mut()?.cells(part))?;
            let one = (area.rows, area.cols) == (1, 1);
            if !one && (matches!(field, ChartField::Name(_)) || area.rows > 1 && area.cols > 1) {
                return None;
            }
            let of = self.objects().get(table)?;
            let ObjectKind::Table(of) = &of.kind else {
                return None;
            };
            let long = (of.body_start(), of.body_end()) == (area.row, area.row_end());
            let wide = (of.header_cols(), of.cols()) == (area.col, area.col_end());
            // Lines written whole go on taking the cells that they gain.
            let own = match part {
                Expr::Of(_, own) => own,
                own => own,
            };
            let whole = match own {
                Expr::Lines(..) | Expr::Header(_) if long && area.cols == 1 => Some(Axis::Columns),
                Expr::Lines(..) | Expr::Header(_) if wide && area.rows == 1 => Some(Axis::Rows),
                _ => None,
            };
            let expr = names.naming(table, area, whole)?;
            Some(Formula { expr }.to_string().split_off(1))
        });
        let references: Option<Vec<String>> = references.collect();
        field.put(&mut cells, references?)?;
        Some(self.chart_with_cells(sheet, chart.clone(), cells))
    }

    /// A chart of cells with a series in the place of another, with its look.
    /// A series of a scatter or bubble chart takes its sizes along, and its x
    /// values when they are its own.
    pub fn chart_reordered(&self, id: NodeId, from: usize, to: usize) -> Option<Chart> {
        let (sheet, chart) = self.chart_on(id)?;
        let mut chart = chart.clone();
        let count = chart.series_count();
        let group = 1 + usize::from(chart.kind == ChartKind::Bubble);
        let lines = match (chart.kind.has_x_values(), chart.share_x) {
            (false, _) => (0, 1),
            (true, true) => (1, group),
            (true, false) => (0, group + 1),
        };
        let places = count.saturating_sub(lines.0) / lines.1;
        if from == to || from.max(to) >= places || chart.series_in_rows {
            return None;
        }
        let mut cells = chart.cells.take().filter(|own| own.series.len() == count)?;
        take_to(&mut cells.series, lines, from, to);
        chart.styles_mut();
        take_to(&mut chart.series, lines, from, to);
        // What a series whose cells are gone goes on showing.
        let data = &mut chart.data;
        data.formats.resize(count, None);
        take_to(&mut data.formats, lines, from, to);
        take_to(&mut data.cols, lines, from, to);
        for values in &mut data.values {
            take_to(values, lines, from, to);
        }
        Some(self.chart_with_cells(sheet, chart, cells))
    }

    /// A chart of cells without one of its series.
    pub fn chart_without(&self, id: NodeId, at: usize) -> Option<Chart> {
        let (sheet, chart) = self.chart_on(id)?;
        let mut chart = chart.clone();
        if at >= chart.cells.as_ref()?.series.len() {
            return None;
        }
        // The looks that the others show by their place become theirs.
        chart.styles_mut();
        remove_series(&mut chart, at);
        let mut cells = chart.cells.take()?;
        if cells.series.is_empty() {
            cells.categories.clear();
        }
        Some(self.chart_with_cells(sheet, chart, cells))
    }

    /// A chart of cells with its series the other way: the rows of the tables, or
    /// their columns.
    pub fn chart_plotted(&self, id: NodeId, rows: bool) -> Option<Chart> {
        let (sheet, chart) = self.chart_on(id)?;
        let series = self.chart_references(id);
        let areas: Vec<CellsAt> = series
            .into_iter()
            .flat_map(|own| own.values.into_iter().flatten())
            .collect();
        let cells: ChartCells = self.chart_cells(sheet, &areas, Some(rows))?;
        Some(self.chart_with_cells(sheet, chart.clone(), cells))
    }
}

/// The cells that a reference of a chart names.
fn cells_at(names: &mut FormulaNames<'_>, reference: &str) -> Option<CellsAt> {
    let formula = Formula::parse(&format!("={reference}")).ok()?;
    names.cells(&formula.expr)
}

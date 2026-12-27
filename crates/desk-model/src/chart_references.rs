// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Where the cells of a chart are, and the chart with other cells
//! (C5-chart-references).

use desk_chart::{Chart, ChartCells, SeriesCells};
use desk_table::{Area, Formula};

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

    /// Where the cells of each series of a chart are: empty for a chart with data
    /// of its own.
    pub fn chart_references(&self, id: NodeId) -> Vec<SeriesAt> {
        let found = self.chart_on(id);
        let Some((sheet, cells)) =
            found.and_then(|(sheet, chart)| Some((sheet, chart.cells.as_ref()?)))
        else {
            return Vec::new();
        };
        let on = (self.sheets()).and_then(|all| all.iter().position(|own| own.id == sheet));
        let mut names = self.chart_names(on.and_then(|on| u32::try_from(on).ok()));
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

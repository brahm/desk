// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The mode Edit Data References of a chart of a sheet: its cells are marked on
//! their tables, and the pointer changes them (NGRF-04, NGRF-05,
//! C5-chart-references).

use desk_model::chart::Chart;
use desk_model::table::{Area, Rgba};
use desk_model::{Anchor, CellsAt, ChartField, NodeId, ObjectKind};
use gtk::prelude::*;
use gtk::{gdk, gio, glib};

use super::TextEditor;
use super::chart_series::drawn_series;
use super::formula::table_at;
use super::objects::{find, hit};
use super::tables::{CellSelection, cells_rect};
use crate::i18n::tr;
use crate::reference_tabs::{Part, Plotted};
use crate::view::ReferenceMark;

/// The color of the cells of a scatter or bubble chart that are no series of
/// their own, as the x values.
const OTHER: Rgba = Rgba::rgb(0x77, 0x76, 0x7b);

/// The mode, for one chart.
#[derive(Clone, Debug)]
pub(super) struct ChartReferences {
    chart: NodeId,
    drag: Option<Drag>,
}

/// Cells being chosen with the pointer.
#[derive(Clone, Copy, Debug)]
struct Drag {
    /// The part of a series whose cells they are; none for new ones.
    of: Option<(usize, usize)>,
    cells: CellSelection,
}

/// The names of the two ways to plot, for the menu of the bar.
pub fn plot_names() -> [String; 2] {
    [tr("Plot Rows as Series"), tr("Plot Columns as Series")]
}

impl TextEditor {
    /// The chart whose cells are being chosen.
    pub fn chart_of_references(&self) -> Option<NodeId> {
        let state = self.state.borrow();
        state.chart_references.as_ref().map(|mode| mode.chart)
    }

    /// Whether the cells of the selected chart can be chosen on the sheets.
    pub(crate) fn has_cells_to_choose(&self) -> bool {
        self.is_spreadsheet() && self.selected_chart().is_some() && !self.selection_locked()
    }

    /// Starts to choose the cells of the selected chart (AC-1), and scrolls to
    /// the first of them that are on the sheet in sight.
    pub fn edit_chart_references(&self) {
        if !self.has_cells_to_choose() {
            return;
        }
        self.leave_elements();
        let chart = self.selected_objects()[0];
        self.state.borrow_mut().chart_references = Some(ChartReferences { chart, drag: None });
        self.show_selection();
        self.show_reference_tabs();
        self.selection_changed();
        self.focus();
        let Some((table, _)) = self.plotted_lines() else {
            return;
        };
        let series = self.document().chart_references(chart);
        let mut cells = series.iter().flat_map(|own| own.values.iter().flatten());
        if let Some((_, area)) = cells.find(|(of, _)| *of == table) {
            // With the letters and the numbers of the table, when there is room.
            self.show_in_sight(table, Some((0, 0)));
            self.show_in_sight(table, Some((area.row, area.col)));
        }
    }

    /// Ends the choice of the cells of a chart. Whether there was one.
    pub(super) fn close_chart_references(&self) -> bool {
        if self.state.borrow_mut().chart_references.take().is_none() {
            return false;
        }
        self.show_selection();
        self.show_reference_tabs();
        self.selection_changed();
        true
    }

    /// Ends it and goes back to the chart, which may be on another sheet (AC-3).
    pub fn finish_chart_references(&self) -> bool {
        let Some(chart) = self.chart_of_references() else {
            return false;
        };
        self.close_chart_references();
        self.select_objects(vec![chart]);
        self.show_in_sight(chart, None);
        self.focus();
        true
    }

    /// The sheets that have cells of the chart whose cells are being chosen
    /// (AC-4).
    pub fn sheets_of_references(&self) -> Vec<NodeId> {
        let Some(chart) = self.chart_of_references() else {
            return Vec::new();
        };
        let document = self.document();
        let mut sheets = Vec::new();
        for (table, _) in (document.chart_references(chart).iter())
            .flat_map(|series| series.values.iter().flatten())
        {
            if let Some(Anchor::Sheet(sheet)) = document.objects().get(*table).map(|o| o.anchor)
                && !sheets.contains(&sheet)
            {
                sheets.push(sheet);
            }
        }
        sheets
    }

    /// Whether the rows are the series of the chart whose cells are being chosen,
    /// and whether its series share the x values, for a chart that has them.
    pub fn references_plot(&self) -> Option<(bool, Option<bool>)> {
        let id = self.chart_of_references()?;
        let chart = self.chart_of(id)?;
        let share = chart.kind.has_x_values().then_some(chart.share_x);
        Some((self.document().chart_plots_rows(id), share))
    }

    /// Makes the rows or the columns the series of the same cells (AC-11).
    pub fn plot_references(&self, rows: bool) {
        if let Some(id) = self.chart_of_references() {
            self.put_references(id, self.document().chart_plotted(id, rows));
        }
    }

    /// Makes the series of a scatter or bubble chart share the x values, or not.
    pub fn share_x_of_references(&self, share: bool) {
        if let Some((id, chart)) = self
            .chart_of_references()
            .and_then(|id| Some((id, self.chart_of(id)?)))
        {
            let mut chart = (*chart).clone();
            chart.share_x = share;
            self.put_references(id, Some(chart));
        }
    }

    /// Takes a series away from the chart (AC-10).
    fn delete_reference(&self, series: usize) {
        if let Some(id) = self.chart_of_references() {
            self.put_references(id, self.document().chart_without(id, series));
        }
    }

    /// Has a field of the selected chart show the cells that a text names, or
    /// rings when it names none that fit (AC-14 and AC-15).
    pub(crate) fn write_chart_field(&self, field: ChartField, text: &str) {
        let Some(chart) = self.selected_chart().filter(|_| self.has_cells_to_choose()) else {
            return;
        };
        // The line is left many times with no new text.
        if field.text(&chart).is_none_or(|own| own != text) {
            let id = self.selected_objects()[0];
            self.put_references(id, self.document().chart_with_field(id, field, text));
        }
    }

    /// Takes a series of the selected chart to another place among those that it
    /// draws, and goes on with it chosen (AC-16).
    pub(crate) fn order_series(&self, from: usize, to: usize) {
        if from == to || !self.has_cells_to_choose() {
            return;
        }
        let id = self.selected_objects()[0];
        self.put_references(id, self.document().chart_reordered(id, from, to));
        let new = self.selected_chart().map(|chart| drawn_series(&chart));
        if let Some(own) = new.and_then(|all| all.get(to).copied()) {
            self.choose_series(vec![own]);
        }
    }

    /// Puts a chart with other cells in the place of the one that has the id.
    fn put_references(&self, id: NodeId, chart: Option<Chart>) {
        let Some(chart) = chart else {
            self.view.area().error_bell();
            return;
        };
        self.change_document("Edit Chart Data", |edit| {
            let Some(mut object) = edit.document().objects().get(id).cloned() else {
                return Ok(());
            };
            object.kind = ObjectKind::Chart(chart.into());
            edit.replace_object(object)
        });
    }

    /// Whether the mode goes on: its chart is there and may change, and nothing
    /// else is selected.
    fn references_go_on(&self, id: NodeId) -> bool {
        if self.selected_cells().is_some() {
            return false;
        }
        let state = self.state.borrow();
        let objects = state.editor.document().objects();
        let is_chart = |object: &desk_model::Object| {
            matches!(object.kind, ObjectKind::Chart(_)) && !object.locked
        };
        objects.get(id).is_some_and(is_chart) && state.objects.iter().all(|own| *own == id)
    }

    /// The colors of the series of a chart by their cells.
    fn reference_color(chart: &Chart, series: usize) -> Rgba {
        let is_own = !chart.kind.has_x_values()
            || chart.point_series().iter().any(|point| point.y == series)
            || series >= chart.series_count();
        if is_own {
            chart.style(series).color()
        } else {
            OTHER
        }
    }

    /// Marks the cells of the chart of the mode, or ends the mode when it cannot
    /// go on. Whether it is on.
    pub(super) fn show_chart_references(&self) -> bool {
        let Some(id) = self.chart_of_references() else {
            return false;
        };
        if !self.references_go_on(id) {
            self.state.borrow_mut().chart_references = None;
            return false;
        }
        let Some(chart) = self.chart_of(id) else {
            return false;
        };
        let series = self.document().chart_references(id);
        let state = self.state.borrow();
        let drag = state.chart_references.as_ref().and_then(|mode| mode.drag);
        // The names have an outline alone, and the values a tint and the dots.
        let mark = |cells: CellSelection, color: Rgba, values: bool| {
            Some(ReferenceMark {
                at: cells_rect(&state.layout, cells)?,
                color: (color.r, color.g, color.b),
                tint: values,
                handles: values,
            })
        };
        let mut marks = Vec::new();
        for (s, own) in series.iter().enumerate() {
            let color = Self::reference_color(&chart, s);
            marks.extend(
                own.name
                    .and_then(|name| mark(selection_of(name), color, false)),
            );
            for (part, cells) in own.values.iter().enumerate() {
                let dragged = drag.filter(|drag| drag.of == Some((s, part)));
                let cells = dragged.map(|drag| drag.cells).or(cells.map(selection_of));
                marks.extend(cells.and_then(|cells| mark(cells, color, true)));
            }
        }
        if let Some(drag) = drag.filter(|drag| drag.of.is_none()) {
            let color = Self::reference_color(&chart, series.len());
            marks.extend(mark(drag.cells, color, true));
        }
        self.view.set_reference_marks(marks);
        true
    }

    /// The table that shows its letters and numbers in the mode, the first with
    /// cells of the chart on the sheet in sight, and which of them are series
    /// (AC-6).
    pub(super) fn plotted_lines(&self) -> Option<(NodeId, Plotted)> {
        let id = self.chart_of_references()?;
        let chart = self.chart_of(id)?;
        let document = self.document();
        let rows = document.chart_plots_rows(id);
        let page = self.view.current_page()?;
        let state = self.state.borrow();
        let is_here = |table: NodeId| find(&state.layout, table).is_some_and(|(at, _)| at == page);
        let mut table = None;
        let mut lines = Vec::new();
        for (s, own) in document.chart_references(id).iter().enumerate() {
            for (of, area) in own.values.iter().flatten() {
                if table.is_none() && is_here(*of) {
                    table = Some(*of);
                }
                if table == Some(*of) {
                    let line = if rows { area.row } else { area.col };
                    lines.push((line, Self::reference_color(&chart, s), s));
                }
            }
        }
        Some((table?, Plotted { rows, lines }))
    }

    /// Answers a press while the cells of a chart are chosen. Whether it took
    /// it; one on something else ends the mode (AC-3).
    pub(super) fn press_for_references(&self, page: usize, x: f32, y: f32, presses: i32) -> bool {
        let Some(id) = self.chart_of_references() else {
            return false;
        };
        if let Some(drag) = self.reference_by_dot(id, page, x, y) {
            self.set_reference_drag(Some(drag));
            return true;
        }
        if let Some(part) = self.bar_at(page, x, y) {
            if presses == 1 {
                self.press_reference_bar(id, part, (page, x, y));
            }
            return true;
        }
        let (cell, on_chart) = {
            let state = self.state.borrow();
            let objects = state.layout.pages.get(page).map(|page| &page.objects);
            let placed = objects.and_then(|objects| table_at(objects, x, y));
            let cell = placed.and_then(|placed| {
                let (x, y) = placed.to_frame(x, y);
                Some((placed.object.id, placed.table.as_ref()?.cell_at(x, y)?))
            });
            let on = hit(&state.layout, page, x, y, 0.0, state.selectable);
            (cell, on == Some(id))
        };
        let Some((of, cell)) = cell else {
            if !on_chart {
                self.close_chart_references();
            }
            return false;
        };
        let Some(table) = self.table_of(of).filter(|_| presses == 1) else {
            return true;
        };
        let (row, col) = cell;
        let headers = (row < table.header_rows(), col < table.header_cols());
        match headers {
            (false, false) => self.set_reference_drag(Some(Drag {
                of: None,
                cells: CellSelection {
                    id: of,
                    anchor: cell,
                    focus: cell,
                },
            })),
            (true, false) => self.add_line(id, of, (false, col)),
            (false, true) => self.add_line(id, of, (true, row)),
            (true, true) => self.view.area().error_bell(),
        }
        true
    }

    /// The part of a series whose dot is at a point of a page, with the corner of
    /// its cells that stays.
    fn reference_by_dot(&self, id: NodeId, page: usize, x: f32, y: f32) -> Option<Drag> {
        let reach = 8.0 / self.view.scale();
        let (x, y) = (f64::from(x), f64::from(y));
        let near = |cx: f64, cy: f64| (x - cx).hypot(y - cy) <= reach;
        let series = self.document().chart_references(id);
        let state = self.state.borrow();
        let parts = series.iter().enumerate().rev().flat_map(|(s, own)| {
            let parts = own.values.iter().enumerate();
            parts.filter_map(move |(part, cells)| Some(((s, part), (*cells)?)))
        });
        parts.into_iter().find_map(|(of, cells)| {
            let mut cells = selection_of(cells);
            let at = cells_rect(&state.layout, cells).filter(|at| at.page == page)?;
            if near(at.x0, at.y0) {
                std::mem::swap(&mut cells.anchor, &mut cells.focus);
            } else if !near(at.x1, at.y1) {
                return None;
            }
            Some(Drag {
                of: Some(of),
                cells,
            })
        })
    }

    /// Answers a press on a letter or a number: that of a series opens its menu,
    /// and another adds its cells (AC-8, AC-10).
    fn press_reference_bar(&self, id: NodeId, part: Part, (page, x, y): (usize, f32, f32)) {
        let Some((of, plotted)) = self.plotted_lines() else {
            return;
        };
        let at = self.view.to_area(page, x.into(), y.into());
        match (series_of(&plotted, part).zip(at), line_of(part)) {
            (Some((series, at)), _) => self.open_series_menu(series, at),
            (None, Some(line)) => self.add_line(id, of, line),
            _ => {}
        }
    }

    /// Adds a whole row or column of a table as a series. The rows alone enter a
    /// chart whose series are rows, and the columns another (AC-8).
    fn add_line(&self, id: NodeId, of: NodeId, (row, at): (bool, u32)) {
        let document = self.document();
        let has = !document.chart_references(id).is_empty();
        let Some(table) = self.table_of(of) else {
            return;
        };
        if has && document.chart_plots_rows(id) != row {
            self.view.area().error_bell();
            return;
        }
        let area = if row {
            Area::between((at, table.header_cols()), (at, table.cols() - 1))
        } else {
            let last = table.body_end().max(table.body_start() + 1) - 1;
            Area::between((table.body_start(), at), (last, at))
        };
        self.put_references(id, document.chart_with_more(id, &[(of, area)]));
    }

    fn set_reference_drag(&self, drag: Option<Drag>) {
        if let Some(mode) = &mut self.state.borrow_mut().chart_references {
            mode.drag = drag;
        }
        self.show_chart_references();
    }

    fn reference_drag(&self) -> Option<(NodeId, Drag)> {
        let state = self.state.borrow();
        let mode = state.chart_references.as_ref()?;
        Some((mode.chart, mode.drag?))
    }

    /// Follows the pointer while it chooses cells of a chart. Whether it does.
    pub(super) fn drag_for_references(&self, x: f64, y: f64) -> bool {
        let Some((id, mut drag)) = self.reference_drag() else {
            return false;
        };
        let Some((mut row, mut col)) = self.cell_of_table_under(drag.cells.id, x, y) else {
            return true;
        };
        // The cells of a series stay in its line (AC-9).
        if drag.of.is_some() {
            if self.document().chart_plots_rows(id) {
                row = drag.cells.anchor.0;
            } else {
                col = drag.cells.anchor.1;
            }
        }
        if drag.cells.focus != (row, col) {
            drag.cells.focus = (row, col);
            self.set_reference_drag(Some(drag));
        }
        true
    }

    /// Puts the cells that the pointer chose in the chart.
    pub(super) fn end_references_drag(&self) {
        let Some((id, drag)) = self.reference_drag() else {
            return;
        };
        self.set_reference_drag(None);
        let Some(table) = self.table_of(drag.cells.id) else {
            return;
        };
        let cells: CellsAt = (drag.cells.id, drag.cells.area(&table));
        let document = self.document();
        let Some((s, part)) = drag.of else {
            self.put_references(id, document.chart_with_more(id, &[cells]));
            return;
        };
        let was = document.chart_references(id);
        let was = was.get(s).and_then(|own| own.values.get(part).copied());
        if was != Some(Some(cells)) {
            self.put_references(id, document.chart_with_values(id, (s, part), cells));
        }
    }

    /// Answers a secondary click on the letters and the numbers in the mode, which
    /// opens the menu of the series there. Whether it took it.
    pub fn context_of_references(&self, x: f64, y: f64) -> bool {
        let at = self
            .view
            .page_at(x, y)
            .filter(|_| self.chart_of_references().is_some());
        let part = at.and_then(|(page, px, py)| self.bar_at(page, px as f32, py as f32));
        let Some((part, (_, plotted))) = part.zip(self.plotted_lines()) else {
            return false;
        };
        if let Some(series) = series_of(&plotted, part) {
            self.open_series_menu(series, (x, y));
        }
        true
    }

    /// The menu of a series in its cells (AC-10).
    fn series_menu(&self, series: usize) -> Option<gio::Menu> {
        let chart = self.chart_of(self.chart_of_references()?)?;
        let commands = gio::Menu::new();
        let item = gio::MenuItem::new(Some(&tr("_Delete Series")), None);
        let target = u32::try_from(series).ok()?.to_variant();
        item.set_action_and_target_value(Some("series.delete"), Some(&target));
        commands.append_item(&item);
        let menu = gio::Menu::new();
        menu.append_section(Some(chart.series_name(series)), &commands);
        Some(menu)
    }

    /// The commands of that menu.
    fn series_actions(&self) -> gio::SimpleActionGroup {
        let actions = gio::SimpleActionGroup::new();
        let delete = gio::SimpleAction::new("delete", Some(glib::VariantTy::UINT32));
        let weak = self.downgrade();
        delete.connect_activate(move |_, target| {
            let series = target.and_then(glib::Variant::get::<u32>);
            if let Some((this, series)) = weak.upgrade().zip(series) {
                this.delete_reference(series as usize);
            }
        });
        actions.add_action(&delete);
        actions
    }

    fn open_series_menu(&self, series: usize, (x, y): (f64, f64)) {
        let Some(menu) = self.series_menu(series) else {
            return;
        };
        let popover = gtk::PopoverMenu::from_model(Some(&menu));
        popover.insert_action_group("series", Some(&self.series_actions()));
        popover.set_has_arrow(false);
        popover.set_halign(gtk::Align::Start);
        popover.set_parent(self.view.area());
        popover.set_pointing_to(Some(&gdk::Rectangle::new(x as i32, y as i32, 1, 1)));
        // The command chosen runs after the menu closes.
        popover.connect_closed(|popover| {
            let popover = popover.clone();
            glib::idle_add_local_once(move || popover.unparent());
        });
        glib::idle_add_local_once(move || popover.popup());
    }
}

/// The row, or the column, whose number or letter is a part of the bars.
fn line_of(part: Part) -> Option<(bool, u32)> {
    match part {
        Part::Row(at) | Part::RowMenu(at) => Some((true, at)),
        Part::Column(at) | Part::ColumnMenu(at) => Some((false, at)),
        _ => None,
    }
}

/// The series whose number or letter is a part of the bars.
fn series_of(plotted: &Plotted, part: Part) -> Option<usize> {
    let line = line_of(part)?;
    let mut lines = plotted.lines.iter();
    let own = lines.find(|own| (plotted.rows, own.0) == line)?;
    Some(own.2)
}

/// Some cells, as they are selected.
fn selection_of((id, area): CellsAt) -> CellSelection {
    CellSelection {
        id,
        anchor: (area.row, area.col),
        focus: (area.row_end() - 1, area.col_end() - 1),
    }
}

#[cfg(test)]
#[path = "chart_references_test.rs"]
mod tests;

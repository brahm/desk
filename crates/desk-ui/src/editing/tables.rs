// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Tables and charts on the pages (TAB-01 to TAB-32, GRF-01 to GRF-20):
//! inserting them, selecting cells of a table, typing in them and
//! changing them as one step of the history each.
//!
//! A click on a selected table selects the cell under it, and a double
//! click edits it, as in iWork. With cells selected, the arrows move
//! between them, Shift extends the selection, Tab and Return go to the
//! next cell, and typing replaces what the cell holds.

use std::borrow::Cow;
use std::sync::Arc;

use desk_model::chart::{Chart, ChartCells, ChartKind};
use desk_model::table::{
    Area, Border, BorderSet, CellRef, Format, Landing, Locale, Region, Step, TableKind,
};
use desk_model::{
    Anchor, CellStyle, Document, Frame, Length, NodeId, Object, ObjectKind, Table, Wrap,
};
use gtk::prelude::*;
use gtk::{gdk, glib};

use super::TextEditor;
use super::objects::find;
use crate::chart_types::ChartType;

/// How far a chart of the cells of a table goes under it, in points.
const UNDER_TABLE: f64 = 20.0;

/// The rows that Sort takes: those of the cells selected, or all with cells of
/// one row.
pub(super) fn rows_to_sort(area: Area) -> Option<(u32, u32)> {
    (area.rows > 1).then(|| (area.row, area.row_end()))
}

/// Where Tab started, while Tab alone moves the cell in focus.
#[derive(Clone, Copy)]
pub(super) struct Tabbed {
    /// The table and the cell that Tab reached.
    at: (NodeId, (u32, u32)),
    /// The column where it started.
    start: u32,
}

/// The cells selected in a table: the cell where the selection started
/// and the one it reaches.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CellSelection {
    /// The table.
    pub id: NodeId,
    /// The first cell, by row and column.
    pub anchor: (u32, u32),
    /// The cell that the keyboard moves.
    pub focus: (u32, u32),
}

/// Whether the cells of a placed table can be selected.
// shortcut: not those of a table in a turned group, whose field and frame would show upright over it, until iWork is read on it (D-243).
pub(super) fn shows_cells(placed: &desk_layout::PlacedObject) -> bool {
    placed.table.is_some() && placed.object.rotation == 0
}

impl CellSelection {
    /// The cells, grown to take in whole merged cells (TAB-07).
    pub fn area(&self, table: &Table) -> Area {
        table.selection_area(self.anchor, self.focus)
    }

    /// The name of the cells, as formulas write it: "B2", or "B2:F7".
    pub fn name(&self, table: &Table) -> String {
        let area = self.area(table);
        let first = cell_name(area.row, area.col);
        if (area.rows, area.cols) == (1, 1) || table.merge_at(area.row, area.col) == Some(area) {
            return first;
        }
        format!(
            "{first}:{}",
            cell_name(area.row_end() - 1, area.col_end() - 1)
        )
    }
}

/// The name of a cell, as "B2".
pub(super) fn cell_name(row: u32, col: u32) -> String {
    format!("{}{}", CellRef::column_name(col), row + 1)
}

/// Where a cell goes when all that was typed in it is an email or web
/// address, or a phone number, which becomes a link as in the text (TXT-07,
/// NS-0663).
pub(super) fn typed_link(text: &str) -> Option<Arc<str>> {
    let text = text.trim();
    let (range, link) = super::links::typed_link(text, &crate::preferences::get())?;
    (range == (0..text.len())).then(|| link.into())
}

impl super::State {
    /// The cells selected of an object that is a table, or all of them when
    /// none is.
    pub(super) fn cells_of(&self, object: &Object) -> Option<Area> {
        let ObjectKind::Table(table) = &object.kind else {
            return None;
        };
        let whole = Area {
            row: 0,
            col: 0,
            rows: table.rows(),
            cols: table.cols(),
        };
        let cells = self.cells.filter(|cells| cells.id == object.id);
        Some(cells.map_or(whole, |cells| cells.area(table)))
    }
}

/// Changes a table by its text, whose frame then takes the size that the
/// table has with it.
pub(super) fn fitting<T>(
    edit: &mut desk_model::Edit,
    id: NodeId,
    change: impl FnOnce(&mut desk_model::Edit) -> Result<T, desk_model::ModelError>,
) -> Result<T, desk_model::ModelError> {
    let value = change(edit)?;
    let document = edit.document();
    let Some(mut object) = document.objects().get(id).cloned() else {
        return Ok(value);
    };
    let ObjectKind::Table(table) = &object.kind else {
        return Ok(value);
    };
    let (old, (width, height)) = (object.frame, size_in(document, table));
    object.frame.width = desk_model::Length::from_pt(width);
    object.frame.height = desk_model::Length::from_pt(height);
    if object.frame != old {
        edit.untracked(|edit| edit.replace_object(object))?;
        if crate::preferences::get().move_objects_aside {
            edit.move_aside(id, old)?;
        }
    }
    Ok(value)
}

/// The size a table takes on the pages of a document, in points.
pub(super) fn size_in(document: &Document, table: &Table) -> (f64, f64) {
    let (w, h) = crate::with_text_system(|system| desk_layout::table_size(document, table, system));
    (f64::from(w), f64::from(h))
}

/// Lays out a document that opens. Its tables take the size that their text
/// gives them, which the file of a spreadsheet does not say.
pub(super) fn opened(document: Document) -> (Document, desk_layout::DocumentLayout) {
    let layout = crate::lay_out(&document);
    let placed = layout.pages.iter().flat_map(|page| &page.objects);
    let sizes: Vec<_> = placed
        .filter_map(|placed| {
            let table = placed.table.as_ref()?;
            let far = |one: f32, other: f32| (one - other).abs() > 0.01;
            let (width, height) = (table.width(), table.height());
            (far(width, placed.width) || far(height, placed.height)).then_some((
                placed.object.id,
                width,
                height,
            ))
        })
        .collect();
    if sizes.is_empty() {
        return (document, layout);
    }
    let locked = document.is_locked();
    let mut editor = desk_model::Editor::new(document);
    editor.set_locked(false);
    let done = editor.edit("Open", |edit| {
        for (id, width, height) in sizes {
            if let Some(mut object) = edit.document().objects().get(id).cloned() {
                object.frame.width = desk_model::Length::from_pt(width.into());
                object.frame.height = desk_model::Length::from_pt(height.into());
                edit.untracked(|edit| edit.replace_object(object))?;
            }
        }
        Ok(())
    });
    if let Err(error) = done {
        glib::g_warning!("desk", "cannot fit the tables: {error}");
    }
    editor.set_locked(locked);
    let document = editor.document().clone();
    let layout = crate::lay_out(&document);
    (document, layout)
}

/// A table given another size, by itself or with its group: its columns and
/// rows grow or shrink in proportion, and the frame takes the size of the
/// table (TAB-03).
pub(super) fn fit_tables(document: &Document, object: &mut Object, before: &Object) {
    if object.frame.width == before.frame.width && object.frame.height == before.frame.height {
        return;
    }
    if matches!(object.kind, ObjectKind::Group(_)) {
        let mut members = object.members().to_vec();
        for (member, before) in members.iter_mut().zip(before.members()) {
            fit_tables(document, member, before);
        }
        if members != object.members() {
            *object = object.framed(members);
        }
        return;
    }
    let ObjectKind::Table(table) = &object.kind else {
        return;
    };
    let (old_w, old_h) = (before.frame.width.to_pt(), before.frame.height.to_pt());
    let (new_w, new_h) = (object.frame.width.to_pt(), object.frame.height.to_pt());
    let mut table = (**table).clone();
    if old_w > 0.0 && (new_w - old_w).abs() > 0.01 {
        table.scale_width((new_w * 1000.0).max(6_000.0) as u32);
    }
    if old_h > 0.0 && (new_h - old_h).abs() > 0.01 {
        let ratio = new_h / old_h;
        for r in 0..table.rows() {
            table.set_height(r, (f64::from(table.height(r)) * ratio) as u32);
        }
    }
    let (w, h) = size_in(document, &table);
    object.frame.width = desk_model::Length::from_pt(w);
    object.frame.height = desk_model::Length::from_pt(h);
    object.kind = ObjectKind::Table(Arc::new(table));
}

/// The rows, or the columns, that some areas cross, in order.
pub(super) fn lines(areas: &[Area], rows: bool) -> std::collections::BTreeSet<u32> {
    let of = |area: &Area| {
        if rows {
            area.row..area.row_end()
        } else {
            area.col..area.col_end()
        }
    };
    areas.iter().flat_map(of).collect()
}

/// The rectangle of some cells of a table, on its page.
pub(super) fn cells_rect(
    layout: &desk_layout::DocumentLayout,
    cells: CellSelection,
) -> Option<crate::text_nav::SpanRect> {
    let (page, placed) = find(layout, cells.id)?;
    let layout = placed.table.as_ref()?;
    let ObjectKind::Table(table) = &placed.object.kind else {
        return None;
    };
    let area = cells.area(table);
    let (x0, y0) = (f64::from(placed.x), f64::from(placed.y));
    let first = layout.cell_rect(area.row, area.col)?;
    let last = layout.cell_rect(area.row_end() - 1, area.col_end() - 1)?;
    // From right to left, the first cell is on the right (W139).
    let left = first.0.min(last.0);
    let right = (first.0 + first.2).max(last.0 + last.2);
    Some(crate::text_nav::SpanRect {
        page,
        x0: x0 + f64::from(left),
        y0: y0 + f64::from(first.1),
        x1: x0 + f64::from(right),
        y1: y0 + f64::from(last.1 + last.3),
        laid_out: None,
    })
}

impl TextEditor {
    /// The cells selected, while the only object selected is a table.
    /// None in a locked table, whose cells cannot be edited (PXV-16).
    pub fn selected_cells(&self) -> Option<CellSelection> {
        let state = self.state.borrow();
        let cells = state.cells?;
        let locked = state
            .editor
            .document()
            .objects()
            .get(cells.id)
            .is_some_and(|o| o.locked);
        (state.objects == [cells.id] && !locked).then_some(cells)
    }

    /// What the rules of the commands read of the cells selected (B-168
    /// AC-9): the rows and the columns of the area, whether it takes a
    /// whole row or column, whether it is one merged cell, and whether its
    /// first row and its first column hold something to fill with.
    pub fn selected_cell_state(&self, into: &mut crate::commands::State) {
        let Some(cells) = self.shown_cells() else {
            // A table selected whole keeps its only row and its only column.
            if let Some((table, _)) = self.table_selection() {
                into.every_row = table.rows() == 1;
                into.every_column = table.cols() == 1;
            }
            return;
        };
        let state = self.state.borrow();
        let Some(ObjectKind::Table(table)) = Self::main_document(&state)
            .objects()
            .get(cells.id)
            .map(|o| &o.kind)
        else {
            return;
        };
        let area = cells.area(table);
        let object = Self::main_document(&state).objects().get(cells.id);
        let areas = if state.typed_cell().is_some() {
            vec![area]
        } else {
            object.and_then(|o| state.areas_of(o)).unwrap_or_default()
        };
        // The commands of one range are off with cells here and there.
        let one_place = areas.len() < 2;
        into.rows = area.rows;
        into.columns = area.cols;
        into.scattered = !one_place;
        into.every_row = lines(&areas, true).len() == table.rows() as usize;
        into.every_column = lines(&areas, false).len() == table.cols() as usize;
        let full = |taken: u32, more: u32| taken + more > desk_model::table::MAX_HEADERS;
        into.rows_full = (area.row_end() <= table.header_rows()
            && full(table.header_rows(), area.rows))
            || (area.row >= table.body_end() && full(table.footer_rows(), area.rows));
        into.columns_full =
            area.col_end() <= table.header_cols() && full(table.header_cols(), area.cols);
        into.merged = table.merge_at(area.row, area.col) == Some(area);
        let one = one_place && table.span(area.row, area.col) == area;
        into.one_cell = one;
        into.sorts = table.sorted_rows(rows_to_sort(area)).is_some();
        into.has_message = one && Self::has_message(&state, cells.id, (area.row, area.col));
        // Each half has room for a line of its text (T063).
        let style = &table.cell(area.row, area.col).style;
        let sample = desk_model::cell_sample(style);
        let (lines, letters) = desk_model::table_look(&table.style, false);
        let styles = Self::main_document(&state).styles();
        let look = styles.with_cell_look(lines, letters);
        let size = sample.runs().next().map_or(0.0, |run| {
            look.resolve_character(sample.style(), run.style, &run.attrs)
                .font_size
                .to_pt()
        });
        let inset = f64::from(2 * table.inset(area.row, area.col)) / 1000.0;
        let fits = |whole: u32, line: f64| f64::from(whole) / 2000.0 >= line + inset;
        into.split_rows =
            one && (area.rows > 1 || (!into.rows_full && fits(table.height(area.row), size * 1.2)));
        into.split_columns =
            one && (area.cols > 1 || (!into.columns_full && fits(table.width(area.col), size)));
        let holds = |row, col| {
            !matches!(
                table.cell(row, col).content,
                desk_model::table::Content::Empty
            )
        };
        into.fill_down = (area.col..area.col_end()).any(|col| holds(area.row, col));
        into.fill_right = (area.row..area.row_end()).any(|row| holds(row, area.col));
        into.fill_up = (area.col..area.col_end()).any(|col| holds(area.row_end() - 1, col));
        into.fill_left = (area.row..area.row_end()).any(|row| holds(row, area.col_end() - 1));
        into.row_above = area.row > 0;
        into.column_before = area.col > 0;
        let all = || areas.iter().flat_map(Area::cells);
        into.filled = all().any(|(row, col)| holds(row, col));
        let body = |(row, col)| holds(row, col) && table.region(row, col) == Region::Body;
        let whole = into.every_row || into.every_column;
        into.autofills = one_place && (!whole || area.cells().any(body));
        let first = |(row, col)| table.merge_at(row, col).is_some();
        into.merges = all().any(first);
    }

    /// Whether the selected object is locked: a locked table or chart is
    /// moved, resized and edited only once unlocked (PXV-16).
    pub fn selection_locked(&self) -> bool {
        let state = self.state.borrow();
        let [id] = state.objects[..] else {
            return false;
        };
        state
            .editor
            .document()
            .objects()
            .get(id)
            .is_some_and(|o| o.locked)
    }

    /// Moves the selected cells into their table when a change left it with
    /// fewer rows or columns, as Undo of a row does, or selects none when
    /// the table is gone.
    pub(super) fn keep_cells_in_table(&self) {
        let Some(mut cells) = self.state.borrow().cells else {
            return;
        };
        let table = self.table_of(cells.id);
        let kept = table.map(|table| {
            for (row, col) in [&mut cells.anchor, &mut cells.focus] {
                *row = (*row).min(table.rows() - 1);
                *col = (*col).min(table.cols() - 1);
            }
            cells
        });
        self.state.borrow_mut().cells = kept;
    }

    /// The selected table and its selected cells, or all its cells when
    /// none are selected.
    pub fn table_selection(&self) -> Option<(Arc<Table>, Area)> {
        self.table_shown(false)
    }

    /// The same, or with `typed` the table and the cell whose text is being
    /// edited, if one is.
    pub fn table_shown(&self, typed: bool) -> Option<(Arc<Table>, Area)> {
        if let Some(cells) = self.shown_cells().filter(|_| typed && self.types_in_cell()) {
            let table = self.table_of(cells.id)?;
            let area = cells.area(&table);
            return Some((table, area));
        }
        let state = self.state.borrow();
        let [id] = state.objects[..] else {
            return None;
        };
        let object = state.editor.document().objects().get(id)?;
        let area = state.cells_of(object)?;
        match &object.kind {
            ObjectKind::Table(table) => Some((table.clone(), area)),
            _ => None,
        }
    }

    /// The selected chart, with what its cells show now.
    pub fn selected_chart(&self) -> Option<Arc<Chart>> {
        match self.state.borrow().objects[..] {
            [id] => self.chart_of(id),
            _ => None,
        }
    }

    /// The chart of an object, with what its cells show now.
    pub(super) fn chart_of(&self, id: NodeId) -> Option<Arc<Chart>> {
        let state = self.state.borrow();
        let document = state.editor.document();
        let ObjectKind::Chart(chart) = &document.objects().get(id)?.kind else {
            return None;
        };
        let now = desk_model::table::now();
        Some(
            match document.chart_shown(id, chart, now, &document.locale()) {
                Cow::Borrowed(_) => chart.clone(),
                Cow::Owned(shown) => Arc::new(shown),
            },
        )
    }

    /// The language and region that tables and date fields write numbers
    /// and dates in (PXV-09).
    pub fn locale(&self) -> Locale {
        self.state.borrow().editor.document().locale()
    }

    /// Puts a new table in the middle of the page shown and selects its
    /// first cell (TAB-01): five rows and four columns with a header row
    /// and a header column, as iWork makes them.
    pub fn insert_table(&self) {
        self.insert_table_of(None, None);
    }

    /// Puts a new table in the look of a table style, as a click on the
    /// style in the popover of the Table button does (PXV-14), or in the
    /// look of new tables, with the headers and the footer of a kind of table
    /// when one is given (T051).
    pub fn insert_table_of(&self, style: Option<desk_model::StyleId>, kind: Option<TableKind>) {
        if self.insert_table_on_sheet(style, kind) {
            return;
        }
        let mut table = new_table(self.room_for_table(), (5, 4), 1);
        self.document().table_styles().dress(&mut table, style);
        if let Some(kind) = kind {
            table.set_kind(kind);
        }
        let first = (table.header_rows(), 0);
        self.add_table(table, None, first, "Insert Table", |_| Ok(()));
    }

    /// How wide a new table is, in points: as the text, or as its first
    /// column when it has more.
    pub(super) fn room_for_table(&self) -> f64 {
        let setup = self.state.borrow().layout.setup;
        let room = setup.width.to_pt() - setup.margin_left.to_pt() - setup.margin_right.to_pt();
        let columns = setup.layout.columns;
        if columns.count > 1 {
            room * f64::from(columns.widths[0]) / 1_000_000.0
        } else {
            room
        }
    }

    /// The name of the next table: Table and the number after those of
    /// the document.
    pub(super) fn next_table_name(&self) -> String {
        let count = self
            .document()
            .objects()
            .iter()
            .filter(|o| matches!(o.kind, ObjectKind::Table(_)))
            .count();
        format!("{} {}", crate::i18n::tr("Table"), count + 1)
    }

    /// Puts a new table centered on `at` of a page, and selects it with the
    /// cell `cell` chosen. With no place, it goes in the line of the cursor
    /// in body text, as in Pages 16.0, and otherwise in the middle of the
    /// page shown (B-124-arrange AC-43). `also` makes the rest of the step
    /// `name`, such as emptying the cells the table was made from.
    pub(super) fn add_table(
        &self,
        mut table: Table,
        at: Option<(usize, f64, f64)>,
        cell: (u32, u32),
        name: &str,
        also: impl FnOnce(&mut desk_model::Edit) -> Result<(), desk_model::ModelError>,
    ) {
        table.name = self.next_table_name();
        let size = self.table_size(&table);
        let (page, frame) = self.placed_frame(|_| size, at);
        let in_line = at.is_none()
            && self.story().is_none()
            && !self.has_selected_objects()
            && super::placement::has_text(&self.document());
        self.leave_story(None);
        self.close_cell_editor(false);
        let selection = self.selection();
        let cursor = selection.ordered().1;
        let result = self.state.borrow_mut().editor.edit(name, |edit| {
            let id = edit.new_id();
            let mut object = Object::new(id, ObjectKind::Table(Arc::new(table)), frame);
            object.anchor = edit.document().anchor_on(page);
            object.wrap = Wrap::AboveAndBelow;
            if in_line {
                let at = super::at_spot(edit.document(), cursor)?;
                edit.insert_object_in_text(at, object)?;
            } else {
                super::placement::add_moving(edit, object)?;
            }
            also(edit)?;
            Ok(id)
        });
        match result {
            Ok(id) => {
                self.select_new_object(selection, id);
                self.select_cell(id, cell);
            }
            Err(error) => glib::g_warning!("desk", "cannot insert a table: {error}"),
        }
    }

    /// Puts a new chart of a kind in the middle of the page shown, with
    /// the data of iWork, and selects it (GRF-01, GRF-03).
    pub fn insert_chart(&self, kind: ChartKind) {
        self.insert_chart_of(kind.into(), None);
    }

    /// Puts a new chart of a type in the colors and the text of a chart
    /// style, as a click in the popover of the Chart button does (W080), or
    /// in those of new charts.
    pub fn insert_chart_of(&self, of: ChartType, style: Option<usize>) {
        let (page, frame) =
            self.placed_frame(|(w, _)| (w.min(360.0), w.min(360.0) * 2.0 / 3.0), None);
        let (chart, frame) = self.new_chart(of, style, page, frame);
        self.add_chart(chart, page, frame);
    }

    /// A new chart for a frame on a page, with the cells selected or the
    /// sample data. One of cells goes under them.
    pub(super) fn new_chart(
        &self,
        of: ChartType,
        style: Option<usize>,
        page: usize,
        mut frame: Frame,
    ) -> (Chart, Frame) {
        let mut chart = Chart::new(of.kind);
        of.give(&mut chart);
        if let Some(style) = style.and_then(|s| self.document().chart_styles().get(s).cloned()) {
            style.apply_to(&mut chart);
        }
        if let Some((cells, (x, y))) = self.cells_to_chart(page) {
            let document = self.document();
            if let Anchor::Sheet(sheet) = document.anchor_on(page) {
                chart = document.chart_with_cells(sheet, chart, cells);
            }
            (frame.x, frame.y) = (x, y);
        } else {
            // The names of the sample data, in the language of the app.
            for (i, row) in chart.data.rows.iter_mut().enumerate() {
                *row = format!("{} {}", crate::i18n::tr("Region"), i + 1);
            }
        }
        (chart, frame)
    }

    /// Puts a chart in a frame of a page, and selects it.
    pub(super) fn add_chart(&self, chart: Chart, page: usize, frame: Frame) {
        self.leave_story(None);
        self.close_cell_editor(false);
        let selection = self.selection();
        let result = self.state.borrow_mut().editor.edit("Insert Chart", |edit| {
            let id = edit.new_id();
            let mut object = Object::new(id, ObjectKind::Chart(Arc::new(chart)), frame);
            object.anchor = edit.document().anchor_on(page);
            object.wrap = Wrap::Automatic;
            super::placement::add_moving(edit, object)?;
            Ok(id)
        });
        match result {
            Ok(id) => {
                self.select_new_object(selection, id);
                self.show_in_sight(id, None);
            }
            Err(error) => glib::g_warning!("desk", "cannot insert a chart: {error}"),
        }
    }

    /// The cells that a new chart on a sheet shows, those selected or all of
    /// the tables selected, and where it goes, under them (T117).
    fn cells_to_chart(&self, page: usize) -> Option<(ChartCells, (Length, Length))> {
        let state = self.state.borrow();
        let document = state.editor.document();
        let Anchor::Sheet(sheet) = document.anchor_on(page) else {
            return None;
        };
        let mut areas = Vec::new();
        let (mut x, mut y) = (f32::MAX, f32::MIN);
        for id in &state.objects {
            let Some(object) = document.objects().get(*id) else {
                continue;
            };
            let Some(of_table) = state.areas_of(object) else {
                continue;
            };
            areas.extend(of_table.into_iter().map(|area| (*id, area)));
            if let Some((_, placed)) = find(&state.layout, *id) {
                x = x.min(placed.x);
                y = y.max(placed.y + placed.height);
            }
        }
        let cells = document.chart_cells(sheet, &areas, None)?;
        let y = f64::from(y) + UNDER_TABLE;
        Some((cells, (Length::from_pt(f64::from(x)), Length::from_pt(y))))
    }

    /// The values of the cells of a table of the document, with its formulas
    /// computed.
    pub(crate) fn table_values(&self, table: &Table) -> Arc<desk_model::table::Values> {
        let document = self.document();
        document.table_values(table, desk_model::table::now(), &document.locale())
    }

    /// The size a table takes on the page, in points.
    pub(super) fn table_size(&self, table: &Table) -> (f64, f64) {
        size_in(&self.document(), table)
    }

    /// Changes the selected table as one step of the history, and the
    /// selected cells with it; the frame takes the size of the table.
    pub fn change_table(&self, name: &str, change: impl FnOnce(&mut Table, &mut CellSelection)) {
        self.edit_table(name, Some(|_: &mut Table| {}), change);
    }

    /// Changes the rows, columns, borders, merges or order of the selected
    /// table, or moves or fills its cells, as one step of the history:
    /// none of it is a tracked change of its cells, as Pages '09 tracked
    /// none (REV-05).
    pub fn rearrange_table(&self, name: &str, change: impl FnOnce(&mut Table, &mut CellSelection)) {
        self.edit_table(name, None::<fn(&mut Table)>, change);
    }

    /// Changes the selected table with `change` in one step of the
    /// history: tracked when `arrange` is given, which first rearranges
    /// the table without being tracked, as a paste adds the rows and
    /// columns it needs before it writes the cells (REV-05).
    pub(super) fn edit_table(
        &self,
        name: &str,
        arrange: Option<impl FnOnce(&mut Table)>,
        change: impl FnOnce(&mut Table, &mut CellSelection),
    ) {
        // The cell being edited has what was typed, and is selected again.
        self.leave_cell_for_change();
        let Some((table, _)) = self.table_selection() else {
            return;
        };
        if self.selection_locked() {
            return;
        }
        let id = self.selected_objects()[0];
        let whole = CellSelection {
            id,
            anchor: (0, 0),
            focus: (table.rows() - 1, table.cols() - 1),
        };
        let selected = self.state.borrow().cells.filter(|c| c.id == id);
        let mut cells = selected.unwrap_or(whole);
        let tracked = arrange.is_some();
        let mut arranged = (*table).clone();
        if let Some(arrange) = arrange {
            arrange(&mut arranged);
        }
        let mut changed = arranged.clone();
        change(&mut changed, &mut cells);
        if changed == *table {
            if selected.is_some_and(|selected| selected != cells) {
                self.state.borrow_mut().cells = Some(cells);
                self.show_cells();
                self.selection_changed();
            }
            return;
        }
        let clamp = |(r, c): (u32, u32)| {
            (
                r.min(changed.rows().saturating_sub(1)),
                c.min(changed.cols().saturating_sub(1)),
            )
        };
        cells.anchor = clamp(cells.anchor);
        cells.focus = clamp(cells.focus);
        let (w, h) = self.table_size(&changed);
        let reshaped = (changed.rows(), changed.cols()) != (table.rows(), table.cols());
        let arranged = (arranged != *table).then(|| Arc::new(arranged));
        let changed = Arc::new(changed);
        let aside = crate::preferences::get().move_objects_aside;
        self.arrange_objects(name, move |edit, _| {
            let Some(mut object) = edit.document().objects().get(id).cloned() else {
                return Ok(None);
            };
            let old = object.frame;
            if let Some(arranged) = arranged {
                let mut object = object.clone();
                object.kind = ObjectKind::Table(arranged);
                edit.untracked(|edit| edit.replace_object(object))?;
            }
            object.kind = ObjectKind::Table(changed);
            object.frame.width = desk_model::Length::from_pt(w);
            object.frame.height = desk_model::Length::from_pt(h);
            if tracked {
                edit.replace_object(object)?;
            } else {
                edit.untracked(|edit| edit.replace_object(object))?;
            }
            if aside {
                edit.move_aside(id, old)?;
            }
            Ok(None)
        });
        // The other places would be on other cells.
        if reshaped {
            self.state.borrow_mut().more_cells = None;
        }
        // A table selected as an object stays so.
        if selected.is_some() {
            self.state.borrow_mut().cells = Some(cells);
            self.show_cells();
            self.selection_changed();
        }
    }

    /// Changes the selected chart as one step of the history.
    pub fn change_chart(&self, name: &str, change: impl FnOnce(&mut Chart)) {
        let Some(chart) = self.selected_chart() else {
            return;
        };
        if self.selection_locked() {
            return;
        }
        let mut changed = (*chart).clone();
        change(&mut changed);
        if changed == *chart {
            return;
        }
        let id = self.selected_objects()[0];
        let changed = Arc::new(changed);
        self.arrange_objects(name, move |edit, _| {
            let Some(mut object) = edit.document().objects().get(id).cloned() else {
                return Ok(None);
            };
            object.kind = ObjectKind::Chart(changed);
            edit.replace_object(object)?;
            Ok(None)
        });
    }

    /// Makes each chart selected one of a type, as one step, also among other
    /// objects (PS-2791).
    pub(crate) fn give_chart_type(&self, of: ChartType) {
        let mut changed = Vec::new();
        for id in self.selected_objects() {
            let mut object = self.object_by_id(id);
            let Some(chart) = self.chart_of(id).filter(|_| !object.locked) else {
                continue;
            };
            let mut own = (*chart).clone();
            of.give(&mut own);
            if own != *chart {
                object.kind = ObjectKind::Chart(Arc::new(own));
                changed.push(object);
            }
        }
        if changed.is_empty() {
            return;
        }
        self.arrange_objects("Chart Type", move |edit, _| {
            for object in changed {
                edit.replace_object(object)?;
            }
            Ok(None)
        });
    }

    /// Shows a data set of the selected interactive chart (W141), as its
    /// slider, its buttons or the Inspector choose it.
    pub fn show_data_set(&self, shown: usize) {
        self.change_chart("Data Set", |chart| {
            if let Some(interactive) = chart.interactive.as_mut() {
                interactive.shown = u32::try_from(shown).unwrap_or(u32::MAX);
            }
        });
    }

    /// Changes each selected cell.
    pub fn change_cells(
        &self,
        name: &str,
        mut change: impl FnMut(&mut desk_model::table::Cell<desk_model::RichText>),
    ) {
        let areas = self.areas_to_change();
        self.change_table(name, |table, _| {
            for (r, c) in areas.iter().flat_map(Area::cells) {
                change(table.cell_mut(r, c));
            }
        });
    }

    /// Sets how the selected cells write their values (TAB-28).
    pub fn set_cell_format(&self, format: Format) {
        self.change_cell_formats(|own| *own = format.clone());
    }

    /// Changes how each of the selected cells writes its value: one option
    /// of a format, in all of them.
    pub fn change_cell_formats(&self, change: impl Fn(&mut Format)) {
        let locale = self.locale();
        self.change_cells("Data Format", |cell| {
            let mut format = cell.format.clone();
            change(&mut format);
            cell.set_format(format, &locale);
        });
    }

    /// The formats that the selected cells have, each once, the first cell's
    /// first.
    pub fn cell_formats(&self) -> Vec<Format> {
        let mut formats: Vec<Format> = Vec::new();
        let Some((table, areas)) = self.table_areas(true) else {
            return formats;
        };
        for (row, col) in areas.iter().flat_map(Area::cells) {
            let format = &table.cell(row, col).format;
            if !formats.contains(format) && !table.is_covered(row, col) {
                formats.push(format.clone());
            }
        }
        formats
    }

    /// Sets the look of the selected cells.
    pub fn set_cell_style(&self, name: &str, mut change: impl FnMut(&mut CellStyle)) {
        self.change_cells(name, |cell| change(&mut cell.style));
    }

    /// Sets the room between the borders of the selected cells and their
    /// text, in thousandths of a point (NS-0427).
    pub fn set_cell_inset(&self, inset: u32) {
        let areas = self.areas_to_change();
        self.change_table("Inset", |table, _| {
            let own = Some(inset).filter(|inset| *inset != table.style.padding);
            for (row, col) in areas.iter().flat_map(Area::cells) {
                table.cell_mut(row, col).style.inset = own;
            }
        });
    }

    /// Fills the selected cells, or takes their fill away (TAB-22).
    pub fn set_cell_fill(&self, fill: Option<desk_model::Fill>) {
        let areas = self.areas_to_change();
        self.change_table("Fill", |table, _| {
            for (row, col) in areas.iter().flat_map(Area::cells) {
                table.set_cell_fill(row, col, fill.clone());
            }
        });
    }

    /// Changes some of the borders of the selected cells, or of all those of
    /// the selected table (TAB-25).
    pub fn change_cell_borders(
        &self,
        which: BorderSet,
        change: impl Fn(Option<Border>) -> Option<Border>,
    ) {
        let areas = self.areas_to_change();
        self.rearrange_table("Borders", |table, _| {
            for area in areas {
                table.change_borders(area, which, &change);
            }
        });
    }

    /// Gives some of the borders of the selected cells the lines of the look
    /// of the table again, as Default Style does (NS-0395).
    pub fn reset_cell_borders(&self, which: BorderSet) {
        let areas = self.areas_to_change();
        self.rearrange_table("Borders", |table, _| {
            for area in areas {
                table.reset_borders(area, which);
            }
        });
    }

    /// Takes away a border that all the selected cells show, or draws it
    /// (NS-1653 to NS-1656).
    pub fn toggle_cell_border(&self, which: BorderSet) {
        let Some((table, areas)) = self.table_areas(true) else {
            return;
        };
        let which = which.seen_in(&table);
        let mut borders = areas.iter().flat_map(|area| table.borders(*area, which));
        let line = (borders.any(|border| border.is_none())).then(crate::table_lines::last_border);
        self.change_cell_borders(which, |_| line);
    }

    /// Adds rows above or below the selected ones (TAB-10).
    pub fn add_rows(&self, below: bool) {
        self.leave_cell_for_change();
        let one = self.selected_cells().is_none();
        let heights = self.heights_to_keep();
        self.rearrange_table("Add Row", |table, cells| {
            let area = cells.area(table);
            // Those of a table selected whole go in its body.
            let at = match (one, below) {
                (true, true) => table.body_end(),
                (true, false) => table.header_rows(),
                (false, true) => area.row_end(),
                (false, false) => area.row,
            };
            let count = if one { 1 } else { area.rows };
            let rows = table.rows();
            let headers = table.header_rows();
            // One after the last header is a header too.
            let header = below && at == headers && !one;
            if header && headers > 0 && table.insert_rows(at, count).is_ok() {
                let _ = table.set_header_rows(headers + count);
            } else if table.insert_rows(at, count).is_ok() && !below {
                cells.anchor.0 += count;
                cells.focus.0 += count;
            }
            if let Some(mut heights) = heights.filter(|_| table.rows() > rows) {
                // The new rows are as high as the one beside them, before all
                // of them share the height that the table had.
                let total = heights.iter().map(|height| u64::from(*height)).sum();
                let beside = if below { at.saturating_sub(1) } else { at };
                let new = heights.get(beside.min(rows - 1) as usize).copied();
                let at = (at as usize).min(heights.len());
                heights.splice(at..at, vec![new.unwrap_or_default(); count as usize]);
                table.share_height(&heights, total);
            }
        });
    }

    /// Adds columns before or after the selected ones (TAB-10).
    pub fn add_cols(&self, after: bool) {
        self.leave_cell_for_change();
        let one = self.selected_cells().is_none();
        self.rearrange_table("Add Column", |table, cells| {
            let area = cells.area(table);
            let at = match (one, after) {
                (true, false) => table.header_cols(),
                (_, true) => area.col_end(),
                (false, false) => area.col,
            };
            let count = if one { 1 } else { area.cols };
            let headers = table.header_cols();
            let header = after && at == headers && !one;
            if header && headers > 0 && table.insert_cols(at, count).is_ok() {
                let _ = table.set_header_cols(headers + count);
            } else if table.insert_cols(at, count).is_ok() && !after {
                cells.anchor.1 += count;
                cells.focus.1 += count;
            }
        });
    }

    /// The rectangles of the selected cells, on their page.
    pub(super) fn cell_rects(&self) -> Option<Vec<crate::text_nav::SpanRect>> {
        let cells = self.selected_cells()?;
        let (_, areas) = self.table_areas(false)?;
        let state = self.state.borrow();
        let rects = areas.into_iter().map(|area| {
            let cells = CellSelection {
                id: cells.id,
                anchor: (area.row, area.col),
                focus: (area.row_end() - 1, area.col_end() - 1),
            };
            cells_rect(&state.layout, cells)
        });
        rects.collect()
    }

    /// Shows the selected cells.
    pub(super) fn show_cells(&self) {
        if let Some(rects) = self.cell_rects() {
            self.view.set_marks(rects, None);
            self.show_read_cells();
            self.show_reference_tabs();
        } else {
            self.show_selection();
        }
        self.describe_table_or_chart();
    }

    /// Tells the screen reader what is selected in a table or which chart
    /// is (GNM-04), or which other object, with its description (W163):
    /// the description of the page area, which changes with the cell, and
    /// an announcement of it.
    pub(super) fn describe_table_or_chart(&self) {
        let cells = self.selected_cells().zip(self.table_areas(false));
        let text = if let Some((cells, (table, areas))) = cells {
            let laid = {
                let state = self.state.borrow();
                let placed = find(&state.layout, cells.id);
                placed.and_then(|(_, placed)| placed.table.as_ref()?.values().cloned())
            };
            let values = laid.unwrap_or_else(|| self.table_values(&table));
            let (r, c) = cells.focus;
            let name = cell_name(r, c);
            let format = &table.cell(r, c).format;
            let mut shown = super::cell_controls::spoken(format, values.get(r, c))
                .unwrap_or_else(|| table.shown(&values, r, c, &self.locale()).text);
            if let Some(message) = self.message_of(cells.id, cells.focus) {
                shown = format!("{shown}. {message}");
            }
            let cells: u32 = areas.iter().map(|area| area.rows * area.cols).sum();
            if cells > 1 {
                format!(
                    "{}, {name}: {shown} ({})",
                    table.name,
                    crate::i18n::tr("%d cells selected").replace("%d", &cells.to_string())
                )
            } else {
                format!("{}, {name}: {shown}", table.name)
            }
        } else if let Some(&first) = self.selected_objects().first() {
            // An object: what it is and what it shows (W163).
            // The objects selected are those of the story being edited.
            let count = self.selected_objects().len();
            let spoken = {
                let state = self.state.borrow();
                crate::access::spoken_object(state.editor.document(), first)
            };
            if count > 1 {
                format!(
                    "{spoken} ({})",
                    crate::i18n::tr("%d objects selected").replace("%d", &count.to_string())
                )
            } else {
                spoken
            }
        } else {
            String::new()
        };
        {
            let mut state = self.state.borrow_mut();
            state.described = state.objects.clone();
        }
        let area = self.view.area();
        if text.is_empty() {
            area.reset_property(gtk::AccessibleProperty::Description);
        } else {
            area.update_property(&[gtk::accessible::Property::Description(&text)]);
            super::say(area, &text);
        }
    }

    /// Answers a press on a table or a chart: on a selected table, it
    /// selects the cell under it, and with Shift the cells up to it; a
    /// double click edits the cell, or the data of a chart. Whether it
    /// took the press.
    pub(super) fn press_table(
        &self,
        id: NodeId,
        page: usize,
        x: f32,
        y: f32,
        presses: i32,
        (shift, control): (bool, bool),
    ) -> bool {
        let (selected, cell, chart, link) = {
            let state = self.state.borrow();
            let Some((p, placed)) = find(&state.layout, id) else {
                return false;
            };
            // A locked table or chart is only selected as an object.
            if p != page || placed.object.locked {
                return false;
            }
            let selected = state.objects == [id];
            // In its frame: one inside a group may be turned with it.
            let (cx, cy) = placed.to_frame(x, y);
            let cells = placed.table.as_ref().filter(|_| shows_cells(&placed));
            let cell = cells.and_then(|t| t.cell_at(cx, cy));
            // The data set that a press on the slider or the buttons of
            // an interactive chart shows (W141).
            let controls = placed.chart.as_ref().and_then(|c| c.drawing.controls);
            let data_set = controls.and_then(|c| c.press(cx, cy));
            // A press on the slider starts a drag of its knob (B-084).
            let sliding = controls.is_some_and(|c| c.on_slider(cx, cy));
            (
                selected,
                cell,
                matches!(placed.object.kind, ObjectKind::Chart(_)).then_some((data_set, sliding)),
                cell.and_then(|_| super::cell_links::link_at(&placed, cx, cy)),
            )
        };
        if let Some(cell) = cell.filter(|_| selected)
            && self.picks_cell(cell)
        {
            return true;
        }
        if let Some((data_set, sliding)) = chart {
            // A single press without Shift; others select and edit as
            // on any chart.
            if let Some(shown) = data_set.filter(|_| presses == 1 && !shift) {
                self.select_objects(vec![id]);
                if !(sliding && self.start_slider_drag(id, page, shown)) {
                    self.show_data_set(shown);
                }
                return true;
            }
            if !shift && self.press_chart_part(id, (x, y), presses, control) {
                return true;
            }
            if presses > 1 {
                self.select_objects(vec![id]);
                let _ = self
                    .view
                    .area()
                    .activate_action("win.edit-chart-data", None);
                return true;
            }
            return false;
        }
        let Some(cell) = cell else {
            return false;
        };
        // The mark of an error or of a warning shows its message (T109).
        if !shift && !control && presses == 1 && self.press_message(id, page, x, y) {
            return true;
        }
        // A checkbox and stars take a press at once.
        if !shift && !control && self.press_control(id, page, x, y) {
            return true;
        }
        // A click on a link follows it, unless the links of the document
        // are inactive, and selects its cell (T093, D-030).
        let inactive = self.document().text_settings().links_inactive;
        let link = link.filter(|_| presses == 1 && !shift && !control && !inactive);
        // With Ctrl, a cell joins those selected in its table, or leaves them.
        if control
            && !shift
            && presses == 1
            && selected
            && self.shown_cells().is_some_and(|cells| cells.id == id)
            && let Some(table) = self.table_of(id)
        {
            self.close_cell_editor(true);
            self.toggle_cells(id, table.span(cell.0, cell.1));
            let added = self
                .selected_cells()
                .is_some_and(|cells| cells.focus == cell);
            self.state.borrow_mut().cell_sweep = added.then_some(id);
            return true;
        }
        // A press inside the selected cells may start dragging them
        // (TAB-26); without a drag, it selects the cell on release.
        if link.is_none()
            && selected
            && presses == 1
            && !shift
            && !self.cells_scattered()
            && let Some(cells) = self.selected_cells().filter(|c| c.id == id)
            && let Some((table, _)) = self.table_selection()
            && cells.area(&table).contains(cell.0, cell.1)
        {
            self.close_cell_editor(true);
            self.start_cell_drag(id, cells.area(&table), cell);
            return true;
        }
        // On a sheet the first press selects the cell (T058).
        if !selected && presses < 2 && !self.is_spreadsheet() {
            self.close_cell_editor(true);
            self.state.borrow_mut().cells = None;
            return false;
        }
        self.close_cell_editor(true);
        let mut cells = self
            .selected_cells()
            .filter(|c| c.id == id)
            .unwrap_or(CellSelection {
                id,
                anchor: cell,
                focus: cell,
            });
        if shift {
            cells.focus = cell;
        } else {
            cells.anchor = cell;
            cells.focus = cell;
        }
        self.state.borrow_mut().objects = vec![id];
        if shift {
            self.extend_cells(cells);
        } else {
            self.mark_cells(cells);
        }
        self.show_objects();
        self.show_cells();
        if presses > 1 {
            self.edit_cell(None);
            // The cursor goes where the press was in the text.
            if self.types_in_cell()
                && let Some((ax, ay)) = self.view.to_area(page, x.into(), y.into())
                && let Some(spot) = self.spot_at(ax, ay)
            {
                self.select(super::Selection::cursor(spot));
            }
        }
        if let Some(link) = link {
            self.open_link(&link);
        } else if presses == 1 {
            self.state.borrow_mut().cell_sweep = Some(id);
        }
        true
    }

    /// Answers a key while cells are selected. Whether it took it.
    pub(super) fn table_key(&self, key: gdk::Key, modifiers: gdk::ModifierType) -> bool {
        let Some(cells) = self.selected_cells() else {
            return false;
        };
        let shift = modifiers.contains(gdk::ModifierType::SHIFT_MASK);
        let control = modifiers.contains(gdk::ModifierType::CONTROL_MASK);
        if modifiers.contains(gdk::ModifierType::ALT_MASK) {
            return false;
        }
        // From right to left, Left goes to the next column (W139).
        let rtl = self
            .table_selection()
            .is_some_and(|(table, _)| table.options.right_to_left);
        let (left, right) = if rtl {
            (Step::Right, Step::Left)
        } else {
            (Step::Left, Step::Right)
        };
        if control {
            // To the first or the last value, as the spreadsheets of GNOME
            // do with Ctrl and an arrow.
            let step = match key {
                gdk::Key::Up | gdk::Key::KP_Up => Step::Up,
                gdk::Key::Down | gdk::Key::KP_Down => Step::Down,
                gdk::Key::Left | gdk::Key::KP_Left => left,
                gdk::Key::Right | gdk::Key::KP_Right => right,
                // The table of the cells, as Escape does (NS-0053).
                gdk::Key::Return | gdk::Key::KP_Enter if !shift => {
                    self.select_objects(self.selected_objects());
                    return true;
                }
                _ => return false,
            };
            self.select_end(step, shift);
            return true;
        }
        let step = match key {
            gdk::Key::Up | gdk::Key::KP_Up => Step::Up,
            gdk::Key::Down | gdk::Key::KP_Down => Step::Down,
            gdk::Key::Left | gdk::Key::KP_Left => left,
            gdk::Key::Right | gdk::Key::KP_Right => right,
            gdk::Key::Tab | gdk::Key::KP_Tab => Step::Next,
            gdk::Key::ISO_Left_Tab => Step::Previous,
            gdk::Key::Return | gdk::Key::KP_Enter => {
                if shift {
                    Step::Up
                } else if self.return_moves() {
                    Step::Below
                } else {
                    self.edit_cell(None);
                    return true;
                }
            }
            // As the spreadsheets of GNOME, where iWork has Option+Return.
            gdk::Key::F2 if !shift => {
                self.edit_cell(None);
                return true;
            }
            gdk::Key::Escape => {
                // Back to the table as an object.
                self.select_objects(self.selected_objects());
                return true;
            }
            gdk::Key::Delete | gdk::Key::BackSpace | gdk::Key::KP_Delete => {
                self.clear_cells(false);
                return true;
            }
            _ => return false,
        };
        // Shift makes a range with the arrows, and turns Return back.
        let returned = matches!(key, gdk::Key::Return | gdk::Key::KP_Enter);
        let extend =
            shift && !returned && matches!(step, Step::Up | Step::Down | Step::Left | Step::Right);
        self.move_cells(cells, step, extend);
        true
    }

    /// Whether Return goes to the next cell in the table selected.
    fn return_moves(&self) -> bool {
        let table = self.table_selection();
        table.is_some_and(|(table, _)| table.return_moves(self.is_spreadsheet()))
    }

    /// Forgets where Tab started when another cell is selected or edited.
    pub(super) fn forget_tabs(&self) {
        let at = self.shown_cells().map(|cells| (cells.id, cells.focus));
        let mut state = self.state.borrow_mut();
        state.tabbed = state.tabbed.filter(|tabbed| Some(tabbed.at) == at);
    }

    /// Moves the selected cell, or extends the selection, by the rules of
    /// [`Table::step`] (TAB-08), adding a row or a column where they say so.
    /// Return after Tab goes back to the column where Tab started, as in
    /// Numbers (T074-keys-of-cells AC-5).
    pub(super) fn move_cells(&self, cells: CellSelection, step: Step, extend: bool) {
        let Some((table, _)) = self.table_selection() else {
            return;
        };
        let on_sheet = self.is_spreadsheet();
        let step = match step {
            Step::Below if !table.return_moves(on_sheet) => Step::Down,
            step => step,
        };
        let cols = table.cols();
        let tabbed = self.state.borrow().tabbed;
        let start = match tabbed {
            Some(tabbed) if tabbed.at == (cells.id, cells.focus) => tabbed.start.min(cols - 1),
            _ => cells.focus.1,
        };
        let from = match step {
            Step::Below => {
                let span = table.span(cells.focus.0, cells.focus.1);
                (span.row_end() - 1, start)
            }
            _ => cells.focus,
        };
        self.step_cells(&table, cells, step, from, extend);
        if matches!(step, Step::Next | Step::Previous)
            && let Some(cells) = self.selected_cells()
        {
            let at = (cells.id, cells.focus);
            self.state.borrow_mut().tabbed = Some(Tabbed { at, start });
        }
    }

    fn step_cells(
        &self,
        table: &Table,
        cells: CellSelection,
        step: Step,
        from: (u32, u32),
        extend: bool,
    ) {
        let cols = table.cols();
        let at = match table.step(from, step, self.is_spreadsheet()) {
            Landing::Cell(r, c) => (r, c),
            Landing::AddRow => {
                let col = if step == Step::Below { from.1 } else { 0 };
                // A new row of the body, before the footer if there is one.
                self.rearrange_table("Add Row", |table, cells| {
                    let at = table.body_end();
                    if table.insert_rows(at, 1).is_ok() {
                        cells.anchor = (at, col);
                        cells.focus = (at, col);
                    }
                });
                return;
            }
            Landing::AddColumn => {
                let r = cells.focus.0;
                self.rearrange_table("Add Column", |table, cells| {
                    if table.insert_cols(cols, 1).is_ok() {
                        cells.anchor = (r, cols);
                        cells.focus = (r, cols);
                    }
                });
                return;
            }
        };
        let moved = CellSelection {
            id: cells.id,
            anchor: if extend { cells.anchor } else { at },
            focus: at,
        };
        if extend {
            self.extend_cells(moved);
            self.show_in_sight(cells.id, Some(at));
        } else {
            self.put_cells(moved);
        }
    }

    /// Selects cells and shows the one in focus.
    pub(super) fn put_cells(&self, cells: CellSelection) {
        self.show_in_sight(cells.id, Some(cells.focus));
        self.mark_cells(cells);
    }

    /// Scrolls to an object, or to a cell of a table, if it is out of
    /// sight.
    pub fn show_in_sight(&self, id: NodeId, cell: Option<(u32, u32)>) {
        let found = {
            let state = self.state.borrow();
            find(&state.layout, id).map(|(page, placed)| {
                let whole = (0.0, 0.0, placed.width, placed.height);
                let (x, y, w, h) = cell
                    .and_then(|(r, c)| placed.table.as_ref()?.cell_rect(r, c))
                    .unwrap_or(whole);
                let (x, y) = (f64::from(placed.x + x), f64::from(placed.y + y));
                (page, (x, y, x + f64::from(w), y + f64::from(h)))
            })
        };
        if let Some((page, bounds)) = found {
            self.view.scroll_to_box(page, bounds);
        }
    }

    /// Answers text typed while cells are selected: it replaces what the
    /// focused cell holds. Whether it took it.
    pub(super) fn type_in_cell(&self, text: &str) -> bool {
        if self.selected_cells().is_none() {
            return false;
        }
        if self.type_on_control(text) {
            return true;
        }
        self.edit_cell(Some(text));
        true
    }

    /// Leaves the cell being edited, in its text or in the editor of its
    /// formula, keeping what was typed or not.
    pub(crate) fn close_cell_editor(&self, keep: bool) {
        if self.types_in_cell() {
            if !keep {
                self.restore_cell();
            }
            self.leave_story(None);
            self.describe_table_or_chart();
        } else if keep {
            self.finish_formula();
        } else {
            self.drop_formula();
        }
    }

    /// The text of the selected cells as they show, by tabs and lines,
    /// as Copy puts it for other programs; none when no cells are
    /// selected.
    pub fn cells_text(&self) -> Option<String> {
        let (table, areas) = self.table_areas(false)?;
        self.selected_cells()?;
        let values = self.table_values(&table);
        Some(table.areas_text(&areas, &values, &self.locale()))
    }

    /// Pastes text of tabs and lines into the cells from the first one selected,
    /// as iWork does with cells copied from a spreadsheet (IOP-19).
    pub fn paste_in_cells(&self, text: &str) -> bool {
        let first = |area: &Area| (area.row, area.col);
        let areas = self
            .table_areas(false)
            .filter(|_| self.selected_cells().is_some());
        let Some(at) = areas.and_then(|(_, areas)| areas.first().map(first)) else {
            return false;
        };
        let locale = self.locale();
        // The formulas among the cells are as a person writes them (T106).
        let read = |cell: &str| match cell.trim_start().starts_with('=') {
            true => self.writing().read(cell),
            false => cell.to_owned(),
        };
        let text: String = text.split_inclusive(['\t', '\n']).map(read).collect();
        let grow = text.clone();
        self.edit_table(
            "Paste",
            Some(move |table: &mut Table| {
                table.grow_for_text(at, &grow);
            }),
            |table, sel| {
                let area = table.paste_text(at, &text, &locale);
                sel.anchor = (area.row, area.col);
                sel.focus = (area.row_end() - 1, area.col_end() - 1);
            },
        );
        true
    }
}

/// The table that Insert Table makes, as Pages 15.4 makes it (B-097):
/// five rows of 22.73 points and four columns as wide as the text, `room`
/// in points, between them, one header row and no header column.
pub(super) fn new_table(room: f64, (rows, cols): (u32, u32), headers: u32) -> Table {
    let mut table = Table::new(rows, cols);
    // Every caller asks for no more headers than fit, so neither fails.
    let _ = table.set_header_cols(0);
    let _ = table.set_header_rows(headers);
    // Thousandths of a point; too narrow, the widths of Table.
    let width = (room / f64::from(cols) * 1000.0).floor();
    for col in 0..cols {
        if width.is_finite() && (18_000.0..=1_000_000.0).contains(&width) {
            table.set_width(col, width as u32);
        }
    }
    for row in 0..rows {
        table.set_height(row, 22_730);
    }
    table
}

#[cfg(test)]
mod tests {
    use super::*;

    /// B-307: the file of a spreadsheet says the least height of a row, and
    /// the table that opens is as tall as its text makes it.
    #[test]
    fn b307_a_table_opens_as_tall_as_its_text() {
        crate::with_gtk(|| {
            let mut editor = desk_model::Editor::new(Document::new_spreadsheet("Sheet", "Table"));
            let sum = |object: &Object| object.frame.height.to_pt();
            let (id, before) = editor
                .edit("Text", |edit| {
                    let mut object = edit.document().objects().iter().last().cloned().unwrap();
                    let ObjectKind::Table(table) = &mut object.kind else {
                        unreachable!()
                    };
                    let text = desk_model::table::Content::Text("word ".repeat(40).as_str().into());
                    Arc::make_mut(table).set_content(2, 1, text);
                    let was = (object.id, sum(&object));
                    edit.replace_object(object).map(|()| was)
                })
                .unwrap();
            for locked in [false, true] {
                editor.set_locked(locked);
                let view = crate::DocumentView::new();
                let opened = TextEditor::new(&view, editor.document().clone());
                let document = opened.document();
                let state = opened.state.borrow();
                let (_, placed) = find(&state.layout, id).unwrap();
                let laid = f64::from(placed.table.as_ref().unwrap().height());
                let height = sum(document.objects().get(id).unwrap());
                assert!(height > before + 20.0 && (height - laid).abs() < 0.01);
                assert_eq!(document.is_locked(), locked);
            }
        });
    }

    #[test]
    fn b097_a_new_table_is_as_pages_makes_it() {
        let table = new_table(481.5, (5, 4), 1);
        assert_eq!((table.rows(), table.cols()), (5, 4));
        assert_eq!((table.header_rows(), table.header_cols()), (1, 0));
        assert!((0..4).all(|c| table.width(c) == 120_375));
        assert!((0..5).all(|r| table.height(r) == 22_730));
        // A column too narrow for its text keeps the width of Table.
        assert_eq!(new_table(10.0, (5, 4), 1).width(0), 72_000);
    }

    #[test]
    fn b168_ac9_the_rules_read_the_cells_selected() {
        // Merge Cells and Autofill read the area of the cells selected,
        // whether it takes a whole column, and whether it holds something
        // (D-088).
        crate::with_gtk(|| {
            let editor = TextEditor::new(
                &crate::view::DocumentView::new(),
                desk_model::Document::new_word_processing(),
            );
            editor.insert_table();
            let read = |editor: &TextEditor| {
                let mut state = crate::commands::State::default();
                editor.selected_cell_state(&mut state);
                let whole = state.every_row || state.every_column;
                (state.rows, state.columns, whole, state.fill_down)
            };
            let first = read(&editor);
            // From the header row, down to the last row.
            assert!(editor.table_key(gdk::Key::Up, gdk::ModifierType::empty()));
            let shift = gdk::ModifierType::SHIFT_MASK;
            assert!(editor.table_key(gdk::Key::Down, shift));
            let two = read(&editor);
            for _ in 0..3 {
                editor.table_key(gdk::Key::Down, shift);
            }
            let column = read(&editor);
            assert_eq!(
                (first, two, column),
                (
                    (1, 1, false, false),
                    (2, 1, false, false),
                    (5, 1, true, false)
                )
            );
            // A merged cell that takes a whole row keeps Merge Cells on,
            // which then unmerges it (review of #484).
            let editor = TextEditor::new(
                &crate::view::DocumentView::new(),
                desk_model::Document::new_word_processing(),
            );
            editor.insert_table();
            for _ in 0..3 {
                editor.table_key(gdk::Key::Right, shift);
            }
            assert_eq!(read(&editor), (1, 4, true, false));
            editor.merge_cells();
            let mut state = crate::commands::State::default();
            editor.selected_cell_state(&mut state);
            assert!(crate::commands::When::Merge.holds(&state), "{state:?}");
            // Autofill Down copies the first row of the cells, so it is on
            // when that row holds something, and off when only a row below
            // does, which it would empty (review of #484).
            let fill_down = |up: bool| {
                let editor = TextEditor::new(
                    &crate::view::DocumentView::new(),
                    desk_model::Document::new_word_processing(),
                );
                editor.insert_table();
                assert!(editor.paste_in_cells("5"));
                if up {
                    editor.table_key(gdk::Key::Up, gdk::ModifierType::empty());
                }
                editor.table_key(gdk::Key::Down, shift);
                let mut state = crate::commands::State::default();
                editor.selected_cell_state(&mut state);
                crate::commands::When::FillDown.holds(&state)
            };
            assert_eq!((fill_down(false), fill_down(true)), (true, false));
            // Autofill Right copies the first column of the cells in the
            // same way (review of #484).
            let fill_right = |away: bool| {
                let editor = TextEditor::new(
                    &crate::view::DocumentView::new(),
                    desk_model::Document::new_word_processing(),
                );
                editor.insert_table();
                assert!(editor.paste_in_cells("5"));
                if away {
                    editor.table_key(gdk::Key::Right, gdk::ModifierType::empty());
                }
                editor.table_key(gdk::Key::Right, shift);
                let mut state = crate::commands::State::default();
                editor.selected_cell_state(&mut state);
                crate::commands::When::FillRight.holds(&state)
            };
            assert_eq!((fill_right(false), fill_right(true)), (true, false));
        });
    }

    #[test]
    fn w141_the_slider_of_an_interactive_chart_steps_through_its_data_sets() {
        crate::with_gtk(|| {
            let editor = TextEditor::new(
                &crate::view::DocumentView::new(),
                desk_model::Document::new_word_processing(),
            );
            let of = ChartType::from_action("column-interactive").unwrap();
            editor.insert_chart_of(of, None);
            let id = editor.selected_objects()[0];
            let shown = |editor: &TextEditor| {
                editor
                    .selected_chart()
                    .and_then(|c| c.interactive)
                    .map(|i| i.shown)
            };
            assert_eq!(shown(&editor), Some(0));
            let at =
                |editor: &TextEditor,
                 button: fn(&desk_model::chart::Controls) -> (f32, f32, f32, f32)| {
                    let state = editor.state.borrow();
                    let (page, placed) = find(&state.layout, id).unwrap();
                    let controls = placed.chart.as_ref().unwrap().drawing.controls.unwrap();
                    let r = button(&controls);
                    (page, placed.x + r.0 + r.2 / 2.0, placed.y + r.1 + r.3 / 2.0)
                };
            // The button after shows 2008, and undo takes it back.
            let (page, x, y) = at(&editor, |c| c.next);
            assert!(editor.press_table(id, page, x, y, 1, (false, false)));
            assert_eq!(shown(&editor), Some(1));
            // The end of the slider shows the last year.
            let (page, x, y) = at(&editor, |c| c.slider.unwrap());
            let slider = {
                let state = editor.state.borrow();
                let (_, placed) = find(&state.layout, id).unwrap();
                placed
                    .chart
                    .as_ref()
                    .unwrap()
                    .drawing
                    .controls
                    .unwrap()
                    .slider
                    .unwrap()
            };
            assert!(editor.press_table(id, page, x + slider.2 / 2.0, y, 1, (false, false)));
            // The press shows it on the page; the release keeps it.
            assert_eq!(shown(&editor), Some(1));
            editor.end_slider_drag();
            assert_eq!(shown(&editor), Some(3));
            editor.undo();
            assert_eq!(shown(&editor), Some(1));
            // A press elsewhere on the chart does not step.
            editor.select_objects(vec![id]);
            let (page, x, y) = at(&editor, |c| c.previous);
            assert!(!editor.press_table(id, page, x, y - 80.0, 1, (false, false)));
            assert_eq!(shown(&editor), Some(1));
            // Review of #281: with Shift, or twice, a press selects and
            // edits as on any chart.
            let (page, x, y) = at(&editor, |c| c.next);
            assert!(!editor.press_table(id, page, x, y, 1, (true, false)));
            assert_eq!(shown(&editor), Some(1));
        });
    }

    #[test]
    fn b_084_the_knob_of_the_slider_follows_a_drag_as_one_change() {
        crate::with_gtk(|| {
            let editor = TextEditor::new(
                &crate::view::DocumentView::new(),
                desk_model::Document::new_word_processing(),
            );
            let of = ChartType::from_action("column-interactive").unwrap();
            editor.insert_chart_of(of, None);
            let id = editor.selected_objects()[0];
            let shown_in_document = |editor: &TextEditor| {
                editor
                    .selected_chart()
                    .and_then(|c| c.interactive)
                    .map(|i| i.shown)
            };
            // What the page shows, as the controls drawn on it say.
            let on_page = |editor: &TextEditor| {
                let state = editor.state.borrow();
                let (_, placed) = find(&state.layout, id).unwrap();
                placed
                    .chart
                    .as_ref()
                    .unwrap()
                    .drawing
                    .controls
                    .unwrap()
                    .shown
            };
            let (page, placed_x, y, slider) = {
                let state = editor.state.borrow();
                let (page, placed) = find(&state.layout, id).unwrap();
                let controls = placed.chart.as_ref().unwrap().drawing.controls.unwrap();
                let slider = controls.slider.unwrap();
                (page, placed.x, placed.y + slider.1 + slider.3 / 2.0, slider)
            };
            let count = 4;
            // In pixels of the view, where along the slider a data set is.
            let (ox, _) = editor.view.to_area(page, 0.0, 0.0).unwrap();
            let pixel = |shown: usize| {
                let px = placed_x + slider.0 + slider.2 * shown as f32 / (count - 1) as f32;
                ox + f64::from(px) * editor.view.scale()
            };
            assert!(editor.press_table(id, page, placed_x + slider.0, y, 1, (false, false)));
            assert_eq!(on_page(&editor), 0);
            // The knob goes through the data sets, on the page alone.
            assert!(editor.drag_slider(pixel(2), 0.0));
            assert_eq!(on_page(&editor), 2);
            assert!(editor.drag_slider(pixel(3) + 500.0, 0.0));
            assert_eq!(on_page(&editor), 3);
            assert_eq!(shown_in_document(&editor), Some(0));
            // The release keeps the last, as one change.
            editor.end_slider_drag();
            assert_eq!(shown_in_document(&editor), Some(3));
            assert_eq!(on_page(&editor), 3);
            editor.undo();
            assert_eq!(shown_in_document(&editor), Some(0));
            // Dragged back to where it was, nothing changes.
            assert!(editor.press_table(id, page, placed_x + slider.0, y, 1, (false, false)));
            assert!(editor.drag_slider(pixel(2), 0.0));
            assert!(editor.drag_slider(pixel(0), 0.0));
            editor.end_slider_drag();
            assert_eq!(shown_in_document(&editor), Some(0));
            assert_eq!(on_page(&editor), 0);
            assert!(!editor.drag_slider(pixel(2), 0.0));
        });
    }

    /// T147, S076 (B-169 AC-28, AC-29): with a cell selected, a special
    /// character and a field are typed in it, and not in a text out of
    /// sight; a cell has no page.
    #[test]
    fn t147_a_field_and_a_special_character_go_in_the_cell_selected() {
        crate::with_gtk(|| {
            use crate::editing::FieldKind;
            for document in [
                desk_model::Document::new_spreadsheet("Sheet", "Table"),
                desk_model::Document::new_word_processing(),
            ] {
                let view = crate::view::DocumentView::new();
                let window = gtk::Window::builder().child(view.widget()).build();
                let editor = TextEditor::new(&view, document);
                window.present();
                if !editor.is_spreadsheet() {
                    editor.insert_table();
                }
                let id = editor.document().objects().iter().next().unwrap().id;
                editor.set_file_name("Plan.ods");
                let texts = || -> Vec<String> {
                    let document = editor.document();
                    document.body().iter().map(|p| p.text()).collect()
                };
                let typed = |row, insert: &dyn Fn()| {
                    editor.select_cell(id, (row, 1));
                    let body = texts();
                    insert();
                    editor.close_cell_editor(true);
                    assert_eq!(texts(), body);
                    editor.select_cell(id, (row, 1));
                    let (table, _) = editor.table_selection().unwrap();
                    table.source_text(row, 1, &editor.locale())
                };
                let field = |kind| editor.insert_field(editor.new_field(kind));
                assert_eq!(typed(1, &|| editor.type_text("é")), "é");
                assert_eq!(typed(2, &|| field(FieldKind::FileName)), "Plan.ods");
                assert_ne!(typed(3, &|| field(FieldKind::Date)), "");
                // T146: the nonbreaking space of the keyboard, in the text
                // of the cell (NS-1495).
                let held = gdk::ModifierType::CONTROL_MASK | gdk::ModifierType::SHIFT_MASK;
                let space = || {
                    assert!(editor.handle_key(gdk::Key::space, held));
                    editor.type_text("km");
                };
                assert_eq!(typed(4, &space), "\u{a0}km");
                window.destroy();
            }
        });
    }

    /// T093 (B-169 AC-16): typing in a cell that links, and an address typed.
    #[test]
    fn t093_the_link_of_a_cell_goes_with_its_text() {
        crate::with_gtk(|| {
            let view = crate::view::DocumentView::new();
            let window = gtk::Window::builder().child(view.widget()).build();
            let editor = TextEditor::new(
                &view,
                desk_model::Document::new_spreadsheet("Sheet", "Table"),
            );
            window.present();
            let id = editor.document().objects().iter().next().unwrap().id;
            let link = || editor.link_here().map(|l| l.to_string());
            let typed = |over: Option<&str>, text: &str| {
                editor.select_cell(id, (1, 1));
                editor.edit_cell(over);
                editor.select_all();
                editor.replace_selection("Typing", text);
                editor.close_cell_editor(true);
                assert!(editor.selected_cells().is_some());
            };
            typed(Some(""), "www.a.org");
            assert_eq!(link().as_deref(), Some("https://www.a.org"));
            // Editing the text keeps the link, and typing over it does not.
            editor.edit_cell(None);
            editor.move_to(crate::text_nav::Spot::new(0, 4), false, false);
            editor.type_text("site.");
            editor.close_cell_editor(true);
            assert_eq!(link().as_deref(), Some("https://www.a.org"));
            typed(Some("N"), "Notes on a.org");
            assert_eq!(link(), None);
            window.destroy();
        });
    }
}

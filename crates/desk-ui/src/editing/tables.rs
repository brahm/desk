// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Tables and charts on the pages (TAB-01 to TAB-32, GRF-01 to GRF-20):
//! inserting them, selecting cells of a table, typing in them and
//! changing them as one step of the history each.
//!
//! A click on a selected table selects the cell under it, and a double
//! click edits it, as in iWork. With cells selected, the arrows move
//! between them, Shift extends the selection, Tab and Return go to the
//! next cell, and typing replaces what the cell holds. The text of a cell
//! is edited in a field laid over it, which shows the formula of a cell
//! that has one and suggests the values of its column.

use std::sync::Arc;

use desk_model::chart::{Chart, ChartKind};
use desk_model::table::{Area, BorderSet, CellRef, FillDirection, Format, Landing, Locale, Step};
use desk_model::{CellStyle, Document, NodeId, Object, ObjectKind, Table, Wrap};
use gtk::prelude::*;
use gtk::{gdk, glib};

use super::TextEditor;
use super::keyboard::{NONBREAKING_SPACE, is_nonbreaking_space};
use super::objects::find;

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
// shortcut: not those of a table in a turned group, whose field and frame would show upright over it, until iWork is read on it (D-172).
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

/// The field that edits the text of a cell, over it.
pub(crate) struct CellEditor {
    popover: gtk::Popover,
    entry: gtk::Entry,
    /// The cell being edited.
    cell: Option<(NodeId, u32, u32)>,
    /// Set while the field's text is being set, so that it suggests
    /// nothing then.
    filling: bool,
    /// The text of the field when it last changed, to find what was typed.
    last: String,
    /// The link of the text being edited, which goes with it; none when the
    /// cell is typed over.
    link: Option<Arc<str>>,
}

/// The one character typed into `old` to make `new`, and where.
fn typed_char(old: &str, new: &str) -> Option<(usize, char)> {
    let at = old
        .char_indices()
        .zip(new.chars())
        .find(|((_, a), b)| a != b)
        .map_or(old.len(), |((i, _), _)| i);
    let c = new.get(at..)?.chars().next()?;
    (new.len() == old.len() + c.len_utf8() && new[at + c.len_utf8()..] == old[at..])
        .then_some((at, c))
}

/// What the text before the cursor of a cell becomes when `typed` is
/// typed after it, with the corrections of the preferences that all the
/// apps share (TXT-06, TXT-07, W064): smart quotes and dashes, the table of
/// replacements, capitals, fractions. A formula is left as typed, and so
/// is a correction that raises text, which a cell cannot show.
pub(crate) fn correct_in_cell(
    before: &str,
    typed: char,
    preferences: &crate::preferences::Preferences,
) -> Option<String> {
    if before.starts_with('=') {
        return None;
    }
    if matches!(typed, '"' | '\'') && preferences.smart_quotes {
        let mut out = before.to_owned();
        out.push_str(&preferences.quotes.smart_quote(before, typed));
        return Some(out);
    }
    if preferences.smart_dashes && desk_model::smart_dash(before, typed) {
        let mut out = before[..before.len() - 1].to_owned();
        out.push('\u{2014}');
        return Some(out);
    }
    if !desk_model::ends_word(typed) {
        return None;
    }
    let correction = preferences.autocorrect.correct(before)?;
    if correction.superscript.is_some() {
        return None;
    }
    let mut out = before.to_owned();
    out.replace_range(correction.range, &correction.text);
    out.push(typed);
    Some(out)
}

/// Where a cell goes when all that was typed in it is an email or web
/// address, or a phone number, which becomes a link as in the text (TXT-07,
/// NS-0663).
fn typed_link(text: &str) -> Option<Arc<str>> {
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
fn size_in(document: &Document, table: &Table) -> (f64, f64) {
    let (w, h) = crate::with_text_system(|system| desk_layout::table_size(document, table, system));
    (f64::from(w), f64::from(h))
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
        let Some(cells) = self.selected_cells() else {
            return;
        };
        let state = self.state.borrow();
        let Some(ObjectKind::Table(table)) = state
            .editor
            .document()
            .objects()
            .get(cells.id)
            .map(|o| &o.kind)
        else {
            return;
        };
        let area = cells.area(table);
        into.rows = area.rows;
        into.columns = area.cols;
        into.whole = area.rows == table.rows() || area.cols == table.cols();
        into.merged = table.merge_at(area.row, area.col) == Some(area);
        let holds = |row, col| {
            !matches!(
                table.cell(row, col).content,
                desk_model::table::Content::Empty
            )
        };
        into.cell_text = area.cells().any(|(row, col)| {
            matches!(
                table.cell(row, col).content,
                desk_model::table::Content::Text(_)
            )
        });
        into.fill_down = (area.col..area.col_end()).any(|col| holds(area.row, col));
        into.fill_right = (area.row..area.row_end()).any(|row| holds(row, area.col));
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

    /// The selected chart.
    pub fn selected_chart(&self) -> Option<Arc<Chart>> {
        let state = self.state.borrow();
        let [id] = state.objects[..] else {
            return None;
        };
        match &state.editor.document().objects().get(id)?.kind {
            ObjectKind::Chart(chart) => Some(chart.clone()),
            _ => None,
        }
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
        self.insert_table_of(None);
    }

    /// Puts a new table in the look of a table style, as a click on the
    /// style in the popover of the Table button does (PXV-14), or in the
    /// look of new tables.
    pub fn insert_table_of(&self, style: Option<desk_model::StyleId>) {
        if self.insert_table_on_sheet(style) {
            return;
        }
        let setup = self.state.borrow().layout.setup;
        let mut room = setup.width.to_pt() - setup.margin_left.to_pt() - setup.margin_right.to_pt();
        // As wide as the first column of the text, when it has more.
        let columns = setup.layout.columns;
        if columns.count > 1 {
            room *= f64::from(columns.widths[0]) / 1_000_000.0;
        }
        let mut table = new_table(room);
        if let Some(entry) = style.and_then(|s| self.document().table_styles().get(s).cloned()) {
            entry.look.apply_to(&mut table);
        }
        self.add_table(table, None, (1, 0), "Insert Table", |_| Ok(()));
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
        self.insert_chart_of(kind, None);
    }

    /// Puts a new chart of a kind in the look of a chart style, as a click
    /// on the style in the popover of the Chart button does (W080), or in
    /// the look of new charts.
    pub fn insert_chart_of(&self, kind: ChartKind, style: Option<usize>) {
        let mut chart = Chart::new(kind);
        if let Some(style) = style.and_then(|s| self.document().chart_styles().get(s).cloned()) {
            style.apply_to(&mut chart);
        }
        self.insert_new_chart(chart);
    }

    /// Puts a new interactive chart of a kind, as Insert > Chart >
    /// Interactive does (W141): it shows its first data set.
    pub fn insert_interactive_chart(&self, kind: ChartKind) {
        let mut chart = Chart::new(kind);
        chart.interactive = Some(desk_model::chart::Interactive::default());
        self.insert_new_chart(chart);
    }

    fn insert_new_chart(&self, mut chart: Chart) {
        // The names of the sample data, in the language of the app.
        for (i, row) in chart.data.rows.iter_mut().enumerate() {
            *row = format!("{} {}", crate::i18n::tr("Region"), i + 1);
        }
        let (page, frame) =
            self.placed_frame(|(w, _)| (w.min(360.0), w.min(360.0) * 2.0 / 3.0), None);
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
            Ok(id) => self.select_new_object(selection, id),
            Err(error) => glib::g_warning!("desk", "cannot insert a chart: {error}"),
        }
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
    fn edit_table(
        &self,
        name: &str,
        arrange: Option<impl FnOnce(&mut Table)>,
        change: impl FnOnce(&mut Table, &mut CellSelection),
    ) {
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
        self.change_table(name, |table, cells| {
            for (r, c) in cells.area(table).cells() {
                change(table.cell_mut(r, c));
            }
        });
    }

    /// Sets how the selected cells write their values (TAB-28).
    pub fn set_cell_format(&self, format: Format) {
        self.change_cells("Data Format", |cell| cell.format = format.clone());
    }

    /// Sets the look of the selected cells.
    pub fn set_cell_style(&self, name: &str, mut change: impl FnMut(&mut CellStyle)) {
        self.change_cells(name, |cell| change(&mut cell.style));
    }

    /// Sets the room between the borders of the selected cells and their
    /// text, in thousandths of a point (NS-0427).
    pub fn set_cell_inset(&self, inset: u32) {
        self.change_table("Inset", |table, cells| {
            let own = Some(inset).filter(|inset| *inset != table.style.padding);
            for (row, col) in cells.area(table).cells() {
                table.cell_mut(row, col).style.inset = own;
            }
        });
    }

    /// Sets the borders of the selected cells (TAB-25).
    pub fn set_cell_borders(&self, which: BorderSet, border: Option<desk_model::table::Border>) {
        self.rearrange_table("Borders", |table, cells| {
            let area = cells.area(table);
            table.set_borders(area, which, border);
        });
    }

    /// Adds rows above or below the selected ones (TAB-10).
    pub fn add_rows(&self, below: bool) {
        self.rearrange_table("Add Row", |table, cells| {
            let area = cells.area(table);
            let at = if below { area.row_end() } else { area.row };
            if table.insert_rows(at, area.rows).is_ok() && !below {
                cells.anchor.0 += area.rows;
                cells.focus.0 += area.rows;
            }
        });
    }

    /// Adds columns before or after the selected ones (TAB-10).
    pub fn add_cols(&self, after: bool) {
        self.rearrange_table("Add Column", |table, cells| {
            let area = cells.area(table);
            let at = if after { area.col_end() } else { area.col };
            if table.insert_cols(at, area.cols).is_ok() && !after {
                cells.anchor.1 += area.cols;
                cells.focus.1 += area.cols;
            }
        });
    }

    /// Deletes the selected rows (TAB-11).
    pub fn delete_rows(&self) {
        self.rearrange_table("Delete Row", |table, cells| {
            let area = cells.area(table);
            let _ = table.delete_rows(area.row, area.rows);
        });
    }

    /// Deletes the selected columns (TAB-11).
    pub fn delete_cols(&self) {
        self.rearrange_table("Delete Column", |table, cells| {
            let area = cells.area(table);
            let _ = table.delete_cols(area.col, area.cols);
        });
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
        self.rearrange_table("Unmerge Cells", |table, cells| {
            for (r, c) in cells.area(table).cells() {
                if table
                    .merge_at(r, c)
                    .is_some_and(|m| (m.row, m.col) == (r, c))
                {
                    table.unmerge(r, c);
                }
            }
        });
    }

    /// Sorts the body rows by the column of the cell selected (TAB-15).
    pub fn sort_rows(&self, ascending: bool) {
        let locale = self.locale();
        self.rearrange_table("Sort", |table, cells| {
            let area = cells.area(table);
            let rows = (area.rows > 1).then(|| (area.row, area.row_end()));
            table.sort(
                cells.focus.1,
                ascending,
                rows,
                desk_model::table::now(),
                &locale,
            );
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
        self.change_table("Clear", |table, cells| {
            let area = cells.area(table);
            table.clear(area, all);
        });
    }

    /// Makes the selected rows or columns as high or wide as each other
    /// (TAB-13).
    pub fn distribute_cells(&self, rows: bool) {
        self.rearrange_table("Distribute", |table, cells| {
            let area = cells.area(table);
            if rows {
                let rows: Vec<u32> = (area.row..area.row_end()).collect();
                table.distribute_rows(&rows);
            } else {
                let cols: Vec<u32> = (area.col..area.col_end()).collect();
                table.distribute_cols(&cols);
            }
        });
    }

    /// The rectangles of the selected cells, on their page.
    pub(super) fn cell_rects(&self) -> Option<Vec<crate::text_nav::SpanRect>> {
        let cells = self.selected_cells()?;
        let state = self.state.borrow();
        let (page, placed) = find(&state.layout, cells.id)?;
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
        Some(vec![crate::text_nav::SpanRect {
            page,
            x0: x0 + f64::from(left),
            y0: y0 + f64::from(first.1),
            x1: x0 + f64::from(right),
            y1: y0 + f64::from(last.1 + last.3),
            turned: false,
        }])
    }

    /// Shows the selected cells.
    pub(super) fn show_cells(&self) {
        if let Some(rects) = self.cell_rects() {
            self.view.set_marks(rects, None);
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
        let cells = self.selected_cells().zip(self.table_selection());
        let text = if let Some((cells, (table, area))) = cells {
            let values = table.values(desk_model::table::now(), &self.locale());
            let (r, c) = cells.focus;
            let name = cell_name(r, c);
            let shown = table.shown(&values, r, c, &self.locale()).text;
            let cells = area.rows * area.cols;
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
        shift: bool,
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
            if presses > 1 {
                self.select_objects(vec![id]);
                self.edit_chart_data();
                return true;
            }
            return false;
        }
        let Some(cell) = cell else {
            return false;
        };
        // A click on a link follows it, unless the links of the document
        // are inactive, and selects its cell (T093, D-030).
        let inactive = self.document().text_settings().links_inactive;
        let link = link.filter(|_| presses == 1 && !shift && !inactive);
        // A press inside the selected cells may start dragging them
        // (TAB-26); without a drag, it selects the cell on release.
        if link.is_none()
            && selected
            && presses == 1
            && !shift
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
        {
            let mut state = self.state.borrow_mut();
            state.objects = vec![id];
            state.cells = Some(cells);
        }
        self.show_objects();
        self.show_cells();
        self.selection_changed();
        if presses > 1 {
            self.edit_cell(None);
        }
        if let Some(link) = link {
            self.open_link(&link);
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
        if control || modifiers.contains(gdk::ModifierType::ALT_MASK) {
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
                } else if self.is_spreadsheet() {
                    // On a sheet Return goes down, as in Numbers.
                    Step::Down
                } else {
                    // Return edits the cell; in the field it goes down.
                    self.edit_cell(None);
                    return true;
                }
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

    /// Moves the selected cell, or extends the selection, by the rules of
    /// [`Table::step`] (TAB-08), adding a row or a column when Tab leaves
    /// the last cell of a table that says so.
    fn move_cells(&self, cells: CellSelection, step: Step, extend: bool) {
        let Some((table, _)) = self.table_selection() else {
            return;
        };
        let cols = table.cols();
        let at = match table.step(cells.focus, step) {
            Landing::Cell(r, c) => (r, c),
            Landing::AddRow => {
                // A new row of the body, before the footer if there is one.
                self.rearrange_table("Add Row", |table, cells| {
                    let at = table.body_end();
                    if table.insert_rows(at, 1).is_ok() {
                        cells.anchor = (at, 0);
                        cells.focus = (at, 0);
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
        self.state.borrow_mut().cells = Some(moved);
        self.show_cells();
        self.show_in_sight(cells.id, Some(at));
        self.selection_changed();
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
        self.edit_cell(Some(text));
        true
    }

    /// Edits the focused cell in the field over it: with its text, or
    /// with `typed` in place of it.
    pub fn edit_cell(&self, typed: Option<&str>) {
        let Some(cells) = self.selected_cells() else {
            return;
        };
        // The cells of a locked document are not edited (W027).
        if self.refuse_if_locked() {
            return;
        }
        let Some((table, _)) = self.table_selection() else {
            return;
        };
        let (r, c) = cells.focus;
        let rect = {
            let state = self.state.borrow();
            find(&state.layout, cells.id).and_then(|(page, placed)| {
                let (x, y, w, h) = placed.table.as_ref()?.cell_rect(r, c)?;
                Some((page, placed.x + x, placed.y + y, w, h))
            })
        };
        let Some((page, x, y, w, h)) = rect else {
            return;
        };
        let Some((ax, ay)) = self.view.to_area(page, f64::from(x), f64::from(y)) else {
            return;
        };
        let scale = self.view.scale();
        let (text, link) = match typed {
            Some(t) => (t.to_owned(), None),
            None => (
                table.source_text(r, c, &self.locale()),
                table.cell(r, c).linked().cloned(),
            ),
        };
        self.ensure_cell_editor();
        let state = self.state.borrow();
        let Some(editor) = &state.cell_editor else {
            return;
        };
        let popover = editor.popover.clone();
        let entry = editor.entry.clone();
        drop(state);
        if let Some(e) = self.state.borrow_mut().cell_editor.as_mut() {
            e.cell = Some((cells.id, r, c));
            e.link = link;
            e.filling = true;
        }
        entry.set_text(&text);
        entry.set_width_request((f64::from(w) * scale).max(80.0) as i32);
        entry.set_height_request((f64::from(h) * scale).max(24.0) as i32);
        popover.set_pointing_to(Some(&gdk::Rectangle::new(
            ax as i32,
            ay as i32 - 1,
            (f64::from(w) * scale) as i32,
            1,
        )));
        popover.popup();
        entry.grab_focus();
        entry.set_position(-1);
        if let Some(e) = self.state.borrow_mut().cell_editor.as_mut() {
            e.filling = false;
        }
    }

    /// Makes the field that edits cells, the first time.
    fn ensure_cell_editor(&self) {
        if self.state.borrow().cell_editor.is_some() {
            return;
        }
        let entry = gtk::Entry::builder().has_frame(false).build();
        entry.add_css_class("desk-cell-editor");
        let popover = gtk::Popover::builder()
            .child(&entry)
            .has_arrow(false)
            .position(gtk::PositionType::Bottom)
            .autohide(true)
            .build();
        popover.add_css_class("desk-cell-editor");
        popover.set_parent(self.view.area());
        let child = popover.clone();
        self.view.area().connect_destroy(move |_| child.unparent());
        let weak = self.downgrade();
        entry.connect_activate(move |_| {
            if let Some(this) = weak.upgrade() {
                this.finish_cell(Some(Step::Down));
            }
        });
        let keys = gtk::EventControllerKey::new();
        keys.set_propagation_phase(gtk::PropagationPhase::Capture);
        let weak = self.downgrade();
        keys.connect_key_pressed(move |_, key, _, modifiers| {
            let Some(this) = weak.upgrade() else {
                return glib::Propagation::Proceed;
            };
            if is_nonbreaking_space(key, modifiers) {
                this.insert_in_cell(NONBREAKING_SPACE);
                return glib::Propagation::Stop;
            }
            let step = match key {
                gdk::Key::Tab | gdk::Key::KP_Tab => Step::Next,
                gdk::Key::ISO_Left_Tab => Step::Previous,
                gdk::Key::Up => Step::Up,
                gdk::Key::Down => Step::Down,
                gdk::Key::Return | gdk::Key::KP_Enter
                    if modifiers.contains(gdk::ModifierType::SHIFT_MASK) =>
                {
                    Step::Up
                }
                gdk::Key::Escape => {
                    this.close_cell_editor(false);
                    this.focus();
                    return glib::Propagation::Stop;
                }
                _ => return glib::Propagation::Proceed,
            };
            this.finish_cell(Some(step));
            glib::Propagation::Stop
        });
        entry.add_controller(keys);
        // The values of the column, as the text is typed (TAB-17), and
        // the corrections of typing (W064).
        let weak = self.downgrade();
        entry.connect_changed(move |entry| {
            let Some(this) = weak.upgrade() else { return };
            this.correct_cell(entry);
            this.suggest(entry);
        });
        let weak = self.downgrade();
        popover.connect_closed(move |_| {
            if let Some(this) = weak.upgrade() {
                // A click elsewhere keeps what was typed.
                glib::idle_add_local_once(move || this.finish_cell(None));
            }
        });
        self.state.borrow_mut().cell_editor = Some(CellEditor {
            popover,
            entry,
            cell: None,
            filling: false,
            last: String::new(),
            link: None,
        });
    }

    /// Makes the corrections of typing on the character just typed in the
    /// field, once the field has taken it.
    fn correct_cell(&self, entry: &gtk::Entry) {
        let text = entry.text().to_string();
        let (old, filling) = match self.state.borrow_mut().cell_editor.as_mut() {
            Some(e) => (std::mem::replace(&mut e.last, text.clone()), e.filling),
            None => return,
        };
        if filling {
            return;
        }
        let Some((at, typed)) = typed_char(&old, &text) else {
            return;
        };
        let Some(corrected) = correct_in_cell(&text[..at], typed, &crate::preferences::get())
        else {
            return;
        };
        let rest = text[at + typed.len_utf8()..].to_owned();
        let weak = self.downgrade();
        let entry = entry.clone();
        glib::idle_add_local_once(move || {
            let Some(this) = weak.upgrade() else { return };
            if entry.text() != text {
                return;
            }
            if let Some(e) = this.state.borrow_mut().cell_editor.as_mut() {
                e.filling = true;
            }
            entry.set_text(&format!("{corrected}{rest}"));
            entry.set_position(corrected.chars().count() as i32);
            if let Some(e) = this.state.borrow_mut().cell_editor.as_mut() {
                e.filling = false;
                e.last = entry.text().to_string();
            }
        });
    }

    /// Completes the text typed with a value of the column that starts
    /// with it, the rest selected.
    fn suggest(&self, entry: &gtk::Entry) {
        let (cell, filling) = match &self.state.borrow().cell_editor {
            Some(e) => (e.cell, e.filling),
            None => return,
        };
        let Some((_, r, c)) = cell else { return };
        if filling {
            return;
        }
        let text = entry.text().to_string();
        if text.starts_with('=') || entry.position() != text.chars().count() as i32 {
            return;
        }
        let Some((table, _)) = self.table_selection() else {
            return;
        };
        let Some(suggestion) = table.suggestion(r, c, &text) else {
            return;
        };
        if suggestion.chars().count() <= text.chars().count() {
            return;
        }
        if let Some(e) = self.state.borrow_mut().cell_editor.as_mut() {
            e.filling = true;
        }
        let start = text.chars().count() as i32;
        entry.set_text(&suggestion);
        entry.select_region(start, -1);
        if let Some(e) = self.state.borrow_mut().cell_editor.as_mut() {
            e.filling = false;
        }
    }

    /// Puts the text of the field in its cell, as one step, and moves.
    fn finish_cell(&self, step: Option<Step>) {
        let (cell, text, link, popover) = {
            let mut state = self.state.borrow_mut();
            let Some(editor) = state.cell_editor.as_mut() else {
                return;
            };
            let Some(cell) = editor.cell.take() else {
                return;
            };
            (
                cell,
                editor.entry.text().to_string(),
                editor.link.take(),
                editor.popover.clone(),
            )
        };
        popover.popdown();
        let (id, r, c) = cell;
        if self.selected_objects() != [id] {
            return;
        }
        let locale = self.locale();
        let before = self
            .table_selection()
            .map(|(t, _)| t.source_text(r, c, &locale))
            .unwrap_or_default();
        if before != text {
            self.change_table("Typing", |table, _| {
                table.type_text(r, c, &text, &locale);
                table.cell_mut(r, c).link = link.or_else(|| typed_link(&text));
            });
        }
        self.focus();
        if let (Some(step), Some(cells)) = (step, self.selected_cells()) {
            self.move_cells(cells, step, false);
        }
    }

    /// Closes the field that edits a cell, keeping what was typed or not.
    pub(super) fn close_cell_editor(&self, keep: bool) {
        if keep {
            self.finish_cell(None);
            return;
        }
        let popover = {
            let mut state = self.state.borrow_mut();
            let Some(editor) = state.cell_editor.as_mut() else {
                return;
            };
            editor.cell = None;
            editor.popover.clone()
        };
        popover.popdown();
    }

    /// Puts text at the cursor of the field that edits a cell, or in place
    /// of what is selected there, as the Function Browser does; whether a
    /// cell is being edited.
    pub fn insert_in_cell(&self, text: &str) -> bool {
        let entry = {
            let state = self.state.borrow();
            match &state.cell_editor {
                Some(e) if e.cell.is_some() => e.entry.clone(),
                _ => return false,
            }
        };
        entry.delete_selection();
        let mut at = entry.position();
        entry.insert_text(text, &mut at);
        entry.set_position(at);
        true
    }

    /// Opens the Chart Data Editor of the selected chart (GRF-02).
    pub fn edit_chart_data(&self) {
        let Some(chart) = self.selected_chart() else {
            return;
        };
        let parent = self.view.area().root().and_downcast::<gtk::Window>();
        let weak = self.downgrade();
        let locale = self.locale();
        crate::chart_data::open(
            parent.as_ref(),
            &chart,
            locale,
            move |data, series_in_rows, share_x| {
                if let Some(this) = weak.upgrade() {
                    this.change_chart("Edit Chart Data", |chart| {
                        chart.data = data;
                        chart.series_in_rows = series_in_rows;
                        chart.share_x = share_x;
                    });
                }
            },
        );
    }

    /// The text of the selected cells as they show, by tabs and lines,
    /// as Copy puts it for other programs; none when no cells are
    /// selected.
    pub fn cells_text(&self) -> Option<String> {
        let (table, area) = self.table_selection()?;
        self.selected_cells()?;
        let values = table.values(desk_model::table::now(), &self.locale());
        Some(table.area_text(area, &values, &self.locale()))
    }

    /// Pastes text of tabs and lines into the cells from the focused one,
    /// as iWork does with cells copied from a spreadsheet (IOP-19).
    pub fn paste_in_cells(&self, text: &str) -> bool {
        let Some(cells) = self.selected_cells() else {
            return false;
        };
        let locale = self.locale();
        let text = text.to_owned();
        let grow = text.clone();
        self.edit_table(
            "Paste",
            Some(move |table: &mut Table| {
                table.grow_for_text(cells.focus, &grow);
            }),
            |table, sel| {
                let area = table.paste_text(cells.focus, &text, &locale);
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
fn new_table(room: f64) -> Table {
    let mut table = Table::new(5, 4);
    // A table of 5 by 4 has room for both, so neither fails.
    let _ = table.set_header_cols(0);
    let _ = table.set_header_rows(1);
    // Thousandths of a point; too narrow, the widths of Table.
    let width = (room / 4.0 * 1000.0).floor();
    for col in 0..4 {
        if width.is_finite() && (18_000.0..=1_000_000.0).contains(&width) {
            table.set_width(col, width as u32);
        }
    }
    for row in 0..5 {
        table.set_height(row, 22_730);
    }
    table
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn b097_a_new_table_is_as_pages_makes_it() {
        let table = new_table(481.5);
        assert_eq!((table.rows(), table.cols()), (5, 4));
        assert_eq!((table.header_rows(), table.header_cols()), (1, 0));
        assert!((0..4).all(|c| table.width(c) == 120_375));
        assert!((0..5).all(|r| table.height(r) == 22_730));
        // A column too narrow for its text keeps the width of Table.
        assert_eq!(new_table(10.0).width(0), 72_000);
    }
    use crate::preferences::Preferences;

    #[test]
    fn w064_cells_take_the_corrections_of_typing() {
        assert_eq!(typed_char("ab", "abc"), Some((2, 'c')));
        assert_eq!(typed_char("ac", "abc"), Some((1, 'b')));
        assert_eq!(typed_char("abc", "ab"), None);
        assert_eq!(typed_char("ab", "abcd"), None);
        let mut preferences = Preferences::default();
        assert_eq!(
            correct_in_cell("He said ", '"', &preferences).as_deref(),
            Some("He said “")
        );
        // A new install replaces nothing, as Pages.
        assert_eq!(correct_in_cell("(c)", ' ', &preferences), None);
        preferences.autocorrect.replace = true;
        preferences.autocorrect.fractions = true;
        preferences.autocorrect.ordinals = true;
        assert_eq!(
            correct_in_cell("Desk (c)", ' ', &preferences).as_deref(),
            Some("Desk © ")
        );
        assert_eq!(
            correct_in_cell("1/2", '.', &preferences).as_deref(),
            Some("½.")
        );
        // A cell cannot raise the suffix, nor change a formula.
        assert_eq!(correct_in_cell("1st", ' ', &preferences), None);
        assert_eq!(correct_in_cell("=\"a", '"', &preferences), None);
        assert_eq!(
            correct_in_cell("a-", '-', &preferences).as_deref(),
            Some("a—")
        );
        preferences.smart_quotes = false;
        assert_eq!(correct_in_cell("a", '\'', &preferences), None);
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
                (state.rows, state.columns, state.whole, state.fill_down)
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
            editor.insert_interactive_chart(ChartKind::Column);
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
            assert!(editor.press_table(id, page, x, y, 1, false));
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
            assert!(editor.press_table(id, page, x + slider.2 / 2.0, y, 1, false));
            // The press shows it on the page; the release keeps it.
            assert_eq!(shown(&editor), Some(1));
            editor.end_slider_drag();
            assert_eq!(shown(&editor), Some(3));
            editor.undo();
            assert_eq!(shown(&editor), Some(1));
            // A press elsewhere on the chart does not step.
            editor.select_objects(vec![id]);
            let (page, x, y) = at(&editor, |c| c.previous);
            assert!(!editor.press_table(id, page, x, y - 80.0, 1, false));
            assert_eq!(shown(&editor), Some(1));
            // Review of #281: with Shift, or twice, a press selects and
            // edits as on any chart.
            let (page, x, y) = at(&editor, |c| c.next);
            assert!(!editor.press_table(id, page, x, y, 1, true));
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
            editor.insert_interactive_chart(ChartKind::Column);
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
            assert!(editor.press_table(id, page, placed_x + slider.0, y, 1, false));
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
            assert!(editor.press_table(id, page, placed_x + slider.0, y, 1, false));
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
                // T146: the nonbreaking space of the keyboard, which the
                // field takes as text too (NS-1495).
                let held = gdk::ModifierType::CONTROL_MASK | gdk::ModifierType::SHIFT_MASK;
                let space = || {
                    assert!(editor.handle_key(gdk::Key::space, held));
                    assert!(editor.insert_in_cell("km"));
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
                let entry = editor
                    .state
                    .borrow()
                    .cell_editor
                    .as_ref()
                    .unwrap()
                    .entry
                    .clone();
                entry.set_text(text);
                editor.close_cell_editor(true);
                editor.select_cell(id, (1, 1));
            };
            typed(Some(""), "www.a.org");
            assert_eq!(link().as_deref(), Some("https://www.a.org"));
            // Editing the text keeps the link, and typing over it does not.
            typed(None, "The site");
            assert_eq!(link().as_deref(), Some("https://www.a.org"));
            typed(Some("N"), "Notes on a.org");
            assert_eq!(link(), None);
            window.destroy();
        });
    }
}

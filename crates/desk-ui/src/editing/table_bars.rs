// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! What the mouse does on the bars, the round buttons and the dots of a
//! table, the same on a page, a sheet and a slide (B-122, SF-47). A press on
//! a letter or a number selects its column or its row, and a drag of one
//! selected moves it; a drag of an edge between two resizes; the buttons
//! select and move the table, and add or take rows and columns; the white
//! dots extend the selection, and the yellow one fills the cells beside it.
//! A drag shows what it would leave, and changes the table once, as it ends.

use desk_model::Table;
use desk_model::table::{Area, FillDirection};
use gtk::gdk;

use super::TextEditor;
use super::object_drags::DragKind;
use super::objects::{find, hit};
use super::tables::{CellSelection, lines};
use crate::reference_tabs::{Box, Part, ReferenceTabs, Side};
use crate::view::{Cross, DragLabel};

/// How far, in pixels, the pointer goes before a press becomes a drag.
const SLOP: f64 = 4.0;
/// The least width of a column and height of a row, in points, as the table
/// has them.
const LEAST: f64 = 6.0;

/// The most characters of a title that a menu shows.
const MOST_OF_TITLE: usize = 40;

/// A drag on the bars of a table, or the autofill with the keys.
#[derive(Clone, Copy, Debug)]
pub(super) struct BarDrag {
    /// What was pressed.
    part: Part,
    /// The cells selected, or what the press selected.
    cells: CellSelection,
    /// Whether the letter or the number pressed was selected already, which
    /// moves what is selected.
    moves: bool,
    /// The page, and the point of it that was pressed, in points.
    page: usize,
    start: (f64, f64),
    /// Whether the pointer went far enough to be a drag.
    moved: bool,
    /// How many rows down and columns to the right the arrows took the
    /// autofill, or none with the mouse.
    keys: Option<(i64, i64)>,
    /// What it does when it ends.
    change: Option<Change>,
}

/// What a drag on the bars does to the table.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Change {
    /// Gives columns a width, or rows a height, in thousandths of a point.
    Resize {
        rows: bool,
        from: u32,
        count: u32,
        size: u32,
    },
    /// Takes rows or columns to another place.
    Move {
        rows: bool,
        from: u32,
        count: u32,
        to: u32,
    },
    /// Adds rows and columns at the end, or takes them.
    Add { rows: i64, cols: i64 },
    /// Fills the cells beside the range.
    Fill {
        direction: FillDirection,
        count: u32,
    },
}

/// Which menu a right click on the bars opens.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BarMenu {
    /// That of a column.
    Column,
    /// That of a row.
    Row,
    /// That of the table.
    Table,
}

impl TextEditor {
    /// The part of the bars of a table under a point of a page.
    pub(super) fn bar_at(&self, page: usize, x: f32, y: f32) -> Option<Part> {
        self.view.bar_at(page, x.into(), y.into())
    }

    /// The menu of what is under a point of the area, on the bars.
    pub fn bar_menu_at(&self, x: f64, y: f64) -> Option<BarMenu> {
        let (page, px, py) = self.view.page_at(x, y)?;
        match self.view.bar_at(page, px, py)? {
            Part::Column(_) | Part::ColumnMenu(_) | Part::ColumnEdge(_) => Some(BarMenu::Column),
            Part::Row(_) | Part::RowMenu(_) | Part::RowEdge(_) => Some(BarMenu::Row),
            Part::Table | Part::AddColumns | Part::AddRows | Part::AddBoth => Some(BarMenu::Table),
            Part::Start | Part::End | Part::Fill => None,
        }
    }

    /// Calls `f` with the point of the area where the arrow of a letter or a
    /// number was clicked, to open its menu there.
    pub fn connect_bar_menu(&self, f: impl Fn(f64, f64) + 'static) {
        self.state.borrow_mut().on_bar_menu = Some(std::rc::Rc::new(f));
    }

    /// The pointer over a part of the bars.
    pub(super) fn bar_pointer(part: Part) -> &'static str {
        match part {
            Part::ColumnEdge(_) => "col-resize",
            Part::RowEdge(_) => "row-resize",
            Part::AddColumns => "ew-resize",
            Part::AddRows => "ns-resize",
            Part::AddBoth | Part::Start | Part::End => "nwse-resize",
            Part::Table => "move",
            Part::Fill => "crosshair",
            Part::Column(_) | Part::Row(_) | Part::ColumnMenu(_) | Part::RowMenu(_) => "default",
        }
    }

    /// Selects cells without scrolling to them: the end of a whole column
    /// may be far from the letter that was clicked.
    pub(super) fn mark_cells(&self, cells: CellSelection) {
        self.mark_places(cells, Vec::new());
    }

    /// Selects what a right click on a part of the bars is about, unless it
    /// is selected already.
    pub(super) fn select_bar(&self, part: Part) {
        let Some((cells, table)) = self.bar_cells() else {
            return;
        };
        let name = match part {
            Part::Column(at) | Part::ColumnMenu(at) | Part::ColumnEdge(at) => (false, at),
            Part::Row(at) | Part::RowMenu(at) | Part::RowEdge(at) => (true, at),
            Part::Start | Part::End | Part::Fill => return,
            Part::Table | Part::AddColumns | Part::AddRows | Part::AddBoth => {
                self.close_cell_editor(true);
                self.select_objects(vec![cells.id]);
                return;
            }
        };
        self.close_cell_editor(true);
        let areas = self.table_areas(false).map_or_else(Vec::new, |(_, a)| a);
        if !areas.iter().any(|area| whole(&table, *area, name)) {
            self.mark_cells(all_of(&table, cells, name, name.1));
        }
    }

    /// What the first column selected shows at its top, or its letter, which
    /// names it in its menu: the first line, cut where it is long.
    pub fn column_title(&self) -> Option<String> {
        let (table, area) = self.table_selection()?;
        let locale = self.locale();
        let values = table.values(desk_model::table::now(), &locale);
        let shown = if table.body_start() > 0 {
            table.shown(&values, 0, area.col, &locale).text
        } else {
            String::new()
        };
        let line = shown.lines().next().unwrap_or_default();
        if line.is_empty() {
            return Some(desk_model::table::CellRef::column_name(area.col));
        }
        let mut title: String = line.chars().take(MOST_OF_TITLE).collect();
        if title.len() < line.len() {
            title.push('…');
        }
        Some(title)
    }

    /// The cells selected and their table.
    fn bar_cells(&self) -> Option<(CellSelection, std::sync::Arc<Table>)> {
        let cells = self.shown_cells()?;
        Some((cells, self.table_of(cells.id)?))
    }

    /// Answers a press on the bars. Whether it took it.
    pub(super) fn press_bar(
        &self,
        (page, x, y): (usize, f32, f32),
        presses: i32,
        (shift, control): (bool, bool),
    ) -> bool {
        self.stop_bar_drag();
        let Some(part) = self.bar_at(page, x, y) else {
            return false;
        };
        let Some((mut cells, _)) = self.bar_cells() else {
            return false;
        };
        self.close_cell_editor(true);
        // What was typed may have grown the table.
        let Some(table) = self.table_of(cells.id) else {
            return true;
        };
        let area = cells.area(&table);
        let mut moves = false;
        match part {
            Part::Table => {
                self.select_objects(vec![cells.id]);
                if self.selected_objects() == [cells.id] {
                    self.start_object_drag(DragKind::Move, page, (x, y), vec![cells.id]);
                }
                return true;
            }
            Part::ColumnMenu(_) | Part::RowMenu(_) => {
                self.select_bar(part);
                let open = self.state.borrow().on_bar_menu.clone();
                let at = self.view.to_area(page, x.into(), y.into());
                if let Some((open, (x, y))) = open.zip(at) {
                    open(x, y);
                }
                return true;
            }
            Part::Column(at) | Part::Row(at) => {
                let name = (matches!(part, Part::Row(_)), at);
                if control && !shift {
                    // It joins what is selected, or leaves it.
                    if presses == 1 {
                        let these = all_of(&table, cells, name, at).area(&table);
                        self.toggle_cells(cells.id, these);
                    }
                    return true;
                }
                if presses > 1 {
                    self.mark_cells(body_of(&table, cells, name));
                    return true;
                }
                moves = !shift && !self.cells_scattered() && whole(&table, area, name);
                if !moves {
                    // With Shift, from the one selected first.
                    let from = match (shift, name.0) {
                        (false, _) => at,
                        (true, true) => cells.anchor.0,
                        (true, false) => cells.anchor.1,
                    };
                    cells = all_of(&table, cells, (name.0, from), at);
                    if shift {
                        self.extend_cells(cells);
                    } else {
                        self.mark_cells(cells);
                    }
                }
            }
            Part::ColumnEdge(at) | Part::RowEdge(at) if presses > 1 => {
                let rows = matches!(part, Part::RowEdge(_));
                let these = resized(&table, area, (rows, at));
                self.fit_lines(rows, lines(&[these], rows));
                return true;
            }
            _ => {}
        }
        self.state.borrow_mut().bar_drag = Some(BarDrag {
            part,
            cells,
            moves,
            page,
            start: (x.into(), y.into()),
            moved: false,
            keys: None,
            change: None,
        });
        true
    }

    /// Follows the pointer at `x` and `y` of the area while the bars are
    /// dragged; with `alt`, the button of both takes rows and columns that
    /// hold something too (NS-1582). Whether they are being dragged.
    pub(super) fn drag_bar(&self, x: f64, y: f64, alt: bool) -> bool {
        let Some(mut drag) = self.state.borrow().bar_drag.filter(|d| d.keys.is_none()) else {
            return false;
        };
        // A size and a button follow the pointer from where it was pressed,
        // and the others take the cell that shows under it.
        let follows = matches!(
            drag.part,
            Part::ColumnEdge(_)
                | Part::RowEdge(_)
                | Part::AddColumns
                | Part::AddRows
                | Part::AddBoth
        );
        let to = if follows {
            self.view.from_area(drag.page, x, y)
        } else {
            self.view.point_under(drag.page, x, y)
        };
        let Some(to) = to else {
            return true;
        };
        let scale = self.view.scale();
        let far = (to.0 - drag.start.0).hypot(to.1 - drag.start.1) * scale;
        drag.moved |= far >= SLOP;
        if !drag.moved {
            return true;
        }
        let Some(table) = self.table_of(drag.cells.id) else {
            return true;
        };
        if let Some(cells) = self
            .view
            .with_bars(|tabs| extended(tabs, &table, &drag, to))
        {
            self.state.borrow_mut().bar_drag = Some(drag);
            if self.selected_cells() != Some(cells) {
                self.extend_cells(cells);
                self.show_in_sight(cells.id, Some(cells.focus));
            }
            return true;
        }
        let change = self
            .view
            .with_bars(|tabs| dragged(tabs, &table, &drag, to, alt));
        drag.change = change;
        self.show_bar_change(&table, &drag, to);
        self.state.borrow_mut().bar_drag = Some(drag);
        true
    }

    /// Shows what a drag would leave: its outline, and next to the pointer
    /// how big it is.
    fn show_bar_change(&self, table: &Table, drag: &BarDrag, at: (f64, f64)) {
        let hint = drag.change.and_then(|change| {
            self.view
                .with_bars(|tabs| hint(tabs, table, drag, change))
                .map(|hint| (change, hint))
        });
        self.view.set_bar_hint(hint.map(|h| h.1));
        let preferences = crate::preferences::get();
        let length =
            |size: u32| super::handles::length_text(size as f32 / 1000.0, preferences.units);
        let text = match hint.map(|h| h.0) {
            Some(Change::Resize { rows, size, .. }) if rows => Some(format!("h: {}", length(size))),
            Some(Change::Resize { size, .. }) => Some(format!("w: {}", length(size))),
            Some(Change::Add { rows, cols }) => Some(format!(
                "{} × {}",
                i64::from(table.cols()) + cols,
                i64::from(table.rows()) + rows
            )),
            _ => None,
        };
        let text = text.filter(|_| preferences.show_size_and_position);
        self.view.set_drag_label(text.map(|text| DragLabel {
            page: drag.page,
            at,
            text,
        }));
    }

    /// Ends the drag of the bars, and changes the table by it.
    pub(super) fn end_bar_drag(&self) {
        let Some(drag) = self.state.borrow().bar_drag.filter(|d| d.keys.is_none()) else {
            return;
        };
        self.stop_bar_drag();
        let change = match drag.part {
            // A click adds one.
            Part::AddColumns if !drag.moved => Some(Change::Add { rows: 0, cols: 1 }),
            Part::AddRows if !drag.moved => Some(Change::Add { rows: 1, cols: 0 }),
            Part::AddBoth if !drag.moved => Some(Change::Add { rows: 1, cols: 1 }),
            // One of several selected is then selected alone.
            Part::Column(at) | Part::Row(at) if !drag.moved && drag.moves => {
                let name = (matches!(drag.part, Part::Row(_)), at);
                if let Some(table) = self.table_of(drag.cells.id) {
                    self.mark_cells(all_of(&table, drag.cells, name, at));
                }
                None
            }
            _ => drag.change,
        };
        if let Some(change) = change {
            self.change_by_bars(&drag, change);
        }
    }

    /// Lets go of a drag of the bars, or of the autofill, with nothing
    /// changed. Whether one was going on.
    pub(super) fn stop_bar_drag(&self) -> bool {
        let stopped = self.state.borrow_mut().bar_drag.take().is_some();
        if stopped {
            self.view.set_bar_hint(None);
            self.view.set_drag_label(None);
        }
        stopped
    }

    /// Does to the table what a drag of its bars asks, as one step.
    fn change_by_bars(&self, drag: &BarDrag, change: Change) {
        // Only while what was dragged is still what is selected.
        if self.selected_cells() != Some(drag.cells) {
            return;
        }
        let name = match change {
            Change::Resize { rows: true, .. } => "Row Height",
            Change::Resize { rows: false, .. } => "Column Width",
            Change::Move { rows: true, .. } => "Move Row",
            Change::Move { rows: false, .. } => "Move Column",
            Change::Add { rows: 0, cols } if cols > 0 => "Add Column",
            Change::Add { rows: 0, .. } => "Delete Column",
            Change::Add { rows, cols: 0 } if rows > 0 => "Add Row",
            Change::Add { cols: 0, .. } => "Delete Row",
            Change::Add { .. } => "Table Size",
            Change::Fill { .. } => "Fill",
        };
        self.rearrange_table(name, |table, cells| apply(table, cells, change));
    }

    /// Fills with the arrows: they choose the cells beside the range, Return
    /// fills them and Escape stops (NS-0137).
    pub fn start_autofill(&self) {
        self.leave_cell_for_change();
        let Some(cells) = self.selected_cells().filter(|_| !self.cells_scattered()) else {
            return;
        };
        self.stop_bar_drag();
        self.state.borrow_mut().bar_drag = Some(BarDrag {
            part: Part::Fill,
            cells,
            moves: false,
            page: 0,
            start: (0.0, 0.0),
            moved: false,
            keys: Some((0, 0)),
            change: None,
        });
        super::speech::say(
            self.view.area(),
            &crate::i18n::tr("Autofill: choose the cells with the arrows, then press Enter"),
        );
    }

    /// The keys while the bars are dragged, or while the arrows autofill.
    /// Whether it took the key.
    pub(super) fn bar_key(&self, key: gdk::Key) -> bool {
        let Some(mut drag) = self.state.borrow().bar_drag else {
            return false;
        };
        if key == gdk::Key::Escape {
            return self.stop_bar_drag();
        }
        let Some((rows, cols)) = drag.keys else {
            return false;
        };
        let keys = match key {
            gdk::Key::Down | gdk::Key::KP_Down => (rows + 1, 0),
            gdk::Key::Up | gdk::Key::KP_Up => (rows - 1, 0),
            gdk::Key::Right | gdk::Key::KP_Right => (0, cols + 1),
            gdk::Key::Left | gdk::Key::KP_Left => (0, cols - 1),
            gdk::Key::Return | gdk::Key::KP_Enter => {
                self.stop_bar_drag();
                if let Some(change) = drag.change {
                    self.change_by_bars(&drag, change);
                }
                return true;
            }
            gdk::Key::Shift_L
            | gdk::Key::Shift_R
            | gdk::Key::Control_L
            | gdk::Key::Control_R
            | gdk::Key::Alt_L
            | gdk::Key::Alt_R => return false,
            // Any other leaves it, and does what it does.
            _ => {
                self.stop_bar_drag();
                return false;
            }
        };
        let Some(table) = self.table_of(drag.cells.id) else {
            return self.stop_bar_drag();
        };
        let area = drag.cells.area(&table);
        // As far as the table goes, to the right even where that is before.
        let turned = table.options.right_to_left;
        let (before, after) = (
            i64::from(area.col),
            i64::from(table.cols() - area.col_end()),
        );
        let (left, right) = if turned {
            (after, before)
        } else {
            (before, after)
        };
        let keys = (
            keys.0.clamp(
                -i64::from(area.row),
                i64::from(table.rows() - area.row_end()),
            ),
            keys.1.clamp(-left, right),
        );
        let toward = |forward: bool| if turned { !forward } else { forward };
        let (direction, count) = match keys {
            (0, 0) => (FillDirection::Down, 0),
            (0, cols) if toward(cols > 0) => (FillDirection::Right, cols.abs()),
            (0, cols) => (FillDirection::Left, cols.abs()),
            (rows, _) if rows > 0 => (FillDirection::Down, rows),
            (rows, _) => (FillDirection::Up, -rows),
        };
        drag.keys = Some(keys);
        drag.change = (count > 0).then_some(Change::Fill {
            direction,
            count: count as u32,
        });
        self.show_bar_change(&table, &drag, (0.0, 0.0));
        self.state.borrow_mut().bar_drag = Some(drag);
        true
    }
}

/// Whether an area holds the whole of a row or a column.
fn whole(table: &Table, area: Area, (rows, at): (bool, u32)) -> bool {
    if rows {
        area.cols == table.cols() && (area.row..area.row_end()).contains(&at)
    } else {
        area.rows == table.rows() && (area.col..area.col_end()).contains(&at)
    }
}

/// The selection of the whole rows, or columns, from one to another.
fn all_of(
    table: &Table,
    cells: CellSelection,
    (rows, from): (bool, u32),
    to: u32,
) -> CellSelection {
    let (anchor, focus) = if rows {
        ((from, 0), (to, table.cols() - 1))
    } else {
        ((0, from), (table.rows() - 1, to))
    };
    CellSelection {
        anchor,
        focus,
        ..cells
    }
}

/// The selection of the body cells of a row or a column (NS-1593), or all of
/// one that is a header.
fn body_of(table: &Table, cells: CellSelection, (rows, at): (bool, u32)) -> CellSelection {
    let header_cols = table.header_cols();
    let whole = all_of(table, cells, (rows, at), at);
    let (anchor, focus) = if rows && header_cols < table.cols() {
        ((at, header_cols), (at, table.cols() - 1))
    } else if !rows && table.body_start() < table.body_end() {
        ((table.body_start(), at), (table.body_end() - 1, at))
    } else {
        (whole.anchor, whole.focus)
    };
    CellSelection {
        anchor,
        focus,
        ..whole
    }
}

/// The rows, or the columns, that an edge resizes: the one before it, and
/// with it the others selected whole.
fn resized(table: &Table, area: Area, (rows, at): (bool, u32)) -> Area {
    if whole(table, area, (rows, at)) {
        return area;
    }
    let all = Area {
        row: 0,
        col: 0,
        rows: table.rows(),
        cols: table.cols(),
    };
    if rows {
        Area {
            row: at,
            rows: 1,
            ..all
        }
    } else {
        Area {
            col: at,
            cols: 1,
            ..all
        }
    }
}

/// The cells that a drag of a dot, a letter or a number selects, if it
/// selects any.
fn extended(
    tabs: &ReferenceTabs,
    table: &Table,
    drag: &BarDrag,
    to: (f64, f64),
) -> Option<CellSelection> {
    let area = drag.cells.area(table);
    // A dot stands on the corner of its cell: just inside of it.
    let inside = match drag.part {
        Part::Start => 1.0,
        Part::End => -1.0,
        _ => 0.0,
    };
    let under = (tabs.row_at(to.1 + inside), tabs.column_at(to.0 + inside));
    // The columns at the left and at the right of the range.
    let (mut left, mut right) = (area.col, area.col_end() - 1);
    if tabs.rtl {
        std::mem::swap(&mut left, &mut right);
    }
    let anchor = match drag.part {
        Part::Start => (area.row_end() - 1, right),
        Part::End => (area.row, left),
        Part::Column(_) if !drag.moves => {
            return Some(all_of(
                table,
                drag.cells,
                (false, drag.cells.anchor.1),
                under.1,
            ));
        }
        Part::Row(_) if !drag.moves => {
            return Some(all_of(
                table,
                drag.cells,
                (true, drag.cells.anchor.0),
                under.0,
            ));
        }
        _ => return None,
    };
    Some(CellSelection {
        anchor,
        focus: under,
        ..drag.cells
    })
}

/// What a drag to a point does to the table, if anything.
fn dragged(
    tabs: &ReferenceTabs,
    table: &Table,
    drag: &BarDrag,
    to: (f64, f64),
    alt: bool,
) -> Option<Change> {
    let area = drag.cells.area(table);
    let (dx, dy) = (to.0 - drag.start.0, to.1 - drag.start.1);
    match drag.part {
        Part::ColumnEdge(at) | Part::RowEdge(at) => {
            let rows = matches!(drag.part, Part::RowEdge(_));
            let edges = if rows { &tabs.rows } else { &tabs.columns };
            let (a, b) = *edges.get(at as usize)?;
            let by = match (rows, tabs.rtl) {
                (true, _) => dy,
                (false, false) => dx,
                (false, true) => -dx,
            };
            let these = resized(table, area, (rows, at));
            let (from, count) = if rows {
                (these.row, these.rows)
            } else {
                (these.col, these.cols)
            };
            Some(Change::Resize {
                rows,
                from,
                count,
                size: ((b - a + by).max(LEAST) * 1000.0).round() as u32,
            })
        }
        Part::AddColumns | Part::AddRows | Part::AddBoth => {
            let added = |by: f64, edges: &[(f64, f64)]| {
                let (a, b) = edges.last().copied().unwrap_or((0.0, 1.0));
                (by / (b - a).max(1.0)).round() as i64
            };
            let (mut rows, mut cols) = (added(dy, &tabs.rows), added(dx, &tabs.columns));
            if drag.part == Part::AddColumns {
                rows = 0;
            } else if drag.part == Part::AddRows {
                cols = 0;
            }
            let all = alt && drag.part == Part::AddBoth;
            if rows < 0 {
                rows = rows.max(-taken(table, true, all));
            }
            if cols < 0 {
                cols = cols.max(-taken(table, false, all));
            }
            ((rows, cols) != (0, 0)).then_some(Change::Add { rows, cols })
        }
        Part::Column(_) | Part::Row(_) => {
            let rows = matches!(drag.part, Part::Row(_));
            let (from, count) = if rows {
                (area.row, area.rows)
            } else {
                (area.col, area.cols)
            };
            // The part of the table that they stay in.
            let ends = if rows {
                [0, table.body_start(), table.body_end(), table.rows()]
            } else {
                [0, table.header_cols(), table.cols(), table.cols()]
            };
            let low = ends.into_iter().filter(|end| *end <= from).max()?;
            let high = ends.into_iter().filter(|end| *end > from).min()?;
            if from + count > high {
                return None;
            }
            let edges = if rows { &tabs.rows } else { &tabs.columns };
            let at = if rows { to.1 } else { to.0 };
            let before = edges.iter().filter(|(a, b)| {
                if !rows && tabs.rtl {
                    (a + b) / 2.0 > at
                } else {
                    (a + b) / 2.0 < at
                }
            });
            let gap = (before.count() as u32).clamp(low, high);
            let to = if gap <= from {
                gap
            } else {
                gap.saturating_sub(count).max(from)
            };
            (to != from).then_some(Change::Move {
                rows,
                from,
                count,
                to,
            })
        }
        Part::Fill => {
            let (x0, y0, x1, y1) = tabs.range;
            let (side, away) = [
                (Side::Bottom, to.1 - y1),
                (Side::Top, y0 - to.1),
                (Side::Right, to.0 - x1),
                (Side::Left, x0 - to.0),
            ]
            .into_iter()
            .max_by(|a, b| a.1.total_cmp(&b.1))?;
            if away <= 0.0 {
                return None;
            }
            let (row, col) = (tabs.row_at(to.1), tabs.column_at(to.0));
            let (direction, count) = match (side, tabs.rtl) {
                (Side::Bottom, _) => (
                    FillDirection::Down,
                    (row + 1).saturating_sub(area.row_end()),
                ),
                (Side::Top, _) => (FillDirection::Up, area.row.saturating_sub(row)),
                (Side::Right, false) | (Side::Left, true) => (
                    FillDirection::Right,
                    (col + 1).saturating_sub(area.col_end()),
                ),
                _ => (FillDirection::Left, area.col.saturating_sub(col)),
            };
            (count > 0).then_some(Change::Fill { direction, count })
        }
        _ => None,
    }
}

/// How many rows of the body, or columns, the buttons take from the end:
/// those with nothing in them, or with `all` any but the first.
fn taken(table: &Table, rows: bool, all: bool) -> i64 {
    let empty = |row: u32, col: u32| table.cell(row, col).content.is_empty();
    let (start, end) = if rows {
        (table.body_start(), table.body_end())
    } else {
        (table.header_cols(), table.cols())
    };
    let ends = (start + 1..end).rev().take_while(|&at| {
        all || if rows {
            (0..table.cols()).all(|col| empty(at, col))
        } else {
            (0..table.rows()).all(|row| empty(row, at))
        }
    });
    ends.count() as i64
}

/// The outline of what a change would leave, or the line where it puts
/// rows or columns.
fn hint(tabs: &ReferenceTabs, table: &Table, drag: &BarDrag, change: Change) -> Option<Box> {
    let (left, top, right, bottom) = tabs.grid()?;
    match change {
        Change::Resize { size, .. } => {
            let size = f64::from(size) / 1000.0;
            match drag.part {
                Part::RowEdge(at) => {
                    let y = tabs.rows.get(at as usize)?.0 + size;
                    Some((left, y, right, y))
                }
                Part::ColumnEdge(at) => {
                    let (a, b) = *tabs.columns.get(at as usize)?;
                    let x = if tabs.rtl { b - size } else { a + size };
                    Some((x, top, x, bottom))
                }
                _ => None,
            }
        }
        Change::Move {
            rows,
            from,
            count,
            to,
        } => {
            // The first of the ones that make room, or the last.
            let past = to > from;
            let beside = if past { to + count - 1 } else { to } as usize;
            Some(if rows {
                let (a, b) = *tabs.rows.get(beside)?;
                let y = if past { b } else { a };
                (left, y, right, y)
            } else {
                let (a, b) = *tabs.columns.get(beside)?;
                let x = if past != tabs.rtl { b } else { a };
                (x, top, x, bottom)
            })
        }
        Change::Add { rows, cols } => {
            let end = |by: i64, edges: &[(f64, f64)], end: f64| {
                let size = |edge: &(f64, f64)| edge.1 - edge.0;
                let last = edges.last().map_or(0.0, size);
                if by > 0 {
                    end + last * by as f64
                } else {
                    let gone = edges.iter().rev().take(by.unsigned_abs() as usize);
                    end - gone.map(size).sum::<f64>()
                }
            };
            Some((
                left,
                top,
                end(cols, &tabs.columns, right),
                end(rows, &tabs.rows, bottom),
            ))
        }
        Change::Fill { direction, count } => {
            tabs.around(filled(drag.cells.area(table), direction, count))
        }
    }
}

/// An area with the cells that a fill takes in.
fn filled(area: Area, direction: FillDirection, count: u32) -> Area {
    match direction {
        FillDirection::Down => Area {
            rows: area.rows + count,
            ..area
        },
        FillDirection::Right => Area {
            cols: area.cols + count,
            ..area
        },
        FillDirection::Up => Area {
            row: area.row - count,
            rows: area.rows + count,
            ..area
        },
        FillDirection::Left => Area {
            col: area.col - count,
            cols: area.cols + count,
            ..area
        },
    }
}

/// Does a change to a table, and moves what is selected with it.
fn apply(table: &mut Table, cells: &mut CellSelection, change: Change) {
    match change {
        Change::Resize {
            rows,
            from,
            count,
            size,
        } => {
            for at in from..from + count {
                if rows {
                    table.set_height(at, size);
                } else {
                    table.set_width(at, size);
                }
            }
        }
        Change::Move {
            rows,
            from,
            count,
            to,
        } => {
            // One that would cut merged cells stays where it is.
            let by = |at: u32| at + to - from;
            if rows && table.move_rows(from, count, to).is_ok() {
                cells.anchor.0 = by(cells.anchor.0);
                cells.focus.0 = by(cells.focus.0);
            } else if !rows && table.move_cols(from, count, to).is_ok() {
                cells.anchor.1 = by(cells.anchor.1);
                cells.focus.1 = by(cells.focus.1);
            }
        }
        Change::Add { rows, cols } => {
            let (by, end) = (rows.unsigned_abs() as u32, table.body_end());
            let _ = match rows {
                0 => Ok(()),
                1.. => table.insert_rows(end, by),
                _ => table.delete_rows(end - by, by),
            };
            let (by, end) = (cols.unsigned_abs() as u32, table.cols());
            let _ = match cols {
                0 => Ok(()),
                1.. => table.insert_cols(end, by),
                _ => table.delete_cols(end - by, by),
            };
            for cell in [&mut cells.anchor, &mut cells.focus] {
                cell.0 = cell.0.min(table.rows() - 1);
                cell.1 = cell.1.min(table.cols() - 1);
            }
        }
        Change::Fill { direction, count } => {
            let area = cells.area(table);
            table.fill(area, direction, count);
            let area = filled(area, direction, count);
            cells.anchor = (area.row, area.col);
            cells.focus = (area.row_end() - 1, area.col_end() - 1);
        }
    }
}

impl TextEditor {
    /// The row and the column of the cell at a point of the area, for Alt to
    /// show them (T081).
    pub(super) fn cross_at(&self, x: f64, y: f64) -> Option<Cross> {
        let (page, x, y) = self.view.page_at(x, y)?;
        let (x, y) = (x as f32, y as f32);
        let state = self.state.borrow();
        let id = hit(&state.layout, page, x, y, 0.0, state.selectable)?;
        let (_, placed) = find(&state.layout, id)?;
        let table = placed.table.as_ref()?;
        let (x, y) = placed.to_frame(x, y);
        let (row, col) = table.cell_at(x, y)?;
        let (x, y, width, height) = table.cell_rect(row, col)?;
        let (right, bottom) = (table.width(), table.height());
        let part = |x0, y0, x1, y1| {
            [(x0, y0), (x1, y0), (x1, y1), (x0, y1)].map(|(x, y)| {
                let (x, y) = placed.to_page(x, y);
                (f64::from(x), f64::from(y))
            })
        };
        Some((
            page,
            vec![
                part(0.0, y, right, y + height),
                part(x, 0.0, x + width, bottom),
            ],
        ))
    }
}

#[cfg(test)]
mod tests {
    use desk_model::NodeId;
    use gtk::glib::translate::IntoGlib;
    use gtk::prelude::*;

    use super::*;
    use crate::editing::cell_typing::tests::{CONTROL, NONE, press, with_table, write};
    use crate::editing::surfaces_test::{changes, select_cells};

    /// The point of the page where a part of the bars is drawn.
    fn spot(editor: &TextEditor, part: Part) -> (usize, f64, f64) {
        let scale = editor.view.scale();
        editor
            .view
            .with_bars(|tabs| {
                let (left, top, right, bottom) = tabs.grid()?;
                let (x0, y0, x1, y1) = tabs.range;
                let edges = |edges: &[(f64, f64)], at: u32| edges[at as usize];
                let (up, before) = (top - 10.0 / scale, left - 16.0 / scale);
                let middle = |(a, b): (f64, f64)| (a + b) / 2.0;
                let (x, y) = match part {
                    Part::Column(at) => (middle(edges(&tabs.columns, at)), up),
                    Part::Row(at) => (before, middle(edges(&tabs.rows, at))),
                    Part::ColumnMenu(at) => (edges(&tabs.columns, at).1 - 7.0 / scale, up),
                    Part::RowMenu(at) => (left - 6.0 / scale, middle(edges(&tabs.rows, at))),
                    Part::ColumnEdge(at) => (edges(&tabs.columns, at).1, up),
                    Part::RowEdge(at) => (before, edges(&tabs.rows, at).1),
                    Part::Table => (left - 13.0 / scale, top - 11.0 / scale),
                    Part::AddColumns => (right + 13.0 / scale, top - 11.0 / scale),
                    Part::AddRows => (left - 13.0 / scale, bottom + 13.0 / scale),
                    Part::AddBoth => (right + 13.0 / scale, bottom + 13.0 / scale),
                    Part::Start => (x0, y0),
                    Part::End => (x1, y1),
                    Part::Fill => ((x0 + x1) / 2.0, y1),
                };
                assert_eq!(tabs.at(x, y, scale), Some(part));
                Some((tabs.page, x, y))
            })
            .unwrap()
    }

    /// Presses a part of the bars, as many times as a click counts.
    fn click(editor: &TextEditor, part: Part, presses: i32, held: gdk::ModifierType) {
        let (page, x, y) = spot(editor, part);
        let (x, y) = editor.view.to_area(page, x, y).unwrap();
        assert!(editor.press_object(presses, x, y, held));
        editor.end_bar_drag();
        editor.end_object_drag();
    }

    /// Presses a part of the bars and takes the pointer so far, in points.
    fn hold(editor: &TextEditor, part: Part, (dx, dy): (f64, f64), alt: bool) {
        let (page, x, y) = spot(editor, part);
        let (ax, ay) = editor.view.to_area(page, x, y).unwrap();
        assert!(editor.press_object(1, ax, ay, NONE));
        let (ax, ay) = editor.view.to_area(page, x + dx, y + dy).unwrap();
        assert!(editor.drag_bar(ax, ay, alt), "{part:?} is dragged");
    }

    /// Drags a part of the bars so far, in points.
    fn drag(editor: &TextEditor, part: Part, by: (f64, f64), alt: bool) {
        hold(editor, part, by, alt);
        editor.end_bar_drag();
    }

    fn at(editor: &TextEditor) -> ((u32, u32), (u32, u32)) {
        let cells = editor.selected_cells().unwrap();
        (cells.anchor, cells.focus)
    }

    fn fill(editor: &TextEditor, id: NodeId, cells: &[(u32, u32, &str)]) {
        let locale = editor.locale();
        editor.select_cell(id, (1, 1));
        editor.change_table("Typing", |table, _| {
            for (row, col, text) in cells {
                table.type_text(*row, *col, text, &locale);
            }
        });
    }

    fn text(editor: &TextEditor, id: NodeId, row: u32, col: u32) -> String {
        let table = editor.table_of(id).unwrap();
        table.source_text(row, col, &editor.locale())
    }

    fn size(editor: &TextEditor, id: NodeId) -> (u32, u32) {
        let table = editor.table_of(id).unwrap();
        (table.rows(), table.cols())
    }

    /// AC-7 of docs/specs/B-122-rows-columns-bars.md, NS-1105, KS-0809: the
    /// bars show on a page, a sheet and a slide in the place of the handles,
    /// as big at any zoom.
    #[test]
    fn b122_ac7_the_bars_show_on_every_surface() {
        with_table(|editor, id| {
            for zoom in [1.0, 0.5, 2.0] {
                editor.view.set_zoom(zoom);
                spot(editor, Part::Column(1));
                spot(editor, Part::AddBoth);
                spot(editor, Part::Fill);
                let marks = editor.view.object_marks();
                assert!(marks.iter().all(|mark| mark.handles.is_empty()));
            }
            editor.view.set_zoom(1.0);
            // A cell that is typed in keeps its bars, without the dots.
            write(editor, "a");
            assert!(editor.view.with_bars(|tabs| Some(tabs.typing)).unwrap());
            // The round button selects the table, which shows its handles.
            click(editor, Part::Table, 1, NONE);
            assert_eq!(editor.selected_objects(), [id]);
            assert!(editor.selected_cells().is_none());
            assert!(editor.view.with_bars(|_| Some(())).is_none());
            assert_eq!(editor.view.object_marks()[0].handles.len(), 8);
            assert_eq!(text(editor, id, 1, 1), "a");
        });
    }

    /// AC-8, NS-1587, NS-1593, NS-1590, NS-1591, PS-0940, PS-0946,
    /// KS-1215, KS-1221, T074.
    #[test]
    fn b122_ac8_a_letter_or_a_number_selects() {
        with_table(|editor, id| {
            let (rows, cols) = size(editor, id);
            let shift = gdk::ModifierType::SHIFT_MASK;
            click(editor, Part::Column(2), 1, NONE);
            assert_eq!(at(editor), ((0, 2), (rows - 1, 2)));
            click(editor, Part::Column(1), 1, shift);
            assert_eq!(at(editor), ((0, 2), (rows - 1, 1)));
            // One of those selected is then selected alone.
            click(editor, Part::Column(1), 1, NONE);
            assert_eq!(at(editor), ((0, 1), (rows - 1, 1)));
            click(editor, Part::Row(3), 1, NONE);
            click(editor, Part::Row(4), 1, shift);
            assert_eq!(at(editor), ((3, 0), (4, cols - 1)));
            // So do the arrows with Shift, and to the sides a column more.
            editor.select_cell(id, (2, 1));
            press(editor, gdk::Key::Down, shift);
            press(editor, gdk::Key::Right, shift);
            assert_eq!(at(editor), ((2, 1), (3, 2)));
            // A double click takes the cells of the body alone.
            let table = editor.table_of(id).unwrap();
            click(editor, Part::Column(2), 2, NONE);
            let body = (table.body_start(), table.body_end() - 1);
            assert_eq!(at(editor), ((body.0, 2), (body.1, 2)));
            click(editor, Part::Row(2), 2, NONE);
            assert_eq!(at(editor), ((2, table.header_cols()), (2, cols - 1)));
            // A drag from one that is not selected takes those it goes over.
            let wide = f64::from(table.width(2)) / 1000.0;
            click(editor, Part::Row(4), 1, NONE);
            hold(editor, Part::Column(1), (wide, 0.0), false);
            assert_eq!(at(editor), ((0, 1), (rows - 1, 2)));
            editor.end_bar_drag();
            assert_eq!(at(editor), ((0, 1), (rows - 1, 2)));
        });
    }

    /// AC-23: rows and columns here and there take a size, and go, together.
    #[test]
    fn b122_ac23_ctrl_and_a_click_add_rows_and_columns() {
        with_table(|editor, id| {
            let (rows, cols) = size(editor, id);
            click(editor, Part::Row(1), 1, NONE);
            click(editor, Part::Row(3), 1, CONTROL);
            let areas = || editor.table_areas(false).unwrap().1;
            let row = |row| Area {
                row,
                col: 0,
                rows: 1,
                cols,
            };
            assert_eq!(areas(), [row(3), row(1)]);
            // Their dots are gone, and the menu of a letter leaves them be.
            assert!(editor.view.with_bars(|tabs| Some(tabs.others.len())) == Some(1));
            editor.select_bar(Part::RowMenu(1));
            assert_eq!(areas().len(), 2);
            editor.set_cells_size(true, 50.0);
            let table = editor.table_of(id).unwrap();
            assert_eq!(
                [1, 2, 3].map(|r| table.height(r) == 50_000),
                [true, false, true]
            );
            assert_eq!(editor.cells_size(true), Some(50.0));
            // A column crosses them, and a click on its letter takes it away.
            click(editor, Part::Column(2), 1, CONTROL);
            let cells = || areas().iter().map(|a| a.cells().count()).sum::<usize>();
            assert_eq!(cells() as u32, 2 * cols + rows - 2);
            click(editor, Part::Column(2), 1, CONTROL);
            assert_eq!(cells() as u32, 2 * cols - 2);
            click(editor, Part::Column(0), 1, NONE);
            click(editor, Part::Column(2), 1, CONTROL);
            editor.delete_cols();
            assert_eq!(size(editor, id), (rows, cols - 2));
        });
    }

    /// AC-9, T058, TAB-13, NS-1271, NS-1594, PS-0948, KS-1223.
    #[test]
    fn b122_ac9_selected_rows_and_columns_are_moved() {
        with_table(|editor, id| {
            fill(editor, id, &[(1, 1, "1"), (2, 1, "2"), (3, 2, "=B2+1")]);
            let table = editor.table_of(id).unwrap();
            let high = editor.view.with_bars(|tabs| Some(tabs.rows[1]));
            let high = high.map(|(top, bottom)| bottom - top).unwrap();
            let wide = f64::from(table.width(1)) / 1000.0;
            click(editor, Part::Row(1), 1, NONE);
            changes(editor, "a row", || {
                drag(editor, Part::Row(1), (0.0, 1.1 * high), false);
            });
            // Its formula follows the cell that it reads.
            assert_eq!(text(editor, id, 2, 1), "1");
            assert_eq!(text(editor, id, 1, 1), "2");
            assert_eq!(text(editor, id, 3, 2), "=B3+1");
            editor.select_cell(id, (1, 1));
            click(editor, Part::Column(1), 1, NONE);
            changes(editor, "a column", || {
                drag(editor, Part::Column(1), (1.1 * wide, 0.0), false);
            });
            assert_eq!(text(editor, id, 2, 2), "1");
            assert_eq!(text(editor, id, 3, 1), "=C3+1");
            // What is selected goes with them. Escape stops, and a row of the
            // body does not go in the header.
            editor.select_cell(id, (1, 1));
            click(editor, Part::Row(2), 1, NONE);
            let before = editor.document();
            hold(editor, Part::Row(2), (0.0, 1.1 * high), false);
            assert!(editor.view.with_bars(|tabs| tabs.hint).is_some());
            press(editor, gdk::Key::Escape, NONE);
            editor.end_bar_drag();
            assert!(editor.view.with_bars(|tabs| tabs.hint).is_none());
            assert!(editor.document().objects() == before.objects());
            drag(editor, Part::Row(2), (0.0, -9.0 * high), false);
            assert_eq!(at(editor).0, (1, 0));
            assert_eq!(text(editor, id, 1, 2), "1");
        });
    }

    /// AC-10, T061, NS-1272.
    #[test]
    fn b122_ac10_an_edge_resizes_its_column_or_row() {
        with_table(|editor, id| {
            let table = || editor.table_of(id).unwrap();
            let was = table().width(1);
            changes(editor, "a column", || {
                drag(editor, Part::ColumnEdge(1), (20.0, 0.0), false);
            });
            assert!(table().width(1).abs_diff(was + 20_000) < 100);
            assert_eq!(table().width(2), was);
            editor.select_cell(id, (1, 1));
            changes(editor, "a row", || {
                drag(editor, Part::RowEdge(2), (0.0, 15.0), false);
            });
            assert!(table().height(2) > table().height(1) + 10_000);
            // Those selected with it take its size, and a double click the
            // size of what they hold.
            fill(editor, id, &[(1, 1, "wide enough"), (1, 2, "i")]);
            click(editor, Part::Column(1), 1, NONE);
            click(editor, Part::Column(2), 1, gdk::ModifierType::SHIFT_MASK);
            changes(editor, "two columns", || {
                drag(editor, Part::ColumnEdge(2), (30.0, 0.0), false);
            });
            assert_eq!(table().width(1), table().width(2));
            click_after(editor, id);
            changes(editor, "fit", || {
                click(editor, Part::ColumnEdge(2), 2, NONE);
            });
            assert!(table().width(2) < was && table().width(1) > was);
            // No column is narrower than the least.
            editor.select_cell(id, (1, 1));
            drag(editor, Part::ColumnEdge(1), (-900.0, 0.0), false);
            assert_eq!(table().width(1), 6_000);
        });
    }

    /// Selects a cell again after Undo and Redo, which select nothing.
    fn click_after(editor: &TextEditor, id: NodeId) {
        editor.select_cell(id, (1, 1));
    }

    /// AC-11, T057, S123, NS-1106 to NS-1108, NS-1582, PS-0542, PS-0543.
    #[test]
    fn b122_ac11_the_buttons_add_and_take_rows_and_columns() {
        with_table(|editor, id| {
            let (rows, cols) = size(editor, id);
            for (part, more) in [
                (Part::AddRows, (rows + 1, cols)),
                (Part::AddColumns, (rows + 1, cols + 1)),
                (Part::AddBoth, (rows + 2, cols + 2)),
            ] {
                editor.select_cell(id, (1, 1));
                let before = editor.document();
                click(editor, part, 1, NONE);
                assert_eq!(size(editor, id), more);
                editor.undo();
                assert!(editor.document().objects() == before.objects());
                editor.redo();
            }
            let bars = |edges: fn(&ReferenceTabs) -> &Vec<(f64, f64)>| {
                editor.select_cell(id, (1, 1));
                let last = editor.view.with_bars(|tabs| edges(tabs).last().copied());
                last.map(|(a, b)| b - a).unwrap()
            };
            let (high, wide) = (bars(|tabs| &tabs.rows), bars(|tabs| &tabs.columns));
            drag(editor, Part::AddBoth, (-2.0 * wide, 3.0 * high), false);
            assert_eq!(size(editor, id), (rows + 5, cols));
            // Those that hold something stay, unless Alt is held.
            fill(editor, id, &[(3, 1, "stays")]);
            drag(editor, Part::AddRows, (0.0, -99.0 * high), true);
            assert_eq!(size(editor, id), (4, cols));
            editor.select_cell(id, (1, 1));
            drag(editor, Part::AddBoth, (-99.0 * wide, -99.0 * high), false);
            assert_eq!(size(editor, id), (4, 2));
            editor.select_cell(id, (1, 1));
            drag(editor, Part::AddBoth, (0.0, -99.0 * high), true);
            assert_eq!(size(editor, id), (2, 2));
        });
    }

    /// AC-12, T078, TAB-19, NS-1110, NS-1111, PS-0545.
    #[test]
    fn b122_ac12_the_dots_extend_and_fill() {
        with_table(|editor, id| {
            fill(editor, id, &[(2, 1, "1"), (3, 1, "2")]);
            editor.select_cell(id, (2, 1));
            let bars = |edges: fn(&ReferenceTabs) -> &Vec<(f64, f64)>| {
                let last = editor.view.with_bars(|tabs| edges(tabs).last().copied());
                last.map(|(a, b)| b - a).unwrap()
            };
            let (high, wide) = (bars(|tabs| &tabs.rows), bars(|tabs| &tabs.columns));
            drag(editor, Part::End, (0.6 * wide, 0.6 * high), false);
            assert_eq!(at(editor), ((2, 1), (3, 2)));
            drag(editor, Part::Start, (0.0, -0.6 * high), false);
            assert_eq!(at(editor), ((3, 2), (1, 1)));
            select_cells(editor, id, (2, 1), (3, 1));
            editor.show_cells();
            changes(editor, "fill down", || {
                drag(editor, Part::Fill, (0.0, 0.8 * high), false);
            });
            assert_eq!(text(editor, id, 4, 1), "3");
            select_cells(editor, id, (2, 1), (2, 1));
            editor.show_cells();
            drag(editor, Part::Fill, (0.8 * wide, -0.1), false);
            assert_eq!(text(editor, id, 2, 2), "1");
            assert_eq!(at(editor), ((2, 1), (2, 2)));
        });
    }

    /// AC-21 of docs/specs/B-122-rows-columns-bars.md, T081.
    #[test]
    fn b122_ac21_t081_alt_shows_the_row_and_the_column_of_a_cell() {
        with_table(|editor, id| {
            editor.change_table("Test", |table, _| {
                let across = Area::between((1, 1), (1, 2));
                table.merge(across, &editor.locale()).unwrap();
            });
            let boxes = |area| editor.view.with_bars(|tabs| tabs.around(area)).unwrap();
            let (cell, whole) = (
                boxes(Area::between((1, 1), (1, 2))),
                editor.view.with_bars(|tabs| tabs.grid()).unwrap(),
            );
            let page = editor.view.with_bars(|tabs| Some(tabs.page)).unwrap();
            // Over the second of the merged cells, which count as one.
            let over = boxes(Area::cell(1, 2));
            let point = (f64::midpoint(over.0, over.2), f64::midpoint(over.1, over.3));
            let (x, y) = editor.view.to_area(page, point.0, point.1).unwrap();
            let near = |corners: [(f64, f64); 4], (x0, y0, x1, y1): Box| {
                let wanted = [(x0, y0), (x1, y0), (x1, y1), (x0, y1)];
                corners
                    .iter()
                    .zip(wanted)
                    .all(|(is, was)| (is.0 - was.0).hypot(is.1 - was.1) < 0.01)
            };
            let (on, parts) = editor.cross_at(x, y).unwrap();
            assert_eq!((on, parts.len()), (page, 2));
            assert!(near(parts[0], (whole.0, cell.1, whole.2, cell.3)));
            assert!(near(parts[1], (cell.0, whole.1, cell.2, whole.3)));
            // They go as soon as Alt does, with the pointer at rest: the event
            // of the key says that Alt is held still.
            let controllers = editor.view.area().observe_controllers();
            let all = || (0..controllers.n_items()).filter_map(|i| controllers.item(i));
            for motion in all().filter_map(|c| c.downcast::<gtk::EventControllerMotion>().ok()) {
                motion.emit_by_name::<()>("motion", &[&x, &y]);
            }
            let alt = |signal: &str, state: gtk::gdk::ModifierType| {
                let key = gtk::gdk::Key::Alt_L.into_glib();
                for keys in all().filter_map(|c| c.downcast::<gtk::EventControllerKey>().ok()) {
                    keys.emit_by_name_with_values(
                        signal,
                        &[key.into(), 0_u32.into(), state.into()],
                    );
                }
                editor.view.has_cross()
            };
            assert!(alt("key-pressed", gtk::gdk::ModifierType::empty()));
            assert!(!alt("key-released", gtk::gdk::ModifierType::ALT_MASK));
            // Any table does, not only the one selected, and nothing else.
            editor.select_objects(Vec::new());
            assert!(editor.cross_at(x, y).is_some());
            editor.select_objects(vec![id]);
            editor.delete_objects();
            assert_eq!(editor.cross_at(x, y), None);
        });
    }

    /// AC-12, NS-0137, NS-1657, KS-1276: the arrows fill, as the yellow dot.
    #[test]
    fn b122_ac12_the_arrows_autofill() {
        with_table(|editor, id| {
            fill(editor, id, &[(2, 1, "5")]);
            editor.select_cell(id, (2, 1));
            let before = editor.document();
            editor.start_autofill();
            press(editor, gdk::Key::Down, NONE);
            press(editor, gdk::Key::Escape, NONE);
            assert!(editor.document().objects() == before.objects());
            assert_eq!(at(editor), ((2, 1), (2, 1)));
            editor.start_autofill();
            for key in [gdk::Key::Down, gdk::Key::Down, gdk::Key::Up] {
                press(editor, key, NONE);
            }
            press(editor, gdk::Key::Return, NONE);
            assert_eq!(text(editor, id, 3, 1), "5");
            assert_eq!(text(editor, id, 4, 1), "");
            assert_eq!(at(editor), ((2, 1), (3, 1)));
            // Another key leaves it and does what it does.
            editor.start_autofill();
            press(editor, gdk::Key::Left, NONE);
            press(editor, gdk::Key::Down, CONTROL);
            press(editor, gdk::Key::Shift_L, NONE);
            assert!(editor.state.borrow().bar_drag.is_some());
            press(editor, gdk::Key::Home, NONE);
            assert!(editor.state.borrow().bar_drag.is_none());
            // A column with its header alone has nothing to go on with, as in
            // Pages, and an empty cell may be the start (PS-1112, PS-2376).
            let autofills = || {
                let mut state = crate::commands::State::default();
                editor.selected_cell_state(&mut state);
                state.autofills
            };
            fill(editor, id, &[(0, 3, "Cost")]);
            for (part, on) in [(Part::Column(3), false), (Part::Column(1), true)] {
                click(editor, part, 1, NONE);
                assert_eq!(autofills(), on);
            }
            editor.select_cell(id, (4, 3));
            assert!(autofills());
        });
    }

    /// AC-13: a right click selects what its menu is about.
    #[test]
    fn b122_ac13_a_right_click_on_the_bars_has_their_menu() {
        with_table(|editor, id| {
            let (rows, cols) = size(editor, id);
            let ask = |part| {
                let (page, x, y) = spot(editor, part);
                let (x, y) = editor.view.to_area(page, x, y).unwrap();
                let menu = editor.bar_menu_at(x, y);
                assert!(editor.select_object_at(x, y));
                menu
            };
            assert_eq!(ask(Part::Column(2)), Some(BarMenu::Column));
            assert_eq!(at(editor), ((0, 2), (rows - 1, 2)));
            assert_eq!(editor.column_title().as_deref(), Some("C"));
            // What its header says names it, cut to fit in a menu.
            let long = "The word ".repeat(9);
            fill(editor, id, &[(0, 2, &format!("{long}\nnext"))]);
            assert_eq!(ask(Part::Column(2)), Some(BarMenu::Column));
            let title = editor.column_title().unwrap();
            assert_eq!(title, "The word The word The word The word The …");
            assert_eq!(ask(Part::Row(1)), Some(BarMenu::Row));
            assert_eq!(at(editor), ((1, 0), (1, cols - 1)));
            assert_eq!(ask(Part::Fill), None);
            assert_eq!(ask(Part::Table), Some(BarMenu::Table));
            assert!(editor.selected_cells().is_none());
            // The arrow by a name opens it too.
            let opened = std::rc::Rc::new(std::cell::Cell::new(0));
            let count = opened.clone();
            editor.connect_bar_menu(move |_, _| count.set(count.get() + 1));
            editor.select_cell(id, (1, 1));
            click(editor, Part::RowMenu(2), 1, NONE);
            assert_eq!((opened.get(), at(editor).0), (1, (2, 0)));
        });
    }
}

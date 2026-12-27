// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! What a formula says: the message of an error or of a warning, on the mark
//! of its cell, and the result while it is typed (T109, T114,
//! T109-formula-errors).

use adw::prelude::*;
use desk_model::NodeId;
use desk_model::table::{
    Area, CellRef, ErrorKind, Expr, Fault, Reason, TableName, Writing, blanks, filled,
};
use gtk::{gdk, glib};

use super::objects::find;
use super::{State, TextEditor};
use crate::i18n::tr;

/// The name of a cell, after that of its table when it is another.
fn cell_named(cell: CellRef, table: Option<&TableName>) -> String {
    super::formula::written(named(cell, table))
}

/// A cell of a table, or of the one of the formula, as a formula has it.
fn named(cell: CellRef, table: Option<&TableName>) -> Expr {
    let cell = Expr::Cell(cell);
    match table {
        Some(table) => Expr::Of(Box::new(table.clone()), Box::new(cell)),
        None => cell,
    }
}

/// The name of some cells, as `D2:D4`.
fn cells_named(area: &Area) -> String {
    let first = CellRef::new(area.col, area.row);
    let last = CellRef::new(area.col_end() - 1, area.row_end() - 1);
    super::formula::written(if first == last {
        Expr::Cell(first)
    } else {
        Expr::Range(first, last)
    })
}

/// What a reason says, with a link on the name of the cell that brings the
/// error.
fn linked(writing: &Writing, reason: &Reason) -> String {
    let Reason::Cell(cell, table) = reason else {
        return glib::markup_escape_text(&message(writing, reason)).into();
    };
    let name = glib::markup_escape_text(&cell_named(*cell, table.as_ref()));
    glib::markup_escape_text(&tr(
        "The cell {cell}, which the formula reads, has an error.",
    ))
    .replace("{cell}", &format!("<a href=\"cell\">{name}</a>"))
}

/// What a reason says.
fn message(writing: &Writing, reason: &Reason) -> String {
    let with = |text: String, name: &str| text.replace("{name}", writing.name(name));
    match reason {
        Reason::Cell(cell, table) => tr("The cell {cell}, which the formula reads, has an error.")
            .replace("{cell}", &cell_named(*cell, table.as_ref())),
        Reason::Taken(area) => tr("The formula needs these cells to be empty: {cells}.")
            .replace("{cells}", &cells_named(area)),
        Reason::Short { rows, cols } => {
            let needed =
                |text: String, n: &u32| (*n > 0).then(|| text.replace("{n}", &n.to_string()));
            let small = tr("The table is too small for the values of the formula.");
            let parts = [
                Some(small),
                needed(tr("Rows needed: {n}."), rows),
                needed(tr("Columns needed: {n}."), cols),
            ];
            parts.into_iter().flatten().collect::<Vec<_>>().join(" ")
        }
        Reason::UnitsLost => tr("The result left out the units of the duration."),
        Reason::Part(ErrorKind::Syntax, _) => tr("The formula has a syntax error."),
        Reason::Part(ErrorKind::Circular, _) => {
            tr("The formula reads its own cell, directly or through other cells.")
        }
        Reason::Part(_, Fault::Unknown(name)) => with(tr("There is no function {name}."), name),
        Reason::Part(_, Fault::Name(name)) => {
            tr("Nothing has the name “{name}”.").replace("{name}", name)
        }
        Reason::Part(ErrorKind::DivisionByZero, Fault::Function(name)) => {
            with(tr("The function {name} divides by zero."), name)
        }
        Reason::Part(ErrorKind::DivisionByZero, _) => tr("The formula divides by zero."),
        Reason::Part(ErrorKind::Value, Fault::Function(name)) => with(
            tr("The function {name} cannot use one of its values."),
            name,
        ),
        Reason::Part(ErrorKind::Value, Fault::Operator(sign)) => with(
            tr("The operator {name} cannot use one of its values."),
            sign,
        ),
        Reason::Part(ErrorKind::Number, Fault::Function(name)) => with(
            tr("A value of the function {name}, or its result, is out of range."),
            name,
        ),
        Reason::Part(ErrorKind::Number, _) => tr("The result is a number that is out of range."),
        Reason::Part(ErrorKind::NotAvailable, Fault::Function(name)) => {
            with(tr("The function {name} did not find a value."), name)
        }
        Reason::Part(ErrorKind::NotAvailable, _) => tr("The formula has no value for this cell."),
        Reason::Part(ErrorKind::Reference, _) => {
            tr("The formula refers to a cell that does not exist.")
        }
        Reason::Part(..) => tr("The formula cannot be computed."),
    }
}

impl TextEditor {
    /// Whether a cell shows the mark of an error or of a warning.
    pub(super) fn has_message(state: &State, id: NodeId, (row, col): (u32, u32)) -> bool {
        let marked = |cells: &desk_layout::TableLayout| {
            let cell = cells.cells.iter().find(|c| (c.row, c.col) == (row, col));
            cell.is_some_and(|cell| cell.has_message())
        };
        find(&state.layout, id)
            .and_then(|(_, placed)| placed.table.as_deref().map(marked))
            .unwrap_or(false)
    }

    /// What a cell says of the error or of the warning that it shows.
    pub(super) fn message_of(&self, id: NodeId, cell: (u32, u32)) -> Option<String> {
        self.reason_of(id, cell)
            .map(|reason| message(self.writing(), &reason))
    }

    /// Why a cell shows an error or a warning.
    fn reason_of(&self, id: NodeId, cell: (u32, u32)) -> Option<Reason> {
        if !Self::has_message(&self.state.borrow(), id, cell) {
            return None;
        }
        let (table, document) = (self.table_of(id)?, self.document());
        let now = desk_model::table::now();
        document.formula_reason(&table, cell, now, &document.locale())
    }

    /// Answers a press on the mark of an error or of a warning: it selects the
    /// cell and shows the message. Whether it was on one.
    pub(super) fn press_message(&self, id: NodeId, page: usize, x: f32, y: f32) -> bool {
        let pressed = {
            let state = self.state.borrow();
            find(&state.layout, id)
                .filter(|(p, placed)| *p == page && super::tables::shows_cells(placed))
                .and_then(|(_, placed)| {
                    let (x, y) = placed.to_frame(x, y);
                    let table = placed.table.as_ref()?;
                    let cell = table.cells.iter().find(|cell| cell.on_message(x, y))?;
                    Some((cell.row, cell.col))
                })
        };
        let Some(cell) = pressed else {
            return false;
        };
        self.close_cell_editor(true);
        self.select_cell(id, cell);
        self.show_formula_message();
        true
    }

    /// Shows what the selected cell says of its error or of its warning.
    pub fn show_formula_message(&self) {
        let Some(cells) = self.selected_cells() else {
            return;
        };
        let at = cells.focus;
        let shown = self.reason_of(cells.id, at);
        let Some((reason, (x, y, w, h))) = shown.zip(self.cell_over(cells.id, at)) else {
            return;
        };
        let label = gtk::Label::builder()
            .label(linked(self.writing(), &reason))
            .use_markup(true)
            .wrap(true)
            .max_width_chars(36)
            // A name in a file may be of any length.
            .lines(8)
            .ellipsize(gtk::pango::EllipsizeMode::End)
            .margin_start(6)
            .margin_end(6)
            .margin_top(6)
            .margin_bottom(6)
            .build();
        let popover = gtk::Popover::builder()
            .child(&label)
            .css_classes(["desk-formula-message"])
            .build();
        // The name of the cell that brings the error goes to it.
        let (weak, menu) = (self.downgrade(), popover.downgrade());
        label.connect_activate_link(move |_, _| {
            if let Some(menu) = menu.upgrade() {
                menu.popdown();
            }
            if let (Some(editor), Reason::Cell(cell, table)) = (weak.upgrade(), &reason) {
                editor.go_to_cause(cells.id, *cell, table.as_ref());
            }
            glib::Propagation::Stop
        });
        let area = self.view.area();
        popover.set_parent(area);
        popover.set_pointing_to(Some(&gdk::Rectangle::new(
            x as i32, y as i32, w as i32, h as i32,
        )));
        popover.connect_closed(|popover| {
            // The area does not keep it, and takes the keys again.
            let popover = popover.clone();
            glib::idle_add_local_once(move || {
                if let Some(area) = popover.parent() {
                    area.grab_focus();
                    popover.unparent();
                }
            });
        });
        popover.popup();
    }

    /// Selects the cell that a formula of the table `of` names.
    fn go_to_cause(&self, of: NodeId, cell: CellRef, table: Option<&TableName>) {
        let document = self.document();
        let part = named(cell, table);
        let found = document
            .formula_names(of)
            .and_then(|mut names| names.cells(&part));
        if let Some((id, area)) = found {
            self.select_cell(id, (area.row, area.col));
            self.show_in_sight(id, Some((area.row, area.col)));
        }
    }

    /// The result of the formula being edited, or the values of the reference
    /// selected in it, or why it has none. Nothing with no formula open.
    pub fn formula_result(&self) -> Option<Result<String, String>> {
        let editor = self.formula_editor()?;
        let (id, row, col) = editor.cell()?;
        let text = editor.field.text();
        let whole = filled(&text);
        // Nor is there one before every argument is filled.
        let waits = blanks(&text).iter().any(|blank| !blank.optional);
        if waits || whole.trim().is_empty() {
            return Some(Ok(String::new()));
        }
        let writing = self.writing();
        let whole = format!("={}", writing.read(&whole));
        let selected = editor.field.selected_reference();
        let part = selected.and_then(|token| Some(format!("={}", text.get(token.range)?)));
        let document = self.document();
        let result =
            document.formula_result(id, (row, col), &whole, part.as_deref(), &document.locale());
        result.map(|result| result.map_err(|reason| message(writing, &reason)))
    }

    /// The cell whose formula fills the cell in focus with its values, when it
    /// is another one, with its name.
    pub(super) fn filled_from(&self) -> Option<((u32, u32), String)> {
        let cells = self.shown_cells().filter(|_| !self.formula_open())?;
        let table = self.table_of(cells.id)?;
        let (row, col) = cells.focus;
        if !table.cell(row, col).content.is_empty() || table.formulas().next().is_none() {
            return None;
        }
        let source = self.table_values(&table).source(row, col);
        let name = || cell_named(CellRef::new(source.1, source.0), None);
        (source != (row, col)).then(|| (source, name()))
    }

    /// Selects the cell whose formula fills the cell in focus.
    pub fn select_source(&self) {
        if let Some(((cell, _), cells)) = self.filled_from().zip(self.shown_cells()) {
            self.select_cell(cells.id, cell);
            self.focus();
        }
    }
}

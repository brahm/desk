// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The editor of formulas: a bar over the cell, with the formula as text and
//! tokens, and the cells that a click, a drag or a key puts in it (NFOR-01,
//! NFOR-05, NFOR-12, T103-formula-editor).

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use adw::prelude::*;
use desk_layout::PlacedObject;
use desk_model::table::{
    Area, Axis, Blank, CellRef, CellText, Content, Expr, Formula, FunctionInfo, PieceKind, Writing,
    filled, function, functions_of,
};
use desk_model::{FormulaNames, NodeId, Table};
use gtk::{gdk, gio, glib};

use super::TextEditor;
use super::cell_typing::step_of;
use super::formula_functions::Suggestions;
use super::keyboard::{NONBREAKING_SPACE, is_nonbreaking_space};
use super::objects::find;
use super::tables::{CellSelection, cells_rect, shows_cells, typed_link};
use crate::formula_field::{Answers, COLORS, FormulaField, Stands, Token, with_signs};
use crate::function_words::{argument, argument_called};
use crate::i18n::tr;
use crate::reference_tabs::Part;
use crate::surface_comments::Layer;
use crate::text_nav::SpanRect;
use crate::view::ReferenceMark;

/// The room between the editor and the edges of what is in sight, in pixels.
const MARGIN: f64 = 6.0;

/// The most tokens of a formula, whose other names stay as text: each is a
/// widget, and the formula of a file may have thousands.
const MOST_TOKENS: usize = 300;

/// The least width of the formula, in pixels.
const LEAST: i32 = 60;

/// How many frames GTK takes to lay out the formula in its new width.
const LAID_OUT: u32 = 3;

/// Cells that were put in the formula and can still change with the pointer or
/// the keyboard.
#[derive(Clone, Debug)]
struct Picked {
    /// Their reference in the text.
    range: std::ops::Range<usize>,
    cells: CellSelection,
    /// Whether they are whole rows or columns.
    whole: Option<Axis>,
    /// Whether the pointer is choosing them.
    dragging: bool,
    /// Which of the row and the column each end of the reference preserves.
    ways: Vec<(bool, bool)>,
}

impl Picked {
    /// The same place in the text for other cells, with nothing preserved.
    fn moved(self) -> Self {
        let ways = Vec::new();
        Self { ways, ..self }
    }
}

/// The editor of formulas, over its cell.
pub(crate) struct FormulaEditor {
    pub(super) layer: Layer,
    pub(super) bar: gtk::Box,
    /// The functions whose name starts with the one being typed.
    pub(super) suggestions: Suggestions,
    pub(super) field: Rc<FormulaField>,
    cancel: gtk::Button,
    accept: gtk::Button,
    /// The cell whose formula is being edited: its table, row and column.
    cell: Cell<Option<(NodeId, u32, u32)>>,
    /// The formula when the editing began.
    was: RefCell<String>,
    /// How far the handle took it from its place, in pixels.
    moved: Cell<(f64, f64)>,
    /// Whether its height is looked at once the text is laid out.
    sizing: Cell<bool>,
    picked: RefCell<Option<Picked>>,
}

impl FormulaEditor {
    /// The cell whose formula is being edited: its table, row and column.
    pub(super) fn cell(&self) -> Option<(NodeId, u32, u32)> {
        self.cell.get()
    }
}

/// The ends of a reference that names cells, rows or columns.
fn ends(part: &mut Expr) -> Vec<&mut CellRef> {
    match part {
        Expr::Of(_, part) => ends(part),
        Expr::Cell(a) | Expr::Spilled(a) => vec![a],
        Expr::Range(a, b) | Expr::Lines(_, a, b) => vec![a, b],
        _ => Vec::new(),
    }
}

/// Which of the row and the column a reference can preserve: whole columns
/// have no row, and whole rows no column.
fn preserves(part: &Expr) -> (bool, bool) {
    match part {
        Expr::Of(_, part) => preserves(part),
        Expr::Lines(axis, ..) => (*axis == Axis::Rows, *axis == Axis::Columns),
        _ => (true, true),
    }
}

/// Whether a reference is one of a range or of a cell, whose corners can be
/// dragged.
fn has_corners(part: &Expr) -> bool {
    match part {
        Expr::Of(_, part) => has_corners(part),
        Expr::Lines(..) | Expr::Spilled(_) => false,
        _ => true,
    }
}

/// The cells of a reference of the formula, to be changed.
fn picked_from((token, cells, _): (Token, CellSelection, SpanRect)) -> Option<Picked> {
    let Stands::Reference(mut part, _) = token.stands else {
        return None;
    };
    if !has_corners(&part) {
        return None;
    }
    let ways = ends(&mut part).into_iter();
    let ways = ways.map(|end| (end.row_abs, end.col_abs));
    Some(Picked {
        range: token.range,
        cells,
        whole: None,
        dragging: false,
        ways: ways.collect(),
    })
}

/// The next of the four ways to preserve the row and the column of a cell, or
/// the one before (NS-1668): `B2`, `$B$2`, `B$2`, `$B2`.
fn next_way((row, column): (bool, bool), back: bool) -> (bool, bool) {
    let ways = [(false, false), (true, true), (true, false), (false, true)];
    let at = ways.iter().position(|way| *way == (row, column));
    let at = at.unwrap_or(0) + if back { ways.len() - 1 } else { 1 };
    ways[at % ways.len()]
}

/// What a reference needs before it at a place of a formula: nothing after an
/// operator, a comma or a parenthesis, and else a comma inside the parentheses
/// of a function and a `+` elsewhere (AC-12).
fn sign_before(writing: &Writing, text: &str, at: usize) -> &'static str {
    let text = &text[..at];
    let mut functions = Vec::new();
    let mut ends = false;
    for piece in &writing.pieces(text) {
        let part = &text[piece.range.clone()];
        ends = true;
        match &piece.kind {
            PieceKind::Function(_) => {
                functions.push(true);
                ends = false;
            }
            PieceKind::Close => {
                functions.pop();
            }
            PieceKind::Operator(sign) => ends = *sign == "%",
            PieceKind::Other if part == "(" => {
                functions.push(false);
                ends = false;
            }
            PieceKind::Other => ends = !matches!(part, "," | ";" | "\\" | ":" | "{"),
            PieceKind::Reference(_) => {}
        }
    }
    match (ends, functions.last()) {
        (false, _) => "",
        (true, Some(true)) => ",",
        (true, _) => "+",
    }
}

/// How the formula names some cells: by their headers, when the Preferences
/// say so (NFOR-10, NS-0644).
fn named(names: &mut FormulaNames<'_>, part: &Expr) -> Expr {
    if crate::preferences::get().header_labels {
        names.labelled(part)
    } else {
        names.kept(part)
    }
}

/// A part of a formula as it is written.
pub(super) fn written(part: Expr) -> String {
    Formula { expr: part }.to_string().split_off(1)
}

/// The label of a reference: its name with no quotes.
fn label(part: Expr) -> String {
    match part {
        Expr::Header(name) => name,
        Expr::Of(table, part) => format!("{table}{}", label(*part)),
        part => written(part),
    }
}

/// The formula of a cell as the editor writes it, without the `=`.
fn shown(names: &mut FormulaNames<'_>, text: &str) -> String {
    let source = || text.strip_prefix('=').unwrap_or(text).to_owned();
    let Ok(formula) = Formula::parse(text) else {
        return source();
    };
    let each = |names: &mut FormulaNames<'_>, formula: &Formula, by_name: bool| {
        formula.map_references(&mut |table, part| {
            let part = match table {
                Some(table) => Expr::Of(Box::new(table.clone()), Box::new(part.clone())),
                None => part.clone(),
            };
            Some(if by_name {
                named(names, &part)
            } else {
                names.kept(&part)
            })
        })
    };
    let kept = each(names, &formula, false);
    let text = each(names, &formula, true).to_string();
    // A name may read as something else beside what stands around it.
    let read = Formula::parse(&text).map(|formula| each(names, &formula, false));
    let text = if read.as_ref() == Ok(&kept) {
        text
    } else {
        kept.to_string()
    };
    with_signs(&text).split_off(1)
}

/// The table under a point of a page, unless something else covers it.
pub(super) fn table_at(objects: &[PlacedObject], x: f32, y: f32) -> Option<PlacedObject> {
    let on_top = objects
        .iter()
        .rev()
        .find(|placed| placed.contains(x, y, 0.0))?;
    if shows_cells(on_top) {
        return Some(on_top.clone());
    }
    table_at(&on_top.members(), x, y)
}

impl TextEditor {
    /// Whether a formula is being edited.
    pub fn formula_open(&self) -> bool {
        let state = self.state.borrow();
        let editor = state.formula_editor.as_ref();
        editor.is_some_and(|editor| editor.cell.get().is_some())
    }

    /// The editor, while a formula is being edited.
    pub(super) fn formula_editor(&self) -> Option<Rc<FormulaEditor>> {
        let editor = self.state.borrow().formula_editor.clone();
        editor.filter(|editor| editor.cell.get().is_some())
    }

    /// Edits a formula of the selected table over its cell: the one that the
    /// cell has, or `typed` in place of what it holds.
    pub(super) fn edit_formula(&self, (row, col): (u32, u32), typed: Option<&str>) {
        let Some((table, _)) = self.table_selection() else {
            return;
        };
        let id = self.selected_objects()[0];
        let editor = self.ensure_formula_editor();
        let was = match &table.cell(row, col).content {
            Content::Formula(text) => self.formula_shown(id, text),
            _ => String::new(),
        };
        editor.cell.set(Some((id, row, col)));
        editor.moved.set((0.0, 0.0));
        *editor.picked.borrow_mut() = None;
        let text = match typed {
            Some(text) => text.strip_prefix('=').unwrap_or(text),
            None => &was,
        };
        *editor.was.borrow_mut() = was.clone();
        editor.field.set_text(text);
        self.show_formula();
        editor.field.widget().grab_focus();
        self.selection_changed();
    }

    /// How the person writes a formula.
    pub fn writing(&self) -> &'static Writing {
        crate::function_words::writing(&self.locale())
    }

    /// The formula of a cell of a table as the editor writes it.
    fn formula_shown(&self, id: NodeId, text: &str) -> String {
        let document = self.document();
        let names = document.formula_names(id);
        let text = names.map_or_else(|| text.to_owned(), |mut names| shown(&mut names, text));
        self.writing().show(&text)
    }

    /// Makes the editor, the first time.
    fn ensure_formula_editor(&self) -> Rc<FormulaEditor> {
        if let Some(editor) = &self.state.borrow().formula_editor {
            return editor.clone();
        }
        let button = |icon: &str, name: &str, class: &str| {
            let button = gtk::Button::builder()
                .icon_name(icon)
                .tooltip_text(name)
                .css_classes([class])
                .valign(gtk::Align::Center)
                .focus_on_click(false)
                .build();
            crate::formatting::labelled(&button, name);
            button
        };
        let handle = gtk::Image::builder()
            .icon_name("list-drag-handle-symbolic")
            .tooltip_text(tr("Move the Formula Editor"))
            .margin_start(4)
            .margin_end(4)
            .build();
        handle.set_cursor_from_name(Some("grab"));
        let menu = gio::Menu::new();
        menu.append(
            Some(&tr("_Show Formula as Text")),
            Some("formula.show-as-text"),
        );
        menu.append(
            Some(&tr("_Convert Formula to Text in Cell")),
            Some("formula.convert-to-text"),
        );
        let options = gtk::MenuButton::builder()
            .icon_name("desk-function-symbolic")
            .menu_model(&menu)
            .tooltip_text(tr("Formula"))
            .css_classes(["flat"])
            .valign(gtk::Align::Center)
            .build();
        crate::formatting::labelled(&options, &tr("Formula"));
        let field = FormulaField::new(&tr("Formula"));
        let equals = gtk::Label::new(Some("="));
        let cancel = button("window-close-symbolic", &tr("Cancel"), "flat");
        let accept = button("object-select-symbolic", &tr("Accept"), "suggested-action");
        let bar = gtk::Box::builder()
            .spacing(4)
            .css_classes(["formula-editor"])
            .accessible_role(gtk::AccessibleRole::Toolbar)
            .visible(false)
            .build();
        crate::formatting::labelled(&bar, &tr("Formula Editor"));
        bar.append(&handle);
        bar.append(&options);
        bar.append(&equals);
        bar.append(field.widget());
        bar.append(&cancel);
        bar.append(&accept);
        let editor = Rc::new(FormulaEditor {
            layer: Layer::default(),
            suggestions: Suggestions::default(),
            bar,
            field,
            cancel,
            accept,
            cell: Cell::default(),
            was: RefCell::default(),
            moved: Cell::default(),
            sizing: Cell::default(),
            picked: RefCell::default(),
        });
        editor.layer.put(&editor.bar, 0.0, 0.0);
        editor.layer.put(editor.suggestions.widget(), 0.0, 0.0);
        self.lay_over(editor.layer.clone());
        self.connect_formula(&editor, &handle);
        self.state.borrow_mut().formula_editor = Some(editor.clone());
        editor
    }

    fn connect_formula(&self, editor: &Rc<FormulaEditor>, handle: &gtk::Image) {
        let (read, menu, changed) = (self.downgrade(), self.downgrade(), self.downgrade());
        let settled = self.downgrade();
        editor.field.connect(Answers {
            read: Box::new(move |text| {
                read.upgrade()
                    .map_or_else(Vec::new, |this| this.formula_tokens(text))
            }),
            menu: Box::new(move |token| menu.upgrade()?.token_menu(token)),
            changed: Box::new(move || {
                if let Some(this) = changed.upgrade() {
                    this.show_formula();
                    this.formula_changed();
                }
            }),
            settled: Box::new(move |moved| {
                if let Some(this) = settled.upgrade() {
                    // The tokens take another room than what was typed.
                    this.show_formula();
                    // What is selected has a result and a help of its own.
                    if moved && this.formula_open() {
                        this.formula_changed();
                    }
                }
            }),
        });
        let weak = self.downgrade();
        editor.cancel.connect_clicked(move |_| {
            if let Some(this) = weak.upgrade() {
                this.cancel_formula();
            }
        });
        let weak = self.downgrade();
        editor.accept.connect_clicked(move |_| {
            if let Some(this) = weak.upgrade() {
                this.accept_formula();
            }
        });
        // The handle moves with the pointer, so each move is counted from
        // where the last one left it.
        let drag = gtk::GestureDrag::new();
        let weak = self.downgrade();
        drag.connect_drag_update(move |_, dx, dy| {
            if let Some(this) = weak.upgrade()
                && let Some(editor) = this.formula_editor()
            {
                let (x, y) = editor.moved.get();
                editor.moved.set((x + dx, y + dy));
                this.show_formula();
            }
        });
        handle.add_controller(drag);
        let keys = gtk::EventControllerKey::new();
        keys.set_propagation_phase(gtk::PropagationPhase::Capture);
        let weak = self.downgrade();
        keys.connect_key_pressed(move |_, key, _, modifiers| {
            let took = weak
                .upgrade()
                .is_some_and(|this| this.formula_key(key, modifiers));
            if took {
                glib::Propagation::Stop
            } else {
                glib::Propagation::Proceed
            }
        });
        editor.field.widget().add_controller(keys);
        let actions = gio::SimpleActionGroup::new();
        let plain = gio::SimpleAction::new_stateful("show-as-text", None, &false.to_variant());
        let weak = self.downgrade();
        plain.connect_activate(move |action, _| {
            if let Some(editor) = weak.upgrade().and_then(|this| this.formula_editor()) {
                let plain = !editor.field.is_plain();
                editor.field.set_plain(plain);
                action.set_state(&plain.to_variant());
                editor.field.widget().grab_focus();
            }
        });
        actions.add_action(&plain);
        let convert = gio::SimpleAction::new("convert-to-text", None);
        let weak = self.downgrade();
        convert.connect_activate(move |_, _| {
            if let Some(this) = weak.upgrade() {
                this.formula_to_text();
            }
        });
        actions.add_action(&convert);
        editor.bar.insert_action_group("formula", Some(&actions));
    }

    /// The tokens of a formula being edited.
    fn formula_tokens(&self, text: &str) -> Vec<Token> {
        let editor = self.formula_editor();
        let cell = editor.and_then(|editor| editor.cell.get());
        cell.map_or_else(Vec::new, |(id, ..)| self.tokens_of(id, text))
    }

    /// The tokens of a formula of a table, whose equal references have equal
    /// colors.
    fn tokens_of(&self, id: NodeId, text: &str) -> Vec<Token> {
        let document = self.document();
        let Some(mut names) = document.formula_names(id) else {
            return Vec::new();
        };
        let writing = self.writing();
        let mut colors: Vec<(NodeId, Area)> = Vec::new();
        let token = |piece: desk_model::table::FormulaPiece| {
            let range = piece.range;
            Some(match piece.kind {
                PieceKind::Function(name) => {
                    function(&name)?;
                    let written = text.get(range.clone())?.trim_end_matches('(').trim_end();
                    Token {
                        range: range.start..range.start + written.len(),
                        label: writing.name(&name).to_owned(),
                        stands: Stands::Function(name),
                    }
                }
                PieceKind::Reference(part) => {
                    let cells = names.cells(&part)?;
                    let color = colors.iter().position(|known| *known == cells);
                    let color = color.unwrap_or_else(|| {
                        colors.push(cells);
                        colors.len() - 1
                    });
                    Token {
                        range,
                        label: label(named(&mut names, &part)),
                        stands: Stands::Reference(names.kept(&part), color),
                    }
                }
                _ => return None,
            })
        };
        let mut tokens: Vec<Token> = (writing.pieces(text).into_iter())
            .filter_map(token)
            .take(MOST_TOKENS)
            .collect();
        let blank = |(blank, of): (Blank, Option<&'static FunctionInfo>)| Token {
            range: blank.range,
            label: of.map_or_else(
                || blank.name.clone(),
                |of| argument(of, &blank.name).to_owned(),
            ),
            stands: Stands::Blank {
                function: of.map_or("", |of| of.name),
                name: blank.name,
                optional: blank.optional,
            },
        };
        tokens.extend(
            functions_of(writing, text)
                .into_iter()
                .map(blank)
                .take(MOST_TOKENS),
        );
        tokens.sort_by_key(|token| token.range.start);
        tokens
    }

    /// The references of a formula of a table, with the cells that they name
    /// and where those are.
    fn read_cells(&self, id: NodeId, tokens: Vec<Token>) -> Vec<(Token, CellSelection, SpanRect)> {
        let document = self.document();
        let mut names = document.formula_names(id);
        let state = self.state.borrow();
        let cells_of = |token: Token| {
            let Stands::Reference(part, _) = &token.stands else {
                return None;
            };
            let (id, area) = names.as_mut()?.cells(part)?;
            let cells = CellSelection {
                id,
                anchor: (area.row, area.col),
                focus: (area.row_end() - 1, area.col_end() - 1),
            };
            let at = cells_rect(&state.layout, cells)?;
            Some((token, cells, at))
        };
        tokens.into_iter().filter_map(cells_of).collect()
    }

    /// Puts the colors of the references of a formula on their cells, with the
    /// dots that change them while it is edited.
    fn mark_read_cells(&self, id: NodeId, tokens: Vec<Token>, edited: bool) {
        let read = self.read_cells(id, tokens);
        let marks = read.into_iter().filter_map(|(token, _, at)| {
            let Stands::Reference(part, color) = token.stands else {
                return None;
            };
            Some(ReferenceMark {
                at,
                color: COLORS[color % COLORS.len()],
                tint: true,
                handles: edited && has_corners(&part),
            })
        });
        let marks = marks.chain(self.marked_mark());
        self.view.set_reference_marks(marks.collect());
    }

    /// The outline of the cells marked to move.
    fn marked_mark(&self) -> Option<ReferenceMark> {
        self.marked_rect().map(|at| ReferenceMark {
            at,
            color: COLORS[0],
            tint: true,
            handles: false,
        })
    }

    /// Marks the cells that the formula of the selected cell reads, as iWork
    /// does before it is edited (PS-2599).
    pub(super) fn show_read_cells(&self) {
        if self.formula_open() || self.show_chart_references() {
            return;
        }
        let cell = self.selected_cells().zip(self.table_areas(false));
        let formula = cell.and_then(|(cells, (table, areas))| {
            let (row, col) = cells.focus;
            if areas[..] != [table.span(row, col)] {
                return None;
            }
            match &table.cell(row, col).content {
                Content::Formula(text) => Some((cells.id, text.clone())),
                _ => None,
            }
        });
        match formula {
            Some((id, text)) => {
                let tokens = self.tokens_of(id, &self.writing().show(&text));
                self.mark_read_cells(id, tokens, false);
            }
            None => (self.view).set_reference_marks(self.marked_mark().into_iter().collect()),
        }
    }

    /// Puts the editor over its cell, inside what is in sight, and the colors
    /// of the references on their cells.
    pub(super) fn show_formula(&self) {
        let Some(editor) = self.formula_editor() else {
            return;
        };
        let Some((id, row, col)) = editor.cell.get() else {
            return;
        };
        self.suggest_functions();
        let at = {
            let state = self.state.borrow();
            let cells = CellSelection {
                id,
                anchor: (row, col),
                focus: (row, col),
            };
            cells_rect(&state.layout, cells)
        };
        self.mark_read_cells(id, editor.field.tokens(), true);
        let place = at.and_then(|at| {
            let corner = self
                .view
                .to_area_rect(at.page, (at.x0, at.y0), (at.x1, at.y1));
            corner.filter(|_| self.view.pages_in_sight().contains(&at.page))
        });
        let Some((x, y, _, h)) = place else {
            editor.bar.set_visible(false);
            editor.suggestions.widget().set_visible(false);
            return;
        };
        editor.bar.set_visible(true);
        let (left, top, width, height) = self.view.sight();
        let field = editor.field.widget();
        field.set_width_request(LEAST);
        let others = editor.bar.measure(gtk::Orientation::Horizontal, -1).1 - LEAST;
        let room = (width - 2.0 * MARGIN) as i32 - others;
        field.set_width_request(editor.field.width().clamp(LEAST, room.max(LEAST)));
        let wide = f64::from(editor.bar.measure(gtk::Orientation::Horizontal, -1).1);
        let tall = f64::from(
            editor
                .bar
                .measure(gtk::Orientation::Vertical, wide as i32)
                .1,
        );
        let (dx, dy) = editor.moved.get();
        let inside = |at: f64, size: f64, start: f64, length: f64| {
            at.min(start + length - size - MARGIN).max(start + MARGIN)
        };
        let x = inside(x + dx, wide, left, width);
        let y = inside(y + (h - tall) / 2.0 + dy, tall, top, height);
        editor.layer.move_(&editor.bar, x, y);
        // Under the editor, or over it with no room there.
        let strip = editor.suggestions.widget();
        strip.set_visible(editor.suggestions.any());
        let size = |side| f64::from(strip.measure(side, -1).1);
        let high = size(gtk::Orientation::Vertical);
        let under = y + tall + MARGIN;
        let under = if under + high <= top + height {
            under
        } else {
            y - high - MARGIN
        };
        let across = inside(x, size(gtk::Orientation::Horizontal), left, width);
        editor.layer.move_(strip, across, under);
        self.show_whole_formula(&editor);
    }

    /// Puts the editor again when its text took another height: GTK knows
    /// that of a text only once it has laid it out in its new width.
    fn show_whole_formula(&self, editor: &Rc<FormulaEditor>) {
        if editor.sizing.replace(true) {
            return;
        }
        let (this, held) = (self.downgrade(), Rc::downgrade(editor));
        let frames = Cell::new(0);
        editor.bar.add_tick_callback(move |bar, _| {
            let Some((this, editor)) = this.upgrade().zip(held.upgrade()) else {
                return glib::ControlFlow::Break;
            };
            frames.set(frames.get() + 1);
            if frames.get() < LAID_OUT {
                return glib::ControlFlow::Continue;
            }
            editor.sizing.set(false);
            editor.field.widget().queue_resize();
            let wide = bar.measure(gtk::Orientation::Horizontal, -1).1;
            let tall = bar.measure(gtk::Orientation::Vertical, wide).1;
            if tall != bar.height() {
                this.show_formula();
            }
            glib::ControlFlow::Break
        });
    }

    /// Takes the editor away, with what it shows on the cells.
    fn hide_formula(&self, editor: &FormulaEditor) {
        editor.cell.set(None);
        *editor.picked.borrow_mut() = None;
        editor.bar.set_visible(false);
        editor.suggestions.hide();
        self.show_read_cells();
    }

    /// Puts the formula in its cell, as one step.
    pub(super) fn finish_formula(&self) {
        let Some(editor) = self.formula_editor() else {
            return;
        };
        let Some((id, row, col)) = editor.cell.get() else {
            return;
        };
        let text = filled(&editor.field.text());
        let same = *editor.was.borrow() == text;
        self.hide_formula(&editor);
        if !same && self.selected_objects() == [id] {
            let locale = self.locale();
            let text = match text.trim() {
                "" => String::new(),
                _ => {
                    let text = self.writing().read(&text);
                    self.document().typed_formula(id, &format!("={text}"))
                }
            };
            self.change_table("Typing", |table, _| {
                table.type_text(row, col, &text, &locale);
                table.cell_mut(row, col).link = typed_link(&text);
            });
        }
        self.formula_changed();
        self.selection_changed();
    }

    /// Saves the formula and leaves the cell selected, as Accept does.
    pub fn accept_formula(&self) {
        self.finish_formula();
        self.focus();
    }

    /// Leaves the cell as it was, as Cancel does.
    pub fn cancel_formula(&self) {
        self.drop_formula();
        self.focus();
    }

    /// Leaves the formula being edited without saving it.
    pub(super) fn drop_formula(&self) {
        if let Some(editor) = self.formula_editor() {
            self.hide_formula(&editor);
            self.formula_changed();
            self.selection_changed();
        }
    }

    /// Leaves in the cell the text of the formula being edited, without the
    /// `=`, as text (NS-0730).
    pub fn formula_to_text(&self) {
        let Some(editor) = self.formula_editor() else {
            return;
        };
        let Some((id, row, col)) = editor.cell.get() else {
            return;
        };
        let text = filled(&editor.field.text());
        self.hide_formula(&editor);
        if self.selected_objects() == [id] {
            self.change_table("Convert Formula to Text", |table, _| {
                let text = desk_model::RichText::from_plain(&text);
                table.set_content(row, col, Content::Text(text));
            });
        }
        self.formula_changed();
        self.selection_changed();
        self.focus();
    }

    /// Edits what the selected cell has as a formula, or turns the formula
    /// being edited into text (NS-0737, NS-1630, NS-1631).
    pub fn edit_as_formula(&self) {
        if self.formula_open() {
            self.formula_to_text();
            return;
        }
        self.close_cell_editor(true);
        let source = self.cell_source().unwrap_or_default();
        let source = source.strip_prefix('=').unwrap_or(&source).to_owned();
        self.edit_cell(Some(&format!("={source}")));
    }

    /// The content of the cell in focus as the formula bar shows it: the formula
    /// being edited, that of the cell, or the text that it holds. None with no
    /// cell in focus.
    pub fn cell_source(&self) -> Option<String> {
        self.cell_in_bar().map(|(text, _)| text)
    }

    /// The same, with the name of the cell whose formula it is when that one
    /// fills the cell in focus with its values (T109-formula-errors AC-12).
    pub fn cell_in_bar(&self) -> Option<(String, Option<String>)> {
        if let Some(editor) = self.formula_editor() {
            let text = self.with_arguments(&editor.field.text(), argument);
            return Some((format!("={text}"), None));
        }
        let cells = self.shown_cells()?;
        let table = self.table_of(cells.id)?;
        let ((row, col), source) = match self.filled_from() {
            Some((at, name)) => (at, Some(name)),
            None => (cells.focus, None),
        };
        let text = match &table.cell(row, col).content {
            Content::Formula(text) => format!("={}", self.formula_shown(cells.id, text)),
            _ => table.source_text(row, col, &self.locale()),
        };
        Some((text, source))
    }

    /// A formula being typed with other names for its arguments still to fill,
    /// which `name` gives.
    fn with_arguments(
        &self,
        text: &str,
        name: impl for<'a> Fn(&FunctionInfo, &'a str) -> &'a str,
    ) -> String {
        let mut out = text.to_owned();
        for (blank, of) in functions_of(self.writing(), text).into_iter().rev() {
            let of = of.map_or(blank.name.as_str(), |of| name(of, &blank.name));
            out.replace_range(blank.inside(), of);
        }
        out
    }

    /// Takes what is typed in the formula bar: a formula goes on in the editor
    /// over the cell, and anything else waits for [`Self::enter_in_cell`].
    pub fn type_in_bar(&self, text: &str) {
        let Some(formula) = text.strip_prefix('=') else {
            self.drop_formula();
            return;
        };
        match self.formula_editor() {
            Some(editor) => {
                let all = 0..editor.field.text().len();
                let formula = self.with_arguments(formula, argument_called);
                editor.field.splice(all, &formula);
            }
            None => self.edit_cell(Some(text)),
        }
    }

    /// Puts a text typed in the formula bar in the cell in focus, or saves the
    /// formula being edited.
    pub fn enter_in_cell(&self, text: &str) {
        if self.formula_open() {
            self.finish_formula();
            return;
        }
        let same = self.cell_source().is_none_or(|source| source == text);
        if !same && !self.refuse_if_locked() {
            let locale = self.locale();
            self.change_table("Typing", |table, cells| {
                let (row, col) = cells.focus;
                table.type_text(row, col, text, &locale);
                table.cell_mut(row, col).link = typed_link(text);
            });
        }
    }

    /// Calls `f` when the formula being edited changes, starts or ends.
    pub fn connect_formula_changed(&self, f: impl Fn() + 'static) {
        self.state.borrow_mut().on_formula.push(Rc::new(f));
    }

    fn formula_changed(&self) {
        let callbacks = self.state.borrow().on_formula.clone();
        for callback in callbacks {
            callback();
        }
    }

    /// Goes back in the steps of the formula being edited, or forward again.
    /// Whether one is.
    pub(super) fn undo_in_formula(&self, back: bool) -> bool {
        let editor = self.formula_editor();
        if let Some(editor) = &editor {
            *editor.picked.borrow_mut() = None;
            editor.field.undo(back);
        }
        editor.is_some()
    }

    /// Gives the keyboard to the formula being edited.
    pub fn focus_formula(&self) {
        if let Some(editor) = self.formula_editor() {
            editor.field.widget().grab_focus();
        }
    }

    /// Types in the formula being edited. Whether one is.
    pub fn type_in_formula(&self, text: &str) -> bool {
        let editor = self.formula_editor();
        if let Some(editor) = &editor {
            editor.field.type_text(text);
            editor.field.widget().grab_focus();
        }
        editor.is_some()
    }

    /// Puts some cells in the formula: in place of what is selected or of the
    /// ones that are still being chosen, or at the cursor (AC-11, AC-12).
    /// With `last`, they take the place of those, and keep what it preserves.
    fn pick_cells(
        &self,
        cells: CellSelection,
        whole: Option<Axis>,
        dragging: bool,
        last: Option<Picked>,
    ) {
        let Some(editor) = self.formula_editor() else {
            return;
        };
        let (Some((of, row, col)), Some(table)) = (editor.cell.get(), self.table_of(cells.id))
        else {
            return;
        };
        let area = cells.area(&table);
        // A cell that reads itself computes nothing.
        if whole.is_none() && (cells.id, area) == (of, table.span(row, col)) {
            return;
        }
        let ways = last.as_ref().map_or(Vec::new(), |last| last.ways.clone());
        let document = self.document();
        let Some(reference) = document.formula_names(of).and_then(|mut names| {
            let mut part = names.naming(cells.id, area, whole)?;
            for (at, end) in ends(&mut part).into_iter().enumerate() {
                if let Some(way) = ways.get(at).or(ways.last()) {
                    (end.row_abs, end.col_abs) = *way;
                }
            }
            Some(written(named(&mut names, &part)))
        }) else {
            self.view.area().error_bell();
            return;
        };
        let selected = editor.field.selected();
        let range = match last {
            Some(last) => editor.field.splice(last.range, &reference),
            None if !selected.is_empty() => editor.field.splice(selected, &reference),
            None => {
                let sign = self.sign_at(&editor.field.text(), selected.start);
                let put = editor.field.splice(selected, &format!("{sign}{reference}"));
                put.start + sign.len()..put.end
            }
        };
        *editor.picked.borrow_mut() = Some(Picked {
            range,
            cells,
            whole,
            dragging,
            ways,
        });
        editor.field.widget().grab_focus();
    }

    /// What a reference or a function needs before it at a place of a formula.
    pub(super) fn sign_at(&self, text: &str, at: usize) -> &'static str {
        let writing = self.writing();
        match sign_before(writing, text, at) {
            // A decimal comma leaves the semicolon for the arguments
            // (PS-2597).
            "," if writing.separator() == ';' => ";",
            sign => sign,
        }
    }

    /// The cells that the keyboard and Shift go on from: those just put, or
    /// those of the reference that is selected.
    fn picked_cells(&self, editor: &FormulaEditor) -> Option<Picked> {
        self.live_pick(editor).or_else(|| {
            let (of, ..) = editor.cell.get()?;
            let token = editor.field.selected_reference()?;
            self.read_cells(of, vec![token]).pop().and_then(picked_from)
        })
    }

    /// The reference whose dot is at a point of a page, with the opposite
    /// corner of its cells as the one that stays.
    fn picked_by_dot(&self, editor: &FormulaEditor, page: usize, x: f32, y: f32) -> Option<Picked> {
        let (of, ..) = editor.cell.get()?;
        let reach = 8.0 / self.view.scale();
        let (x, y) = (f64::from(x), f64::from(y));
        let near = |cx: f64, cy: f64| (x - cx).hypot(y - cy) <= reach;
        let read = self.read_cells(of, editor.field.tokens());
        read.into_iter().rev().find_map(|(token, mut cells, at)| {
            if at.page != page {
                return None;
            }
            if near(at.x0, at.y0) {
                std::mem::swap(&mut cells.anchor, &mut cells.focus);
            } else if !near(at.x1, at.y1) {
                return None;
            }
            picked_from((token, cells, at))
        })
    }

    /// The cells just put, while the cursor is still right after them.
    fn live_pick(&self, editor: &FormulaEditor) -> Option<Picked> {
        let cursor = editor.field.selected();
        let picked = editor.picked.borrow().clone();
        picked.filter(|picked| cursor == (picked.range.end..picked.range.end))
    }

    /// Answers a press on the canvas while a formula is edited: one on a cell,
    /// or on a letter or number of its table, puts it in the formula. Whether
    /// it did.
    pub(super) fn press_for_formula(&self, page: usize, x: f32, y: f32, shift: bool) -> bool {
        let Some(editor) = self.formula_editor() else {
            return false;
        };
        let Some((id, ..)) = editor.cell.get() else {
            return false;
        };
        if let Some(picked) = self.picked_by_dot(&editor, page, x, y) {
            *editor.picked.borrow_mut() = Some(Picked {
                dragging: true,
                ..picked
            });
            return true;
        }
        let (id, cell, whole) = match self.bar_at(page, x, y) {
            Some(Part::Column(at) | Part::ColumnMenu(at) | Part::ColumnEdge(at)) => {
                (id, (0, at), Some(Axis::Columns))
            }
            Some(Part::Row(at) | Part::RowMenu(at) | Part::RowEdge(at)) => {
                (id, (at, 0), Some(Axis::Rows))
            }
            _ => {
                let state = self.state.borrow();
                let objects = state.layout.pages.get(page).map(|page| &page.objects);
                let placed = objects.and_then(|objects| table_at(objects, x, y));
                let found = placed.and_then(|placed| {
                    let (x, y) = placed.to_frame(x, y);
                    Some((placed.object.id, placed.table.as_ref()?.cell_at(x, y)?))
                });
                let Some((id, cell)) = found else {
                    return false;
                };
                (id, cell, None)
            }
        };
        let Some(table) = self.table_of(id) else {
            return false;
        };
        let last = self
            .picked_cells(&editor)
            .filter(|last| shift && last.cells.id == id && last.whole == whole);
        let start = last.as_ref().map_or(cell, |last| last.cells.anchor);
        let cells = stretched(&table, id, start, cell, whole);
        self.pick_cells(cells, whole, true, last);
        true
    }

    /// The cell of a table under a point of the area, or the nearest one past
    /// its edge.
    pub(super) fn cell_of_table_under(&self, id: NodeId, x: f64, y: f64) -> Option<(u32, u32)> {
        let state = self.state.borrow();
        let (page, placed) = find(&state.layout, id)?;
        let (x, y) = self.view.point_under(page, x, y)?;
        let (x, y) = placed.to_frame(x as f32, y as f32);
        let table = placed.table.as_ref()?;
        let inside = |at: f32, size: f32| at.clamp(0.0, (size - 0.5).max(0.0));
        table.cell_at(inside(x, table.width()), inside(y, table.height()))
    }

    /// Follows the pointer while it chooses cells for the formula. Whether it
    /// does.
    pub(super) fn drag_for_formula(&self, x: f64, y: f64) -> bool {
        let Some(editor) = self.formula_editor() else {
            return false;
        };
        let picked = editor.picked.borrow().clone();
        let Some(picked) = picked.filter(|picked| picked.dragging) else {
            return false;
        };
        let id = picked.cells.id;
        if let (Some(at), Some(table)) = (self.cell_of_table_under(id, x, y), self.table_of(id)) {
            let start = picked.cells.anchor;
            let cells = stretched(&table, id, start, at, picked.whole);
            if cells != picked.cells {
                self.pick_cells(cells, picked.whole, true, Some(picked));
            }
        }
        true
    }

    /// Ends the choice of cells with the pointer.
    pub(super) fn end_formula_drag(&self) {
        if let Some(editor) = self.formula_editor()
            && let Some(picked) = editor.picked.borrow_mut().as_mut()
        {
            picked.dragging = false;
        }
    }

    /// Answers a key of the formula being edited. Whether it took it.
    pub(crate) fn formula_key(&self, key: gdk::Key, modifiers: gdk::ModifierType) -> bool {
        let Some(editor) = self.formula_editor() else {
            return false;
        };
        if !editor.field.widget().is_focus() {
            return false;
        }
        if is_nonbreaking_space(key, modifiers) {
            return self.type_in_formula(NONBREAKING_SPACE);
        }
        let shift = modifiers.contains(gdk::ModifierType::SHIFT_MASK);
        let control = modifiers.contains(gdk::ModifierType::CONTROL_MASK);
        let alt = modifiers.contains(gdk::ModifierType::ALT_MASK);
        let rtl = editor
            .cell
            .get()
            .and_then(|(id, ..)| self.table_of(id))
            .is_some_and(|table| table.options.right_to_left);
        if !control && !alt && self.function_key(&editor, key) {
            return true;
        }
        match key {
            gdk::Key::Escape => self.cancel_formula(),
            gdk::Key::Return | gdk::Key::KP_Enter if alt => {
                return self.type_in_formula("\n");
            }
            gdk::Key::Return | gdk::Key::KP_Enter if control => self.accept_formula(),
            gdk::Key::Tab | gdk::Key::KP_Tab if control && !shift => {
                return self.type_in_formula("\t");
            }
            gdk::Key::Return
            | gdk::Key::KP_Enter
            | gdk::Key::Tab
            | gdk::Key::KP_Tab
            | gdk::Key::ISO_Left_Tab
                if !control && !alt =>
            {
                self.accept_formula();
                if let (Some(step), Some(cells)) = (step_of(key, shift, rtl), self.selected_cells())
                {
                    self.move_cells(cells, step, false);
                }
            }
            gdk::Key::Page_Up | gdk::Key::KP_Page_Up if control && alt => {
                self.pick_in_other_table(&editor, true);
            }
            gdk::Key::Page_Down | gdk::Key::KP_Page_Down if control && alt => {
                self.pick_in_other_table(&editor, false);
            }
            _ if alt && !control && self.pick_by_key(&editor, key, shift, rtl) => {}
            gdk::Key::k | gdk::Key::K if alt && !control => self.preserve_ends(&editor, shift),
            gdk::Key::k | gdk::Key::K if control && !alt => {
                self.preserve_next(&editor, shift);
            }
            gdk::Key::z | gdk::Key::Z if control && !alt => {
                self.undo_in_formula(!shift);
            }
            gdk::Key::y if control && !alt && !shift => {
                self.undo_in_formula(false);
            }
            gdk::Key::Menu => return editor.field.open_menu(),
            gdk::Key::F10 if shift => return editor.field.open_menu(),
            _ => return false,
        }
        true
    }

    /// Puts in the formula the cell that a key goes to, from the ones just put
    /// or from the cell of the formula (AC-14). Whether the key is one of
    /// those.
    fn pick_by_key(&self, editor: &FormulaEditor, key: gdk::Key, shift: bool, rtl: bool) -> bool {
        let Some((of, row, col)) = editor.cell.get() else {
            return false;
        };
        let last = self.picked_cells(editor);
        let own = CellSelection {
            id: of,
            anchor: (row, col),
            focus: (row, col),
        };
        let from = last.as_ref().map_or(own, |last| last.cells);
        let Some(table) = self.table_of(from.id) else {
            return false;
        };
        let Some(mut to) = cell_by_key(&table, from.focus, key, rtl) else {
            return false;
        };
        let ranged = shift && last.is_some();
        if !ranged && from.id == of && to == (row, col) {
            // The keys go past the cell of the formula, which it cannot name.
            to = cell_by_key(&table, to, key, rtl).unwrap_or(to);
            if to == (row, col) {
                return true;
            }
        }
        let start = if ranged { from.anchor } else { to };
        let cells = CellSelection {
            id: from.id,
            anchor: start,
            focus: to,
        };
        // Another cell is a new reference, with nothing preserved.
        let last = last.map(|last| if ranged { last } else { last.moved() });
        self.pick_cells(cells, None, false, last);
        self.show_in_sight(from.id, Some(to));
        true
    }

    /// Puts in the formula the cell at the same place of the next table of the
    /// sheet, or of the one before (NS-1665).
    fn pick_in_other_table(&self, editor: &FormulaEditor, back: bool) {
        let Some((of, row, col)) = editor.cell.get() else {
            return;
        };
        let last = self.picked_cells(editor);
        let (id, at) = last
            .as_ref()
            .map_or((of, (row, col)), |last| (last.cells.id, last.cells.focus));
        let tables: Vec<NodeId> = {
            let state = self.state.borrow();
            let page = find(&state.layout, id).and_then(|(page, _)| state.layout.pages.get(page));
            let mut tables = Vec::new();
            for placed in page.iter().flat_map(|page| &page.objects) {
                add_tables(placed, &mut tables);
            }
            tables
        };
        let Some(place) = tables.iter().position(|table| *table == id) else {
            return;
        };
        let next = place + if back { tables.len() - 1 } else { 1 };
        let next = tables[next % tables.len()];
        let Some(table) = self.table_of(next).filter(|_| next != id) else {
            return;
        };
        let at = (at.0.min(table.rows() - 1), at.1.min(table.cols() - 1));
        let cells = CellSelection {
            id: next,
            anchor: at,
            focus: at,
        };
        self.pick_cells(cells, None, false, last.map(Picked::moved));
        self.show_in_sight(next, Some(at));
    }

    /// The reference that the keys and the menu change: the one selected, or
    /// the one right before the cursor.
    fn reference_to_change(&self, editor: &FormulaEditor) -> Option<(Token, Expr)> {
        let selected = editor.field.selected();
        let mut tokens = editor.field.tokens().into_iter();
        let token = tokens.find(|token| {
            token.range == selected || (selected.is_empty() && token.range.end == selected.end)
        })?;
        match token.stands.clone() {
            Stands::Reference(part, _) => Some((token, part)),
            Stands::Function(_) | Stands::Blank { .. } => None,
        }
    }

    /// Writes a reference again in the place of a token, which is selected.
    fn rewrite(&self, editor: &FormulaEditor, token: &Token, part: &Expr) {
        let Some((of, ..)) = editor.cell.get() else {
            return;
        };
        let document = self.document();
        let text = document
            .formula_names(of)
            .map(|mut names| written(named(&mut names, part)));
        if let Some(text) = text {
            let put = editor.field.splice(token.range.clone(), &text);
            editor.field.select(put);
            editor.field.widget().grab_focus();
        }
    }

    /// Goes to the next way to preserve the row and the column of a reference,
    /// or to the one before (AC-15).
    fn preserve_next(&self, editor: &FormulaEditor, back: bool) {
        let Some((token, mut part)) = self.reference_to_change(editor) else {
            return;
        };
        let (rows, columns) = preserves(&part);
        let mut way = None;
        for end in ends(&mut part) {
            let now = (end.row_abs, end.col_abs);
            // Whole rows have two ways, and so have whole columns.
            let next = match (rows, columns) {
                (true, true) => *way.get_or_insert_with(|| next_way(now, back)),
                (true, false) => *way.get_or_insert((!now.0, now.1)),
                _ => *way.get_or_insert((now.0, !now.1)),
            };
            (end.row_abs, end.col_abs) = next;
        }
        self.rewrite(editor, &token, &part);
    }

    /// Goes through the ways to preserve the start and the end of a range, one
    /// after the other (NS-1669).
    fn preserve_ends(&self, editor: &FormulaEditor, back: bool) {
        let Some((token, mut part)) = self.reference_to_change(editor) else {
            return;
        };
        let (rows, columns) = preserves(&part);
        let mut ends = ends(&mut part);
        let kept = |end: &CellRef| (end.row_abs || !rows) && (end.col_abs || !columns);
        let all: Vec<bool> = ends.iter().map(|end| kept(end)).collect();
        // None, the start, the end and both, in turns.
        let next: &[bool] = match (&all[..], back) {
            ([false, false], false) | ([false, true], true) => &[true, false],
            ([true, false], false) | ([true, true], true) => &[false, true],
            ([false, true], false) | ([false, false], true) => &[true, true],
            ([true, true], false) | ([true, false], true) => &[false, false],
            ([one], _) => &[!one],
            _ => return,
        };
        for (end, keep) in ends.iter_mut().zip(next) {
            if rows {
                end.row_abs = *keep;
            }
            if columns {
                end.col_abs = *keep;
            }
        }
        drop(ends);
        self.rewrite(editor, &token, &part);
    }

    /// What the arrow of a token opens: the ways to preserve a reference, the
    /// help of a function (AC-9, AC-10), or the values of an argument.
    pub(super) fn token_menu(&self, token: &Token) -> Option<gtk::Popover> {
        let part = match &token.stands {
            Stands::Reference(part, _) => part,
            Stands::Function(name) => {
                return Some(crate::functions_pane::popover(
                    function(name)?,
                    &self.locale(),
                ));
            }
            Stands::Blank {
                function: of, name, ..
            } => return self.choices_menu(token, function(of)?.choices(name)),
        };
        let mut part = part.clone();
        let (rows, columns) = preserves(&part);
        let now: Vec<(bool, bool)> = ends(&mut part)
            .iter()
            .map(|end| (end.row_abs, end.col_abs))
            .collect();
        let actions = gio::SimpleActionGroup::new();
        let menu = gio::Menu::new();
        for (at, (row, column)) in now.iter().enumerate() {
            let section = gio::Menu::new();
            for (name, label, is, can, of_row) in [
                ("row", tr("Preserve Row"), *row, rows, true),
                ("column", tr("Preserve Column"), *column, columns, false),
            ] {
                let id = format!("{name}{at}");
                let action = gio::SimpleAction::new_stateful(&id, None, &(can && is).to_variant());
                action.set_enabled(can);
                let (weak, part, token) = (self.downgrade(), part.clone(), token.clone());
                action.connect_activate(move |_, _| {
                    let mut part = part.clone();
                    if let Some(end) = ends(&mut part).into_iter().nth(at) {
                        if of_row {
                            end.row_abs = !end.row_abs;
                        } else {
                            end.col_abs = !end.col_abs;
                        }
                    }
                    // After the menu closes: its token goes away.
                    let (weak, token) = (weak.clone(), token.clone());
                    glib::idle_add_local_once(move || {
                        let this = weak.upgrade();
                        if let Some((this, editor)) =
                            this.and_then(|this| Some((this.clone(), this.formula_editor()?)))
                        {
                            this.rewrite(&editor, &token, &part);
                        }
                    });
                });
                actions.add_action(&action);
                section.append(Some(&label), Some(&format!("token.{id}")));
            }
            let title = match (now.len(), at) {
                (1, _) => None,
                (_, 0) => Some(tr("Start")),
                _ => Some(tr("End")),
            };
            menu.append_section(title.as_deref(), &section);
        }
        let popover = gtk::PopoverMenu::from_model(Some(&menu));
        popover.insert_action_group("token", Some(&actions));
        Some(popover.upcast())
    }
}

/// The tables of an object, or of those of a group.
fn add_tables(placed: &PlacedObject, out: &mut Vec<NodeId>) {
    if shows_cells(placed) {
        out.push(placed.object.id);
    }
    for member in placed.members() {
        add_tables(&member, out);
    }
}

/// The cells from one to another, or their whole rows or columns.
fn stretched(
    table: &Table,
    id: NodeId,
    from: (u32, u32),
    to: (u32, u32),
    whole: Option<Axis>,
) -> CellSelection {
    let (anchor, focus) = match whole {
        None => (from, to),
        Some(Axis::Columns) => ((0, from.1), (table.rows() - 1, to.1)),
        Some(Axis::Rows) => ((from.0, 0), (to.0, table.cols() - 1)),
    };
    CellSelection { id, anchor, focus }
}

/// The cell that a key goes to with Alt, from another one (NS-1633, NS-1664):
/// the next one, or the first and the last of the row and of the column that
/// are no headers.
fn cell_by_key(
    table: &Table,
    (row, col): (u32, u32),
    key: gdk::Key,
    rtl: bool,
) -> Option<(u32, u32)> {
    let span = table.span(row, col);
    let (left, right) = (
        (row, span.col.checked_sub(1)),
        (row, Some(span.col_end()).filter(|c| *c < table.cols())),
    );
    let (before, after) = if rtl { (right, left) } else { (left, right) };
    let to = match key {
        gdk::Key::Left | gdk::Key::KP_Left => (row, before.1.unwrap_or(col)),
        gdk::Key::Right | gdk::Key::KP_Right => (row, after.1.unwrap_or(col)),
        gdk::Key::Up | gdk::Key::KP_Up => (span.row.saturating_sub(1), col),
        gdk::Key::Down | gdk::Key::KP_Down => (span.row_end().min(table.rows() - 1), col),
        gdk::Key::Home | gdk::Key::KP_Home => (row, table.header_cols().min(table.cols() - 1)),
        gdk::Key::End | gdk::Key::KP_End => (row, table.cols() - 1),
        gdk::Key::Page_Up | gdk::Key::KP_Page_Up => (table.body_start(), col),
        gdk::Key::Page_Down | gdk::Key::KP_Page_Down => (
            table.body_end().saturating_sub(1).max(table.body_start()),
            col,
        ),
        _ => return None,
    };
    let to = table.span(to.0.min(table.rows() - 1), to.1);
    Some((to.row, to.col))
}

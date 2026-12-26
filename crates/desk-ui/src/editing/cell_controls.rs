// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The controls in the cells of a spreadsheet: checkboxes and stars, which
//! a click or a key changes, and the slider, the buttons or the menu beside
//! the selected cell (T088, T089, B-122-cell-formats AC-19 to AC-23).

use std::cell::{Cell, RefCell};
use std::sync::Arc;

use desk_layout::CellMark;
use desk_model::table::{
    Area, Choice, Choices, Content, Dial, Format, MOST_CHOICES, MOST_STARS, Num, Value,
};
use desk_model::{NodeId, ObjectKind, RichText, Table};
use gtk::prelude::*;
use gtk::{gio, glib};

use super::TextEditor;
use super::cell_typing::cell_to_type_in;
use super::objects::find;
use crate::i18n::{n_, tr};
use crate::surface_comments::Layer;

/// The name of the changes of a control in the history.
const NAME: &str = "Change Value";

/// The room between the cell and its control, in pixels: the button that
/// fills other cells is on the edge.
const BESIDE: f64 = 8.0;

/// The width of the slider, in pixels.
const SLIDER: i32 = 160;

/// The items that a pop-up menu starts with in empty cells.
const SAMPLES: usize = 3;

type ModelCell = desk_model::table::Cell<RichText>;

/// The control beside the selected cell.
pub(super) struct CellControl {
    layer: Layer,
    pill: gtk::Box,
    slider: gtk::Scale,
    less: gtk::Button,
    more: gtk::Button,
    open: gtk::Button,
    /// The cell that it changes.
    of: Cell<Option<(NodeId, (u32, u32))>>,
    /// Whether the slider is being set, and not moved by the user.
    updating: Cell<bool>,
    /// Whether the next move of the slider joins the last, in one drag.
    joins: Cell<bool>,
    /// The rating that the decimal point was typed on: the 5 after it says
    /// what the point did already.
    half: Cell<Option<(NodeId, (u32, u32))>>,
    choices: RefCell<Option<Arc<Choices>>>,
}

impl Default for CellControl {
    fn default() -> Self {
        let button = |icon: &str, name: &str| {
            let button = gtk::Button::builder()
                .icon_name(icon)
                .tooltip_text(tr(name))
                .css_classes(["flat", "circular"])
                .focus_on_click(false)
                .build();
            crate::formatting::labelled(&button, &tr(name));
            button
        };
        let slider = gtk::Scale::with_range(gtk::Orientation::Horizontal, 0.0, 1.0, 1.0);
        slider.set_width_request(SLIDER);
        crate::formatting::labelled(&slider, &tr("Value"));
        let less = button("list-remove-symbolic", n_("Decrease Value"));
        let more = button("list-add-symbolic", n_("Increase Value"));
        let open = button("pan-down-symbolic", n_("Choose Value"));
        let pill = gtk::Box::builder()
            .css_classes(["osd", "toolbar", "desk-osd-pill"])
            .visible(false)
            .build();
        for child in [slider.upcast_ref::<gtk::Widget>(), less.upcast_ref()] {
            pill.append(child);
        }
        pill.append(&more);
        pill.append(&open);
        let layer = Layer::default();
        layer.put(&pill, 0.0, 0.0);
        Self {
            layer,
            pill,
            slider,
            less,
            more,
            open,
            of: Cell::default(),
            updating: Cell::default(),
            joins: Cell::default(),
            half: Cell::default(),
            choices: RefCell::default(),
        }
    }
}

/// The value that a cell holds itself.
fn value_of(cell: &ModelCell) -> Value {
    cell.content.constant().unwrap_or(Value::Empty)
}

/// The stars of a rating.
fn stars(cell: &ModelCell) -> Option<f64> {
    let rating = cell.format == Format::Rating;
    rating.then(|| value_of(cell).to_number().ok()).flatten()
}

/// What a control says of its cell to the screen reader; none for a value
/// that shows as text.
pub(super) fn spoken(format: &Format, value: &Value) -> Option<String> {
    match (format, value) {
        (Format::Checkbox, Value::Bool(true)) => Some(tr("checked")),
        (Format::Checkbox, Value::Bool(false)) => Some(tr("not checked")),
        (Format::Rating, Value::Number(n)) => {
            Some(tr("{n} of 5 stars").replace("{n}", &n.to_string()))
        }
        _ => None,
    }
}

impl TextEditor {
    /// Whether the cells answer as the controls that they show: those of
    /// Desk Tables alone, as in iWork (IOP-12).
    pub fn has_controls(&self) -> bool {
        self.is_spreadsheet()
    }

    /// Keeps the control beside the selected cell, from now on.
    pub(super) fn follow_cell_controls(&self) {
        let control = self.state.borrow().cell_control.clone();
        self.lay_over(control.layer.clone());
        let weak = self.downgrade();
        control.slider.connect_value_changed(move |slider| {
            if let Some(this) = weak.upgrade() {
                this.slide_cell(slider.value());
            }
        });
        // Each drag, and each key until it is released, is a step.
        let press = gtk::GestureClick::new();
        press.set_propagation_phase(gtk::PropagationPhase::Capture);
        let of = std::rc::Rc::downgrade(&control);
        press.connect_pressed(move |_, _, _, _| {
            if let Some(control) = of.upgrade() {
                control.joins.set(false);
            }
        });
        control.slider.add_controller(press);
        let keys = gtk::EventControllerKey::new();
        let of = std::rc::Rc::downgrade(&control);
        keys.connect_key_released(move |_, _, _, _| {
            if let Some(control) = of.upgrade() {
                control.joins.set(false);
            }
        });
        control.slider.add_controller(keys);
        for (button, steps) in [(&control.less, -1.0), (&control.more, 1.0)] {
            let weak = self.downgrade();
            button.connect_clicked(move |_| {
                if let Some(this) = weak.upgrade() {
                    this.step_cell(steps);
                }
            });
        }
        let weak = self.downgrade();
        control.open.connect_clicked(move |_| {
            if let Some(this) = weak.upgrade() {
                this.open_choices();
            }
        });
    }

    /// The one cell selected, with its table, when it has a control that
    /// answers: not over a formula, which gives the value itself.
    fn controlled_cell(&self) -> Option<(NodeId, (u32, u32), Arc<Table>)> {
        if !self.has_controls() || self.types_in_cell() || self.is_locked() {
            return None;
        }
        let cells = self.selected_cells()?;
        let (table, areas) = self.table_areas(false)?;
        let [area] = areas[..] else { return None };
        let (row, col) = (area.row, area.col);
        if self.selection_locked() || table.span(row, col) != area {
            return None;
        }
        let cell = table.get(row, col)?;
        let answers = cell.format.is_control() && cell.content.formula().is_none();
        answers.then(|| (cells.id, (row, col), table.clone()))
    }

    /// The cell that takes what is typed over the selected ones.
    fn first_typed(&self) -> Option<(NodeId, (u32, u32))> {
        let ((table, area), cells) = self.table_selection().zip(self.selected_cells())?;
        Some((cells.id, cell_to_type_in(&table, area, cells)))
    }

    /// Shows the slider, the buttons or the menu of the selected cell, or
    /// hides them.
    pub(super) fn show_cell_control(&self) {
        let control = self.state.borrow().cell_control.clone();
        let half = control.half.get();
        control
            .half
            .set(half.filter(|_| half == self.first_typed()));
        let shown = self.controlled_cell().and_then(|(id, at, table)| {
            let format = table.cell(at.0, at.1).format.clone();
            let beside = matches!(
                format,
                Format::Slider(_) | Format::Stepper(_) | Format::PopUp(_)
            );
            let (x, y, w, h) = self.cell_over(id, at).filter(|_| beside)?;
            Some((id, at, table, format, (x, y, w, h)))
        });
        let Some((id, at, table, format, (x, y, w, h))) = shown else {
            control.pill.set_visible(false);
            control.of.set(None);
            return;
        };
        if control.of.replace(Some((id, at))) != Some((id, at)) {
            control.joins.set(false);
        }
        let locale = self.locale();
        let value = value_of(table.cell(at.0, at.1));
        let slides = matches!(format, Format::Slider(_));
        let steps = matches!(format, Format::Stepper(_));
        control.slider.set_visible(slides);
        control.less.set_visible(steps);
        control.more.set_visible(steps);
        control.open.set_visible(!slides && !steps);
        *control.choices.borrow_mut() = match &format {
            Format::PopUp(choices) => Some(choices.clone()),
            _ => None,
        };
        let mut below = false;
        if let (Some(dial), Value::Number(n)) = (format.dial(), &value) {
            below = slides && dial.below;
            control.less.set_sensitive(*n > dial.least.0);
            control.more.set_sensitive(*n < dial.most.0);
            if slides {
                control.updating.set(true);
                let range = control.slider.adjustment();
                let most = dial.most.0.max(dial.least.0);
                if (range.lower(), range.upper()) != (dial.least.0, most) {
                    control.slider.set_range(dial.least.0, most);
                }
                let step = dial.step.0.abs();
                control.slider.set_increments(step, step * 10.0);
                control.slider.set_value(*n);
                let text = format.show(&value, &locale).text;
                control
                    .slider
                    .update_property(&[gtk::accessible::Property::ValueText(&text)]);
                control.updating.set(false);
            }
        }
        control.pill.set_visible(true);
        let size = control.pill.preferred_size().1;
        let height = f64::from(size.height());
        let place = if below {
            (x, y + h + BESIDE)
        } else {
            (x + w + BESIDE, y + (h - height) / 2.0)
        };
        control
            .layer
            .move_(&control.pill, place.0, place.1.max(0.0));
    }

    /// Where a cell shows over the canvas.
    pub(super) fn cell_over(
        &self,
        id: NodeId,
        (row, col): (u32, u32),
    ) -> Option<(f64, f64, f64, f64)> {
        let (page, x, y, w, h) = {
            let state = self.state.borrow();
            let (page, placed) = find(&state.layout, id)?;
            let (x, y, w, h) = placed.table.as_ref()?.cell_rect(row, col)?;
            (page, placed.x + x, placed.y + y, w, h)
        };
        let end = (f64::from(x + w), f64::from(y + h));
        self.view
            .to_area_rect(page, (f64::from(x), f64::from(y)), end)
    }

    /// Changes the values of the selected cells that have a control, in one
    /// step: `change` gives the number, or true and false, of each.
    fn change_controls(&self, change: impl Fn(&ModelCell) -> Option<Content<RichText>>) {
        self.change_cells(NAME, |cell| {
            if cell.content.formula().is_none()
                && let Some(content) = change(cell)
                && let Some(content) = cell.format.take(&content)
            {
                cell.content = content;
            }
        });
    }

    /// Changes the number of a dial some steps up or down.
    fn step_cell(&self, steps: f64) {
        self.change_controls(|cell| {
            let (dial, n) = cell.format.dial().zip(value_of(cell).to_number().ok())?;
            Some(Content::Number(Num(dial.stepped(n, steps))))
        });
    }

    /// Follows the slider: the numbers of one drag are one step.
    fn slide_cell(&self, to: f64) {
        let control = self.state.borrow().cell_control.clone();
        if control.updating.get() {
            return;
        }
        let Some((id, (row, col), table)) = self.controlled_cell() else {
            return;
        };
        let cell = table.cell(row, col);
        let Some(dial) = cell.format.dial() else {
            return;
        };
        let content = Content::Number(Num(dial.nearest(to)));
        let mut object = self.object_by_id(id);
        if cell.content == content || object.locked {
            return;
        }
        let mut changed = (*table).clone();
        changed.cell_mut(row, col).content = content;
        object.kind = ObjectKind::Table(Arc::new(changed));
        self.edit_objects(NAME, vec![object], control.joins.replace(true));
        self.show_cells();
    }

    /// Answers a press on the checkbox or on the stars of a cell. Whether it
    /// was on them.
    pub(super) fn press_control(&self, id: NodeId, page: usize, x: f32, y: f32) -> bool {
        if !self.has_controls() || self.is_locked() {
            return false;
        }
        let pressed = {
            let state = self.state.borrow();
            find(&state.layout, id)
                .filter(|(p, placed)| *p == page && super::tables::shows_cells(placed))
                .and_then(|(_, placed)| {
                    let (x, y) = placed.to_frame(x, y);
                    let table = placed.table.as_ref()?;
                    let (row, col) = table.cell_at(x, y)?;
                    let cell = table.cells.iter().find(|c| (c.row, c.col) == (row, col))?;
                    let mark = cell.mark.filter(|_| !cell.has_message())?.mark;
                    Some(((row, col), mark, cell.along_mark(x, y)?))
                })
        };
        let Some((at, mark, along)) = pressed else {
            return false;
        };
        let formula = |table: Arc<Table>| table.cell(at.0, at.1).content.formula().is_some();
        if self.table_of(id).is_none_or(formula) {
            return false;
        }
        self.close_cell_editor(true);
        self.select_cell(id, at);
        self.change_controls(|_| {
            Some(match mark {
                CellMark::Error(_) => return None,
                CellMark::Checkbox(on) => Content::Bool(!on),
                CellMark::Stars(now) => {
                    let star = f64::from(along * MOST_STARS as f32).floor() + 1.0;
                    // The first star alone goes away with a click on it.
                    let gone = star == 1.0 && now == 1.0;
                    Content::Number(Num(if gone { 0.0 } else { star }))
                }
            })
        });
        true
    }

    /// Answers text typed over selected cells whose first is a checkbox, a
    /// rating or a pop-up menu, which take no text. A slider and a stepper
    /// take a number typed as any other cell. Whether it was one of them.
    pub(super) fn type_on_control(&self, text: &str) -> bool {
        if !self.has_controls() || text.starts_with('=') || self.refuse_if_locked() {
            return false;
        }
        let Some(((table, area), cells)) = self.table_selection().zip(self.selected_cells()) else {
            return false;
        };
        let (row, col) = cell_to_type_in(&table, area, cells);
        let cell = table.cell(row, col);
        if cell.content.formula().is_some() {
            return false;
        }
        let control = self.state.borrow().cell_control.clone();
        let typed = Some((cells.id, (row, col)));
        let half = control.half.take() == typed && stars(cell).is_some_and(|n| n.fract() == 0.5);
        let decimal = self.locale().decimal;
        let checkbox = |on: bool| {
            self.change_controls(|cell| {
                (cell.format == Format::Checkbox).then_some(Content::Bool(on))
            });
        };
        let rate = |to: &dyn Fn(f64) -> f64| {
            self.change_controls(|cell| stars(cell).map(|n| Content::Number(Num(to(n)))));
        };
        let mut letters = text.chars();
        let letter = letters.next().filter(|_| letters.next().is_none());
        match (&cell.format, letter) {
            (Format::Checkbox, Some(' ')) => {
                // They follow the first one, at the top left.
                let mut all = area.cells().map(|(r, c)| table.cell(r, c));
                let first = all.find(|cell| cell.format == Format::Checkbox);
                checkbox(value_of(first.unwrap_or(cell)) != Value::Bool(true));
            }
            (Format::Checkbox, Some('1' | 'y' | 'Y')) => checkbox(true),
            (Format::Checkbox, Some('0' | 'n' | 'N')) => checkbox(false),
            (Format::Rating, Some('5')) if half => {}
            (Format::Rating, Some(digit @ '0'..='5')) => {
                let to = f64::from(digit.to_digit(10).unwrap_or(0));
                rate(&|_| to);
            }
            (Format::Rating, Some('+')) => rate(&|n| n + 1.0),
            (Format::Rating, Some('-')) => rate(&|n| n - 1.0),
            (Format::Rating, Some(point)) if point == '.' || point == decimal => {
                rate(&|n| n.floor() + 0.5);
                control.half.set(typed);
            }
            (Format::PopUp(_), Some(' ')) => self.open_choices(),
            (format, _) => return format.takes_no_text(),
        }
        true
    }

    /// Opens the menu of the selected cell.
    fn open_choices(&self) {
        self.show_cell_control();
        let control = self.state.borrow().cell_control.clone();
        let Some(choices) = control.choices.borrow().clone() else {
            return;
        };
        let Some((_, (row, col), table)) = self.controlled_cell() else {
            return;
        };
        let locale = self.locale();
        let now = choices.position(&value_of(table.cell(row, col)));
        let state = now.map_or(-1, |at| at as i32).to_variant();
        let choose =
            gio::SimpleAction::new_stateful("choose", Some(glib::VariantTy::INT32), &state);
        let weak = self.downgrade();
        choose.connect_activate(move |_, at| {
            let at = at.and_then(glib::Variant::get::<i32>);
            if let (Some(this), Some(at)) = (weak.upgrade(), at) {
                this.choose_item(at as usize);
            }
        });
        let actions = gio::SimpleActionGroup::new();
        actions.add_action(&choose);
        control.open.insert_action_group("cell", Some(&actions));
        let menu = gio::Menu::new();
        for (at, item) in choices.items.iter().take(MOST_CHOICES).enumerate() {
            // The names are no access keys.
            let name = item.text(&locale).replace('_', "__");
            let entry = gio::MenuItem::new(Some(&name), None);
            entry.set_action_and_target_value(Some("cell.choose"), Some(&(at as i32).to_variant()));
            menu.append_item(&entry);
        }
        crate::item_menu::open(&control.open, &menu, None);
    }

    /// Gives the selected cells an item of their menu.
    fn choose_item(&self, at: usize) {
        self.change_controls(|cell| match &cell.format {
            Format::PopUp(choices) => Some(choices.items.get(at)?.chosen()),
            _ => None,
        });
        self.focus();
    }

    /// The control that the menu of the formats gives to the selected cells:
    /// a range that has their numbers, or a menu of their values.
    pub fn fitted_control(&self, control: Format) -> Format {
        let cells: Vec<(Value, Format)> = match self.table_areas(true) {
            Some((table, areas)) => (areas.iter().flat_map(Area::cells))
                .map(|(row, col)| table.cell(row, col))
                .filter_map(|cell| {
                    let value = cell.content.constant()?;
                    let own = cell.format.written_for(&value).clone();
                    Some((value, own))
                })
                .collect(),
            None => Vec::new(),
        };
        let locale = self.locale();
        match control {
            Format::Slider(_) | Format::Stepper(_) => {
                let mut dial = Dial::default();
                let numbers = cells.iter().filter_map(|(value, own)| match value {
                    Value::Number(n) => Some((*n, own)),
                    _ => None,
                });
                for (at, (n, own)) in numbers.enumerate() {
                    if at == 0 && crate::cell_format_pane::writes_numbers(own) {
                        dial.shown = own.clone();
                    }
                    if at == 0 && matches!(own, Format::Percent { .. }) {
                        (dial.least, dial.most, dial.step) = (Num(0.0), Num(1.0), Num(0.01));
                    }
                    dial.least = Num(dial.least.0.min(n));
                    dial.most = Num(dial.most.0.max(n));
                }
                let dial = Arc::new(dial);
                match control {
                    Format::Slider(_) => Format::Slider(dial),
                    _ => Format::Stepper(dial),
                }
            }
            Format::PopUp(_) => {
                let mut choices = Choices::default();
                for (value, own) in cells {
                    if choices.position(&value).is_none() && choices.items.len() < MOST_CHOICES {
                        choices.items.push(Choice::of(value, own));
                    }
                }
                if choices.items.is_empty() {
                    choices.items = (1..=SAMPLES)
                        .map(|n| Choice::typed(&item_name(n), &locale))
                        .collect();
                }
                Format::PopUp(Arc::new(choices))
            }
            control => control,
        }
    }
}

/// The name of a sample item, or of one that was just added.
pub fn item_name(n: usize) -> String {
    tr("Item {n}").replace("{n}", &n.to_string())
}

#[cfg(test)]
mod tests {
    use super::super::surfaces_test::{last, on_every_surface, select_cells};
    use super::*;
    use desk_model::table::Locale;

    /// Runs `test` on an empty table of a spreadsheet, whose cells B2 to B4
    /// are selected.
    fn on_a_sheet(test: fn(&TextEditor, NodeId)) {
        crate::with_gtk(move || {
            on_every_surface(|editor, surface| {
                if surface == "sheet" {
                    editor.insert_table();
                    let id = last(editor);
                    select_cells(editor, id, (1, 1), (3, 1));
                    test(editor, id);
                }
            });
        });
    }

    fn content(editor: &TextEditor, id: NodeId, row: u32) -> Content<RichText> {
        editor.table_of(id).unwrap().cell(row, 1).content.clone()
    }

    fn number(n: f64) -> Content<RichText> {
        Content::Number(Num(n))
    }

    /// Presses the mark of a cell, at a part of its width.
    fn press(editor: &TextEditor, id: NodeId, cell: (u32, u32), along: f32) -> bool {
        let (page, x, y) = {
            let state = editor.state.borrow();
            let (page, placed) = find(&state.layout, id).unwrap();
            let laid = placed.table.as_ref().unwrap();
            let (cx, cy, ..) = laid.cell_rect(cell.0, cell.1).unwrap();
            let shown = laid.cells.iter().find(|c| (c.row, c.col) == cell).unwrap();
            let (x, y, w, h) = shown.mark.unwrap().rect;
            let (x, y) = placed.to_page(cx + x + w * along, cy + y + h / 2.0);
            (page, x, y)
        };
        editor.press_control(id, page, x, y)
    }

    /// T088, AC-19 and AC-20 (NS-0359, NS-1608, NS-1609): a click and the
    /// keys change a checkbox, each in one step of Undo.
    #[test]
    fn b122_ac20_t088_a_checkbox_answers_a_click_and_the_keys() {
        on_a_sheet(|editor, id| {
            editor.set_cell_format(Format::Checkbox);
            assert_eq!(content(editor, id, 1), Content::Bool(false));
            assert!(press(editor, id, (2, 1), 0.5));
            assert_eq!(content(editor, id, 2), Content::Bool(true));
            assert_eq!(content(editor, id, 1), Content::Bool(false));
            editor.undo();
            assert_eq!(content(editor, id, 2), Content::Bool(false));
            editor.redo();
            // Space goes by the first of the selected ones.
            select_cells(editor, id, (1, 1), (3, 1));
            let all = |on| (1..4).all(|row| content(editor, id, row) == Content::Bool(on));
            assert!(editor.type_in_cell(" "));
            assert!(all(true));
            assert!(editor.type_in_cell(" "));
            assert!(all(false));
            for (key, on) in [("1", true), ("n", false), ("Y", true), ("0", false)] {
                assert!(editor.type_in_cell(key));
                assert!(all(on), "{key}");
            }
            // It takes no text, and a double click opens none.
            assert!(editor.type_in_cell("x"));
            editor.edit_cell(None);
            assert!(!editor.types_in_cell());
            assert!(all(false));
            // The screen reader says it.
            let value = Value::Bool(true);
            assert_eq!(spoken(&Format::Checkbox, &value).unwrap(), "checked");
        });
    }

    /// T088, AC-20 (NS-0360, NS-1610): a click on a star and the keys.
    #[test]
    fn b122_ac20_t088_a_rating_answers_a_click_and_the_keys() {
        on_a_sheet(|editor, id| {
            editor.set_cell_format(Format::Rating);
            assert_eq!(content(editor, id, 1), number(0.0));
            assert!(press(editor, id, (1, 1), 0.7));
            assert_eq!(content(editor, id, 1), number(4.0));
            assert!(press(editor, id, (1, 1), 0.05));
            assert_eq!(content(editor, id, 1), number(1.0));
            assert!(press(editor, id, (1, 1), 0.05));
            assert_eq!(content(editor, id, 1), number(0.0));
            select_cells(editor, id, (1, 1), (3, 1));
            for (key, stars) in [
                ("3", 3.0),
                (".", 3.5),
                ("5", 3.5),
                ("5", 5.0),
                ("+", 5.0),
                ("-", 4.0),
                ("9", 4.0),
            ] {
                assert!(editor.type_in_cell(key));
                assert_eq!(content(editor, id, 3), number(stars), "{key}");
            }
            // A 5 after the point is a rating of its own once another cell
            // was selected, or the stars changed.
            let rate = |row, keys: &[&str], stars| {
                select_cells(editor, id, (row, 1), (row, 1));
                for key in keys {
                    assert!(editor.type_in_cell(key));
                }
                assert_eq!(content(editor, id, row), number(stars), "{row} {keys:?}");
            };
            rate(1, &["3", "."], 3.5);
            rate(2, &["5"], 5.0);
            rate(1, &["."], 3.5);
            select_cells(editor, id, (2, 1), (2, 1));
            editor.show_cell_control();
            rate(1, &["5"], 5.0);
            rate(1, &["3", "."], 3.5);
            assert!(press(editor, id, (1, 1), 0.3));
            rate(1, &["5"], 5.0);
            let said = spoken(&Format::Rating, &Value::Number(3.5));
            assert_eq!(said.unwrap(), "3.5 of 5 stars");
        });
    }

    /// T089, AC-21 (NS-1611): the slider and the buttons beside the cell, and
    /// a number typed over it.
    #[test]
    fn b122_ac21_t089_a_slider_and_a_stepper_give_numbers() {
        on_a_sheet(|editor, id| {
            select_cells(editor, id, (1, 1), (1, 1));
            editor.type_in_cell("250");
            editor.close_cell_editor(true);
            select_cells(editor, id, (1, 1), (1, 1));
            // The range takes in the number of the cell.
            let slider = editor.fitted_control(Format::Slider(Arc::default()));
            assert_eq!(slider.dial().unwrap().most, Num(250.0));
            editor.set_cell_format(slider);
            assert_eq!(content(editor, id, 1), number(250.0));
            let control = editor.state.borrow().cell_control.clone();
            editor.show_cell_control();
            assert!(control.pill.get_visible() && control.slider.get_visible());
            assert!(!control.more.get_visible() && !control.open.get_visible());
            // The moves of one drag are one step.
            for to in [90.2, 41.7, 30.0] {
                control.slider.set_value(to);
            }
            assert_eq!(content(editor, id, 1), number(30.0));
            editor.undo();
            assert_eq!(content(editor, id, 1), number(250.0));
            select_cells(editor, id, (1, 1), (1, 1));
            editor.type_in_cell("900");
            editor.close_cell_editor(true);
            assert_eq!(content(editor, id, 1), number(250.0));
            select_cells(editor, id, (1, 1), (1, 1));
            editor.set_cell_format(editor.fitted_control(Format::Stepper(Arc::default())));
            editor.show_cell_control();
            assert!(control.more.get_visible() && !control.slider.get_visible());
            assert!(!control.more.is_sensitive());
            control.less.emit_clicked();
            assert_eq!(content(editor, id, 1), number(249.0));
            // Several cells, and the text of one, show none.
            select_cells(editor, id, (1, 1), (2, 1));
            editor.show_cell_control();
            assert!(!control.pill.get_visible());
        });
    }

    /// T089, AC-22 (NS-1612): the menu starts as the values of the cells.
    #[test]
    fn b122_ac22_t089_a_pop_up_menu_gives_its_items() {
        on_a_sheet(|editor, id| {
            let blank = editor.fitted_control(Format::PopUp(Arc::default()));
            let Format::PopUp(samples) = blank else {
                panic!()
            };
            let locale = Locale::en_us();
            let names: Vec<String> = samples.items.iter().map(|i| i.text(&locale)).collect();
            assert_eq!(names, ["Item 1", "Item 2", "Item 3"]);
            editor.change_table("Test", |table, _| {
                for (row, text) in [(1, "To do"), (2, "$5"), (3, "To do")] {
                    table.type_text(row, 1, text, &Locale::en_us());
                }
            });
            select_cells(editor, id, (1, 1), (4, 1));
            editor.set_cell_format(editor.fitted_control(Format::PopUp(Arc::default())));
            let table = editor.table_of(id).unwrap();
            let Format::PopUp(choices) = &table.cell(1, 1).format else {
                panic!("no menu")
            };
            assert_eq!(choices.items.len(), 2);
            let values = table.values(0.0, &locale);
            let shown = |row| table.shown(&values, row, 1, &locale).text;
            assert_eq!([1, 2, 3].map(shown), ["To do", "$5.00", "To do"]);
            // An empty cell starts with the first item.
            assert_eq!(shown(4), "To do");
            select_cells(editor, id, (1, 1), (1, 1));
            editor.show_cell_control();
            let control = editor.state.borrow().cell_control.clone();
            assert!(control.pill.get_visible() && control.open.get_visible());
            editor.choose_item(1);
            assert_eq!(content(editor, id, 1), number(5.0));
            assert!(editor.type_in_cell("x"));
            assert_eq!(content(editor, id, 1), number(5.0));
        });
    }

    /// AC-23 and IOP-12: on a page and on a slide the cells keep how they
    /// show, and answer as any other.
    #[test]
    fn b122_ac23_iop_12_controls_answer_in_a_spreadsheet_alone() {
        crate::with_gtk(|| {
            on_every_surface(|editor, surface| {
                editor.insert_table();
                let id = last(editor);
                select_cells(editor, id, (1, 1), (1, 1));
                editor.set_cell_format(Format::Checkbox);
                let sheet = surface == "sheet";
                assert_eq!(press(editor, id, (1, 1), 0.5), sheet, "{surface}");
                assert_eq!(content(editor, id, 1), Content::Bool(sheet), "{surface}");
            });
        });
    }

    /// A formula in a cell with a control keeps being one: it shows its
    /// result, and no click changes it.
    #[test]
    fn b122_t088_a_formula_gives_the_value_of_a_control() {
        on_a_sheet(|editor, id| {
            editor.set_cell_format(Format::Checkbox);
            editor.change_table("Test", |table, _| {
                table.type_text(1, 1, "=1>0", &Locale::en_us());
            });
            assert!(!press(editor, id, (1, 1), 0.5));
            let table = editor.table_of(id).unwrap();
            assert_eq!(table.cell(1, 1).content.formula(), Some("=1>0"));
            assert_eq!(table.cell(1, 1).format, Format::Checkbox);
        });
    }
}

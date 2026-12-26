// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The bars of Desk Tables around the canvas: the formula bar under the
//! header bar, and the bottom bar with the sheet switcher, the button that
//! adds a sheet and the instant calculations (NINT-04, NGNM-13, step 4 of
//! window M+), and the zoom over the canvas.
//!
//! The results of the instant calculations stay off until the last piece of
//! part 8 of phase C4 (NINT-13).

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use adw::prelude::*;
use gtk::{gdk, gio, glib};

use desk_ui::TextEditor;
use desk_ui::i18n::{tr, trn};

use crate::PROFILE;

/// The functions of the Function button of the formula bar, and of the
/// Insert menu.
pub(crate) fn function_menu() -> gio::Menu {
    let menu = gio::Menu::new();
    let common = gio::Menu::new();
    for (label, value) in [
        (tr("_Sum"), "sum"),
        (tr("_Average"), "average"),
        (tr("_Minimum"), "min"),
        (tr("Ma_ximum"), "max"),
        (tr("_Count"), "count"),
        (tr("_Product"), "product"),
    ] {
        let item = gio::MenuItem::new(Some(&label), None);
        item.set_action_and_target_value(Some("cell.function"), Some(&value.to_variant()));
        common.append_item(&item);
    }
    menu.append_section(None, &common);
    let more = gio::Menu::new();
    more.append_item(&PROFILE.item_as("win.function-browser", &tr("More _Functions…")));
    menu.append_section(None, &more);
    menu
}

/// The formula bar, under the header bar: the cell in focus, the Function
/// button and the content of the cell, with Cancel and Accept while it is
/// being changed (NFOR-06).
pub(super) struct FormulaBar {
    pub bar: gtk::Box,
    /// The cell in focus, such as "B2", or the table, with a menu that goes to
    /// another.
    pub reference: gtk::MenuButton,
    name: gtk::Label,
    /// The cell whose formula fills the one in focus.
    source: gtk::Button,
    content: gtk::Entry,
    cancel: gtk::Button,
    accept: gtk::Button,
    /// Whether the content is being set, and not typed.
    filling: Cell<bool>,
    /// Whether a text that is no formula was typed and waits for Accept.
    typed: Cell<bool>,
    of: RefCell<Option<Of>>,
}

/// An editor and what shows its cells in the bar again.
type Of = (TextEditor, Rc<dyn Fn()>);

impl FormulaBar {
    pub fn new() -> Rc<Self> {
        let bar = gtk::Box::builder()
            .spacing(4)
            .css_classes(["toolbar", "desk-formula-bar"])
            .accessible_role(gtk::AccessibleRole::Toolbar)
            .build();
        desk_ui::labelled(&bar, &tr("Formula Bar"));
        let name = gtk::Label::builder()
            .width_chars(5)
            .xalign(0.0)
            .css_classes(["numeric", "heading"])
            .build();
        let reference = gtk::MenuButton::builder()
            .child(&name)
            .always_show_arrow(true)
            .tooltip_text(tr("Cell in Focus"))
            .css_classes(["flat"])
            .build();
        bar.append(&reference);
        let function = gtk::MenuButton::builder()
            .icon_name("desk-function-symbolic")
            .menu_model(&function_menu())
            .tooltip_text(tr("Function"))
            .build();
        desk_ui::labelled(&function, &tr("Function"));
        bar.append(&function);
        let source = gtk::Button::builder()
            .tooltip_text(tr("Go to the Cell of the Formula"))
            .css_classes(["desk-formula-source"])
            .visible(false)
            .build();
        bar.append(&source);
        let content = gtk::Entry::builder().hexpand(true).sensitive(false).build();
        desk_ui::labelled(&content, &tr("Cell Content"));
        bar.append(&content);
        let button = |icon: &str, label: &str| {
            let button = gtk::Button::builder()
                .icon_name(icon)
                .tooltip_text(label)
                .visible(false)
                .build();
            desk_ui::labelled(&button, label);
            bar.append(&button);
            button
        };
        let cancel = button("process-stop-symbolic", &tr("Cancel"));
        let accept = button("object-select-symbolic", &tr("Accept"));
        let this = Rc::new(Self {
            bar,
            reference,
            name,
            source,
            content,
            cancel,
            accept,
            filling: Cell::new(false),
            typed: Cell::new(false),
            of: RefCell::default(),
        });
        this.connect();
        this
    }

    /// Names the cell in focus, or nothing, and shows its content, unless it
    /// is being typed here.
    pub fn show(&self, name: &str, editor: &TextEditor) {
        self.name.set_label(name);
        desk_ui::labelled(&self.reference, name);
        let (source, filled_from) = editor.cell_in_bar().unzip();
        let filled_from = filled_from.flatten();
        self.source.set_visible(filled_from.is_some());
        self.source.set_label(&filled_from.unwrap_or_default());
        self.content
            .set_sensitive(source.is_some() && !editor.is_locked());
        let here = self.filling.get() || self.typed.get() || self.types_formula(editor);
        if !here {
            let source = source.unwrap_or_default();
            if self.content.text() != source {
                self.filling.set(true);
                self.content.set_text(&source);
                self.filling.set(false);
            }
        }
        let editing = self.typed.get() || editor.formula_open();
        self.cancel.set_visible(editing);
        self.accept.set_visible(editing);
    }

    /// Whether the formula being edited is typed in this bar.
    fn types_formula(&self, editor: &TextEditor) -> bool {
        editor.formula_open() && self.has_focus()
    }

    fn has_focus(&self) -> bool {
        self.content
            .state_flags()
            .contains(gtk::StateFlags::FOCUS_WITHIN)
    }

    /// Makes the bar change the cells of an editor, which `refresh` shows in
    /// it again. A document shown in the place of another has an editor of its
    /// own, and the bar lets go of the one before.
    pub fn follow(&self, editor: &TextEditor, refresh: impl Fn() + 'static) {
        self.typed.set(false);
        *self.of.borrow_mut() = Some((editor.clone(), Rc::new(refresh)));
    }

    /// The editor whose cells the bar changes, and what shows them in it
    /// again.
    fn of(&self) -> Option<Of> {
        self.of.borrow().clone()
    }

    /// Puts what was typed in the cell, or forgets it, and leaves the keyboard
    /// to the canvas if `leave`.
    fn end(&self, keep: bool, leave: bool) {
        let Some((editor, refresh)) = self.of() else {
            return;
        };
        let typed = self.typed.replace(false);
        match (editor.formula_open(), keep) {
            (true, true) => editor.accept_formula(),
            (true, false) => editor.cancel_formula(),
            (false, true) if typed => editor.enter_in_cell(&self.content.text()),
            _ => {}
        }
        refresh();
        if leave {
            editor.focus();
        }
    }

    fn connect(self: &Rc<Self>) {
        let weak = Rc::downgrade(self);
        self.content.connect_changed(move |content| {
            let Some(this) = weak.upgrade().filter(|this| !this.filling.get()) else {
                return;
            };
            let Some((editor, refresh)) = this.of() else {
                return;
            };
            let text = content.text();
            this.typed.set(!text.starts_with('='));
            // The editor over the cell opens and takes the keyboard, which
            // stays here.
            this.filling.set(true);
            let cursor = content.position();
            editor.type_in_bar(&text);
            if !this.has_focus() {
                content.grab_focus_without_selecting();
                content.set_position(cursor);
            }
            this.filling.set(false);
            refresh();
        });
        let weak = Rc::downgrade(self);
        self.source.connect_clicked(move |_| {
            if let Some((editor, _)) = weak.upgrade().and_then(|this| this.of()) {
                editor.select_source();
            }
        });
        for (button, keep) in [(&self.cancel, false), (&self.accept, true)] {
            let weak = Rc::downgrade(self);
            button.connect_clicked(move |_| {
                if let Some(this) = weak.upgrade() {
                    this.end(keep, true);
                }
            });
        }
        let weak = Rc::downgrade(self);
        self.content.connect_activate(move |_| {
            if let Some(this) = weak.upgrade() {
                this.end(true, true);
            }
        });
        let keys = gtk::EventControllerKey::new();
        let weak = Rc::downgrade(self);
        keys.connect_key_pressed(move |_, key, _, _| {
            if key != gdk::Key::Escape {
                return glib::Propagation::Proceed;
            }
            if let Some(this) = weak.upgrade() {
                this.end(false, true);
            }
            glib::Propagation::Stop
        });
        self.content.add_controller(keys);
        // Another place that takes the keyboard ends the typing of a text. A
        // formula goes on, as the cells it reads are chosen outside.
        let focus = gtk::EventControllerFocus::new();
        let weak = Rc::downgrade(self);
        focus.connect_leave(move |_| {
            let Some(this) = weak.upgrade().filter(|this| !this.filling.get()) else {
                return;
            };
            let Some((editor, refresh)) = this.of() else {
                return;
            };
            if editor.formula_open() {
                refresh();
            } else if this.typed.get() {
                this.end(true, false);
            }
        });
        self.content.add_controller(focus);
    }
}

/// The names of the instant calculations, in their order (NINT-13).
fn calculation_names() -> [String; 5] {
    [tr("SUM"), tr("AVERAGE"), tr("MIN"), tr("MAX"), tr("COUNT")]
}

/// The bar at the bottom of window M+ (NGNM-13, step 4 of M+): the +
/// button and the switcher of the sheets at the start, and at the end the
/// instant calculations and the count of the cells selected (NINT-13). The
/// zoom floats over the sheet, as in Desk Writer (NINT-04).
pub(super) struct BottomBar {
    pub bar: gtk::ActionBar,
    /// The zoom, in its pill over the sheet.
    pub zoom: gtk::Button,
    pub zoom_pill: gtk::Box,
    /// The sheets, one toggle each, named by their index.
    pub sheets: adw::ToggleGroup,
    /// The instant calculations of the cells selected.
    pub calculations: gtk::Box,
    pub count: gtk::Label,
    result: Rc<FormulaResult>,
}

/// The result of the formula being edited, in the place of the calculations
/// and of the count.
struct FormulaResult {
    chip: gtk::Box,
    value: gtk::Label,
    /// Whether it is about to be computed.
    waits: Cell<bool>,
}

impl FormulaResult {
    fn new() -> Rc<Self> {
        let chip = gtk::Box::builder()
            .spacing(5)
            .css_classes(["desk-calc-chip"])
            .visible(false)
            .accessible_role(gtk::AccessibleRole::Group)
            .build();
        let name = tr("Formula Result");
        desk_ui::labelled(&chip, &name);
        chip.append(
            &gtk::Label::builder()
                .label(name.to_uppercase())
                .css_classes(["caption", "dim-label"])
                .build(),
        );
        let value = gtk::Label::builder()
            .css_classes(["caption", "numeric"])
            .ellipsize(gtk::pango::EllipsizeMode::End)
            .max_width_chars(60)
            .build();
        chip.append(&value);
        Rc::new(Self {
            chip,
            value,
            waits: Cell::default(),
        })
    }
}

impl BottomBar {
    pub fn new() -> Self {
        let bar = gtk::ActionBar::new();
        let (zoom_pill, zoom, _) =
            desk_ui::zoom_pill(&desk_ui::zoom_menu(desk_ui::ContainerKind::Sheets));
        let add = gtk::MenuButton::builder()
            .icon_name("list-add-symbolic")
            .menu_model(&crate::menus::add_sheet_menu())
            .direction(gtk::ArrowType::Up)
            .tooltip_text(tr("Add Sheet"))
            .css_classes(["flat"])
            .build();
        desk_ui::labelled(&add, &tr("Add Sheet"));
        bar.pack_start(&add);
        let sheets = adw::ToggleGroup::builder()
            .can_shrink(true)
            .homogeneous(false)
            .halign(gtk::Align::Start)
            .build();
        desk_ui::labelled(sheets.upcast_ref::<gtk::Widget>(), &tr("Sheets"));
        let scroller = gtk::ScrolledWindow::builder()
            .child(&sheets)
            .hscrollbar_policy(gtk::PolicyType::External)
            .vscrollbar_policy(gtk::PolicyType::Never)
            .propagate_natural_width(true)
            .hexpand(true)
            .build();
        bar.pack_start(&scroller);
        let calculations = gtk::Box::builder()
            .spacing(6)
            .sensitive(false)
            .accessible_role(gtk::AccessibleRole::Group)
            .build();
        desk_ui::labelled(&calculations, &tr("Instant Calculations"));
        for name in calculation_names() {
            let chip = gtk::Box::builder()
                .spacing(5)
                .css_classes(["desk-calc-chip"])
                .build();
            chip.append(
                &gtk::Label::builder()
                    .label(&name)
                    .css_classes(["caption", "dim-label"])
                    .build(),
            );
            chip.append(
                &gtk::Label::builder()
                    .label("–")
                    .css_classes(["caption", "numeric"])
                    .build(),
            );
            calculations.append(&chip);
        }
        let count = gtk::Label::builder()
            .css_classes(["numeric", "caption", "dim-label"])
            .margin_start(6)
            .margin_end(6)
            .build();
        let result = FormulaResult::new();
        let end = gtk::Box::builder().spacing(6).build();
        end.append(&result.chip);
        end.append(&calculations);
        end.append(&count);
        bar.pack_end(&end);
        Self {
            bar,
            zoom,
            zoom_pill,
            sheets,
            calculations,
            count,
            result,
        }
    }

    /// Shows the result of the formula being edited in the place of the
    /// calculations, and those again when none is edited (NS-0620, NS-0733).
    /// The changes that come together are computed once.
    pub fn show_result(&self, editor: &TextEditor) {
        let open = editor.formula_open();
        self.result.chip.set_visible(open);
        if !open {
            return;
        }
        self.calculations.set_visible(false);
        self.count.set_visible(false);
        if self.result.waits.replace(true) {
            return;
        }
        let (result, editor) = (self.result.clone(), editor.clone());
        glib::idle_add_local_once(move || {
            result.waits.set(false);
            let text = match editor.formula_result() {
                Some(Ok(text) | Err(text)) => text,
                None => return,
            };
            result.value.set_label(&text);
            result.value.set_tooltip_text(Some(&text));
        });
    }

    /// Shows the sheets in the switcher, with the one in sight chosen. The
    /// tooltip of each says where it is among them.
    pub fn show_sheets(&self, names: &[String], current: usize) {
        let shown: Vec<String> = (0..self.sheets.n_toggles())
            .filter_map(|i| self.sheets.toggle(i))
            .map(|t| t.label().map(|l| l.to_string()).unwrap_or_default())
            .collect();
        if shown != names {
            self.sheets.remove_all();
            for (index, name) in names.iter().enumerate() {
                self.sheets.add(
                    adw::Toggle::builder()
                        .name(index.to_string())
                        .label(name)
                        .tooltip(position_label(name, index, names.len()))
                        .build(),
                );
            }
        }
        let current = current.to_string();
        if self.sheets.active_name().as_deref() != Some(current.as_str()) {
            self.sheets.set_active_name(Some(&current));
        }
    }

    /// Shows how many cells are selected, or nothing.
    pub fn show_count(&self, cells: Option<u64>) {
        let text = cells.map(cells_label).unwrap_or_default();
        self.count.set_label(&text);
        self.count.set_visible(cells.is_some());
        // The calculations show with a selection of cells (NINT-13).
        self.calculations.set_visible(cells.is_some());
    }
}

/// "Despesas (2 de 4)": the sheet in sight and its place.
pub(super) fn position_label(name: &str, index: usize, count: usize) -> String {
    tr("{name} ({n} of {count})")
        .replace("{name}", name)
        .replace("{n}", &(index + 1).to_string())
        .replace("{count}", &count.to_string())
}

/// "6 células".
pub(super) fn cells_label(cells: u64) -> String {
    trn("{n} cell", "{n} cells", cells).replace("{n}", &desk_ui::grouped(cells as usize))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ngnm_13_the_switcher_places_the_sheet_and_the_bar_counts_the_cells() {
        assert_eq!(position_label("Despesas", 1, 4), "Despesas (2 of 4)");
        assert_eq!(cells_label(1), "1 cell");
        assert_eq!(cells_label(6), "6 cells");
    }
}

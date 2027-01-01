// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The bars of Desk Tables around the canvas: the formula bar under the
//! header bar, and the bottom bar with the sheet switcher, the button that
//! adds a sheet and the results (NINT-04, NGNM-13, step 4 of window M+), and
//! the zoom over the canvas.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use adw::prelude::*;
use gtk::{gdk, gio, glib};

use desk_ui::i18n::tr;
use desk_ui::{TextEditor, plot_names};

use crate::results::Results;

/// The formula bar, under the header bar: the cell in focus and its content,
/// with Cancel and Accept while it is being changed (NFOR-06).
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

/// The bar at the foot of the sheet while the cells of a chart are chosen: what
/// its series are, a hint and Done (NGRF-04, C5-chart-references AC-2).
pub(super) struct ReferencesBar {
    pub widget: gtk::Revealer,
    plot: gtk::MenuButton,
    menu: gio::Menu,
    actions: gio::SimpleActionGroup,
    of: Rc<RefCell<Option<TextEditor>>>,
    /// Whether the menu has Share X Values.
    shares: Cell<bool>,
}

impl ReferencesBar {
    pub fn new() -> Self {
        let of: Rc<RefCell<Option<TextEditor>>> = Rc::default();
        let actions = gio::SimpleActionGroup::new();
        let editor = of.clone();
        let plot = gio::SimpleAction::new_stateful(
            "plot",
            Some(glib::VariantTy::STRING),
            &"rows".to_variant(),
        );
        plot.connect_activate(move |_, target| {
            let rows = target.and_then(|target| target.str()) == Some("rows");
            let editor = editor.borrow().clone();
            if let Some(editor) = editor {
                editor.plot_references(rows);
            }
        });
        actions.add_action(&plot);
        let editor = of.clone();
        let share = gio::SimpleAction::new_stateful("share-x", None, &false.to_variant());
        share.connect_activate(move |action, _| {
            let shared = action.state().and_then(|state| state.get::<bool>());
            let editor = editor.borrow().clone();
            if let Some(editor) = editor {
                editor.share_x_of_references(shared != Some(true));
            }
        });
        actions.add_action(&share);
        let menu = gio::Menu::new();
        let ways = gio::Menu::new();
        for (name, way) in plot_names().iter().zip(["rows", "columns"]) {
            ways.append(Some(name), Some(&format!("references.plot::{way}")));
        }
        menu.append_section(None, &ways);
        let bar = gtk::Box::builder()
            .spacing(10)
            .css_classes(["toolbar"])
            .accessible_role(gtk::AccessibleRole::Toolbar)
            .build();
        desk_ui::labelled(&bar, &tr("Cells of the Chart"));
        let plot = gtk::MenuButton::builder()
            .menu_model(&menu)
            .always_show_arrow(true)
            .direction(gtk::ArrowType::Up)
            .tooltip_text(tr("What a Series Is"))
            .css_classes(["flat"])
            .build();
        bar.append(&plot);
        let hint = gtk::Label::builder()
            .label(tr(
                "Drag over cells to add a series, or drag the dots of one to change its cells",
            ))
            .hexpand(true)
            .ellipsize(gtk::pango::EllipsizeMode::End)
            .css_classes(["dimmed"])
            .build();
        bar.append(&hint);
        let done = gtk::Button::builder()
            .label(tr("Done"))
            .css_classes(["suggested-action"])
            .build();
        let editor = of.clone();
        done.connect_clicked(move |_| {
            let editor = editor.borrow().clone();
            if let Some(editor) = editor {
                editor.finish_chart_references();
            }
        });
        bar.append(&done);
        bar.insert_action_group("references", Some(&actions));
        let widget = gtk::Revealer::builder()
            .child(&bar)
            .transition_type(gtk::RevealerTransitionType::SlideUp)
            .build();
        Self {
            widget,
            plot,
            menu,
            actions,
            of,
            shares: Cell::default(),
        }
    }

    /// Shows the bar while an editor chooses the cells of a chart.
    pub fn show(&self, editor: &TextEditor) {
        let shown = editor.references_plot();
        self.widget.set_reveal_child(shown.is_some());
        self.widget.set_can_target(shown.is_some());
        let Some((rows, share)) = shown else {
            // It would keep the document of a tab that closed.
            self.of.replace(None);
            return;
        };
        self.of.replace(Some(editor.clone()));
        let [by_rows, by_columns] = plot_names();
        self.plot
            .set_label(if rows { &by_rows } else { &by_columns });
        let set = |name: &str, state: glib::Variant| {
            let action = self.actions.lookup_action(name);
            if let Some(action) = action.and_downcast::<gio::SimpleAction>() {
                action.set_state(&state);
            }
        };
        set("plot", if rows { "rows" } else { "columns" }.to_variant());
        set("share-x", share.unwrap_or_default().to_variant());
        if self.shares.replace(share.is_some()) != share.is_some() {
            if share.is_some() {
                let more = gio::Menu::new();
                more.append(Some(&tr("Share X Values")), Some("references.share-x"));
                self.menu.append_section(None, &more);
            } else {
                self.menu.remove(1);
            }
        }
    }
}

/// The bar at the bottom of window M+ (NGNM-13, step 4 of M+): the +
/// button and the switcher of the sheets at the start, and at the end the
/// results (NINT-13). The zoom floats over the sheet, as in Desk Writer
/// (NINT-04).
pub(super) struct BottomBar {
    pub bar: gtk::ActionBar,
    /// The zoom, in its pill over the sheet.
    pub zoom: gtk::Button,
    pub zoom_pill: gtk::Box,
    /// The sheets, one toggle each, named by their index.
    pub sheets: adw::ToggleGroup,
    /// The instant calculations of the selected cells, or the result of the
    /// formula being edited.
    pub results: Rc<Results>,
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
        let results = Results::new();
        bar.pack_end(&results.widget);
        Self {
            bar,
            zoom,
            zoom_pill,
            sheets,
            results,
        }
    }

    /// Shows the sheets in the switcher, with the one in sight chosen. The
    /// tooltip of each says where it is among them. Those of `dots` have a dot
    /// after their names, as they have cells of the chart whose cells are being
    /// chosen (C5-chart-references AC-4).
    pub fn show_sheets(&self, names: &[String], current: usize, dots: &[usize]) {
        let label = |index: usize| {
            let dot = if dots.contains(&index) { " •" } else { "" };
            format!("{}{dot}", names[index])
        };
        let labels: Vec<String> = (0..names.len()).map(label).collect();
        let shown: Vec<String> = (0..self.sheets.n_toggles())
            .filter_map(|i| self.sheets.toggle(i))
            .map(|t| t.label().map(|l| l.to_string()).unwrap_or_default())
            .collect();
        if shown.len() == labels.len() {
            for (index, label) in labels.iter().enumerate() {
                if let Some(toggle) = self.sheets.toggle(index as u32) {
                    toggle.set_label(Some(label));
                    toggle.set_tooltip(&position_label(&names[index], index, names.len()));
                }
            }
        } else {
            self.sheets.remove_all();
            for (index, name) in names.iter().enumerate() {
                self.sheets.add(
                    adw::Toggle::builder()
                        .name(index.to_string())
                        .label(&labels[index])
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
}

/// "Despesas (2 de 4)": the sheet in sight and its place.
pub(super) fn position_label(name: &str, index: usize, count: usize) -> String {
    tr("{name} ({n} of {count})")
        .replace("{name}", name)
        .replace("{n}", &(index + 1).to_string())
        .replace("{count}", &count.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ngnm_13_the_switcher_places_the_sheet() {
        assert_eq!(position_label("Despesas", 1, 4), "Despesas (2 of 4)");
    }
}

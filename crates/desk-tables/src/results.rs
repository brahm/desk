// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The results at the end of the bar at the foot: the instant calculations of
//! the selected cells, with the menu that chooses them, or the result of the
//! formula being edited (NINT-13, NS-0616 to NS-0620, T105-quick-formulas).

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use adw::prelude::*;
use gtk::{gdk, gio, glib};

use desk_model::NodeId;
use desk_model::table::{Area, CALCULATIONS};
use desk_ui::i18n::{tr, trc};
use desk_ui::{DraggedCalculation, TextEditor};

/// Where each group of the menu that chooses the calculations ends.
const GROUPS: [usize; 3] = [5, 13, CALCULATIONS.len()];

/// The label of a calculation in the menu.
fn label(name: &str) -> String {
    match name {
        "SUM" => tr("Sum"),
        "AVERAGE" => tr("Average"),
        "MIN" => tr("Minimum"),
        "MAX" => tr("Maximum"),
        "COUNTA" => tr("Count of Values"),
        "COUNT" => trc("calculation", "Count"),
        "COUNTBLANK" => tr("Count Blank"),
        "MEDIAN" => tr("Median"),
        "MODE" => trc("calculation", "Mode"),
        "PRODUCT" => tr("Product"),
        "RANGE" => trc("calculation", "Range"),
        "STDEV" => tr("Standard Deviation"),
        "VAR" => tr("Variance"),
        "AND" => tr("All True"),
        "OR" => tr("Any True"),
        "GCD" => tr("Greatest Common Divisor"),
        "LCM" => tr("Least Common Multiple"),
        _ => name.to_owned(),
    }
}

pub(super) struct Results {
    pub widget: gtk::Box,
    /// The chip of each calculation.
    chips: gtk::Box,
    scroller: gtk::ScrolledWindow,
    choose: gtk::MenuButton,
    /// The result of the formula being edited.
    formula: gtk::Box,
    value: gtk::Label,
    /// Whether they are about to be computed.
    waits: Cell<bool>,
    /// The editor whose cells they read.
    of: RefCell<Option<TextEditor>>,
    /// The cells that the chips read, and what they show.
    shown: RefCell<Shown>,
}

/// Some cells of a table, and the name and the result of each calculation.
type Shown = (Option<(NodeId, Vec<Area>)>, Vec<(String, String)>);

/// The label of a value or of the name before it.
fn small(text: &str, class: &str) -> gtk::Label {
    gtk::Label::builder()
        .label(text)
        .css_classes(["caption", class])
        .build()
}

/// A chip with a name and a value.
fn chip(name: &str, label: &str, value: &gtk::Label) -> gtk::Box {
    let chip = gtk::Box::builder()
        .spacing(5)
        .css_classes(["desk-calc-chip"])
        .accessible_role(gtk::AccessibleRole::Group)
        .build();
    desk_ui::labelled(&chip, name);
    chip.append(&small(label, "dim-label"));
    chip.append(value);
    chip
}

impl Results {
    pub fn new() -> Rc<Self> {
        let value = small("", "numeric");
        value.set_ellipsize(gtk::pango::EllipsizeMode::End);
        value.set_max_width_chars(60);
        let name = tr("Formula Result");
        let formula = chip(&name, &name.to_uppercase(), &value);
        let chips = gtk::Box::builder()
            .spacing(6)
            .accessible_role(gtk::AccessibleRole::Group)
            .build();
        desk_ui::labelled(&chips, &tr("Instant Calculations"));
        let choose = gtk::MenuButton::builder()
            .icon_name("view-more-symbolic")
            .menu_model(&choices_menu())
            .direction(gtk::ArrowType::Up)
            .tooltip_text(tr("Choose the Functions"))
            .css_classes(["flat"])
            .build();
        desk_ui::labelled(&choose, &tr("Choose the Functions"));
        // Many chips scroll, so that the window can still shrink.
        let scroller = gtk::ScrolledWindow::builder()
            .child(&chips)
            .hscrollbar_policy(gtk::PolicyType::External)
            .vscrollbar_policy(gtk::PolicyType::Never)
            .propagate_natural_width(true)
            .build();
        let widget = gtk::Box::builder().spacing(6).build();
        for part in [
            formula.upcast_ref::<gtk::Widget>(),
            scroller.upcast_ref(),
            choose.upcast_ref(),
        ] {
            part.set_visible(false);
            widget.append(part);
        }
        let this = Rc::new(Self {
            widget,
            chips,
            scroller,
            choose,
            formula,
            value,
            waits: Cell::default(),
            of: RefCell::default(),
            shown: RefCell::default(),
        });
        let actions = gio::SimpleActionGroup::new();
        for name in CALCULATIONS {
            let on = desk_ui::calculations().iter().any(|shown| shown == name);
            let action = gio::SimpleAction::new_stateful(name, None, &on.to_variant());
            let weak = Rc::downgrade(&this);
            action.connect_change_state(move |action, on| {
                let on = on.and_then(glib::Variant::get::<bool>).unwrap_or_default();
                action.set_state(&on.to_variant());
                desk_ui::show_calculation(name, on);
                if let Some(this) = weak.upgrade() {
                    this.compute();
                }
            });
            actions.add_action(&action);
        }
        this.widget
            .insert_action_group("calculation", Some(&actions));
        this
    }

    /// Shows the result of the formula being edited, or the calculations of the
    /// selected cells. The changes that come together are computed once.
    pub fn show(self: &Rc<Self>, editor: &TextEditor) {
        self.of.replace(Some(editor.clone()));
        let open = editor.formula_open();
        self.formula.set_visible(open);
        let cells = !open && editor.calculated_cells().is_some();
        self.scroller.set_visible(cells);
        self.choose.set_visible(cells);
        if !(open || cells) || self.waits.replace(true) {
            return;
        }
        let weak = Rc::downgrade(self);
        glib::idle_add_local_once(move || {
            if let Some(this) = weak.upgrade() {
                this.waits.set(false);
                this.compute();
            }
        });
    }

    fn compute(&self) {
        let Some(editor) = self.of.borrow().clone() else {
            return;
        };
        if let Some(Ok(text) | Err(text)) = editor.formula_result() {
            self.value.set_label(&text);
            self.value.set_tooltip_text(Some(&text));
            return;
        }
        let names = desk_ui::calculations();
        let cells = editor.calculated_cells();
        let results = cells
            .as_ref()
            .map(|cells| editor.calculations(cells, &names));
        let results = names.into_iter().zip(results.unwrap_or_default());
        let results: Vec<_> = results
            .filter_map(|(name, text)| Some((name, text?)))
            .collect();
        let shown = self.shown.replace((cells.clone(), results.clone()));
        if shown == (cells.clone(), results.clone()) {
            return;
        }
        while let Some(child) = self.chips.first_child() {
            self.chips.remove(&child);
        }
        for (name, text) in results {
            let label = label(&name);
            let chip = chip(
                &label,
                editor.writing().name(&name),
                &small(&text, "numeric"),
            );
            chip.set_tooltip_text(Some(&label));
            if let Some(cells) = &cells {
                let dragged = DraggedCalculation {
                    name,
                    cells: cells.clone(),
                };
                chip.add_controller(drag_source(&chip, &dragged));
            }
            self.chips.append(&chip);
        }
    }
}

/// What drags a chip to the cell that takes its formula (NS-0617).
fn drag_source(chip: &gtk::Box, dragged: &DraggedCalculation) -> gtk::DragSource {
    let source = gtk::DragSource::builder()
        .actions(gdk::DragAction::COPY)
        .content(&gdk::ContentProvider::for_value(&dragged.to_value()))
        .build();
    chip.set_cursor_from_name(Some("grab"));
    let picture = gtk::WidgetPaintable::new(Some(chip));
    source.set_icon(Some(&picture), 0, 0);
    source
}

/// The functions to choose from, each with a check mark while it shows.
fn choices_menu() -> gio::Menu {
    let menu = gio::Menu::new();
    let mut start = 0;
    for end in GROUPS {
        let section = gio::Menu::new();
        for name in &CALCULATIONS[start..end] {
            section.append(Some(&label(name)), Some(&format!("calculation.{name}")));
        }
        menu.append_section(None, &section);
        start = end;
    }
    menu
}

#[cfg(test)]
mod tests {
    use super::*;

    // T105 AC-9.
    #[test]
    fn t008_the_menu_has_every_calculation() {
        for name in CALCULATIONS {
            assert_ne!(label(name), name);
        }
        assert!(GROUPS.is_sorted());
        assert_eq!(GROUPS.last(), Some(&CALCULATIONS.len()));
    }
}

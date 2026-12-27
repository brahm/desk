// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The items of a pop-up menu in the Cell tab (AC-22 of
//! docs/specs/B-122-cell-formats.md), as the mockup `format-cell-pop-up`
//! draws them: a row for each, Add Item and Start With.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Arc;

use adw::prelude::*;
use desk_model::table::{Choice, Choices, Format, MOST_CHOICES};
use gtk::{gdk, glib};

use super::{combo, shared};
use crate::editing::{TextEditor, cell_controls::item_name};
use crate::formatting::{EditorOf, labelled};
use crate::gallery_pane::dropped_at;
use crate::i18n::tr;
use crate::rows;

/// What a dragged item says before its number.
const DRAGGED: &str = "desk-menu-item:";

struct ItemRow {
    row: adw::PreferencesRow,
    name: gtk::EditableLabel,
}

/// The rows of the items, and those that stay under them.
pub(super) struct ItemRows {
    editor: EditorOf,
    group: RefCell<Option<rows::Group>>,
    items: RefCell<Vec<ItemRow>>,
    add: adw::ButtonRow,
    start: rows::ComboRow,
    /// The row of the custom formats, the last of the group.
    last: rows::ActionRow,
    updating: Cell<bool>,
}

/// The menu that the cells share.
fn shared_choices(formats: &[Format]) -> Option<Arc<Choices>> {
    shared(formats, |format| match format {
        Format::PopUp(choices) => Some(choices.clone()),
        _ => None,
    })
}

impl ItemRows {
    /// The rows, with `last` under them.
    pub(super) fn new(editor: EditorOf, last: rows::ActionRow) -> Rc<Self> {
        let this = Rc::new(Self {
            editor,
            group: RefCell::default(),
            items: RefCell::default(),
            add: adw::ButtonRow::builder()
                .title(tr("Add Item"))
                .start_icon_name("list-add-symbolic")
                .build(),
            start: combo(&tr("Start With"), &[tr("First Item"), tr("Blank")]),
            last,
            updating: Cell::default(),
        });
        let weak = Rc::downgrade(&this);
        this.add.connect_activated(move |_| {
            if let Some(this) = weak.upgrade() {
                this.add_item();
            }
        });
        let weak = Rc::downgrade(&this);
        this.start.connect_selected_notify(move |start| {
            let blank = start.selected() == 1;
            if let Some(this) = weak.upgrade() {
                this.change(|choices, _| choices.blank = blank);
            }
        });
        this
    }

    /// Puts the rows at the end of a group.
    pub(super) fn add_to(&self, group: &rows::Group) {
        self.group.replace(Some(group.clone()));
        self.add_last(group);
    }

    fn add_last(&self, group: &rows::Group) {
        group.add(&self.add);
        group.add(&self.start);
        group.add(&self.last);
    }

    /// Gives the selected cells the menu that `change` makes of theirs.
    fn change(&self, change: impl FnOnce(&mut Choices, &TextEditor)) {
        if self.updating.get() {
            return;
        }
        let Some(editor) = (self.editor)() else {
            return;
        };
        let Some(mut choices) = shared_choices(&editor.cell_formats()) else {
            return;
        };
        change(Arc::make_mut(&mut choices), &editor);
        editor.set_cell_format(Format::PopUp(choices));
    }

    /// Adds an item, whose name can be typed at once.
    fn add_item(&self) {
        self.change(|choices, editor| {
            if choices.items.len() < MOST_CHOICES {
                let name = item_name(choices.items.len() + 1);
                choices.items.push(Choice::typed(&name, &editor.locale()));
            }
        });
        let name = self.items.borrow().last().map(|item| item.name.clone());
        if let Some(name) = name {
            name.start_editing();
            name.select_region(0, -1);
        }
    }

    /// Gives an item the name typed in its row; without one it keeps what
    /// it had.
    fn rename(&self, index: usize, text: &str) {
        let Some(editor) = (self.editor)() else {
            return;
        };
        let Some(choices) = shared_choices(&editor.cell_formats()) else {
            return;
        };
        let was = choices.items.get(index).map(|i| i.text(&editor.locale()));
        if was.as_deref() == Some(text) {
            return;
        }
        if text.trim().is_empty() {
            self.name_rows(&choices, &editor);
            return;
        }
        self.change(|choices, editor| {
            if let Some(item) = choices.items.get_mut(index) {
                *item = Choice::typed(text, &editor.locale());
            }
        });
    }

    fn move_item(&self, from: usize, to: usize) {
        let count = self.items.borrow().len();
        if from == to || from.max(to) >= count {
            return;
        }
        let row = |at: usize| self.items.borrow().get(at).map(|item| item.row.clone());
        let focused = row(from).is_some_and(|row| row.focus_child().is_some() || row.has_focus());
        self.change(|choices, _| {
            let item = choices.items.remove(from);
            choices.items.insert(to, item);
        });
        if let Some(row) = row(to).filter(|_| focused) {
            row.grab_focus();
        }
    }

    /// The row of the item at `index`: a drag or Alt and an arrow move it.
    fn item_row(self: &Rc<Self>, index: usize) -> ItemRow {
        let handle = gtk::Image::from_icon_name("list-drag-handle-symbolic");
        handle.set_cursor_from_name(Some("grab"));
        handle.set_tooltip_text(Some(&tr(
            "Drag to move the item, or press Alt+Up or Alt+Down",
        )));
        let name = gtk::EditableLabel::builder()
            .hexpand(true)
            .valign(gtk::Align::Center)
            .build();
        labelled(&name, &item_name(index + 1));
        let delete = gtk::Button::builder()
            .icon_name("user-trash-symbolic")
            .tooltip_text(tr("Delete Item"))
            .valign(gtk::Align::Center)
            .build();
        labelled(&delete, &tr("Delete Item"));
        let line = gtk::Box::builder()
            .spacing(12)
            .margin_start(12)
            .margin_end(12)
            .margin_top(8)
            .margin_bottom(8)
            .build();
        line.append(&handle);
        line.append(&name);
        line.append(&delete);
        let row = adw::PreferencesRow::builder()
            .child(&line)
            .activatable(false)
            .build();
        let weak = Rc::downgrade(self);
        name.connect_editing_notify(move |name| {
            if let Some(this) = weak.upgrade().filter(|_| !name.is_editing()) {
                this.rename(index, &name.text());
            }
        });
        let weak = Rc::downgrade(self);
        delete.connect_clicked(move |_| {
            if let Some(this) = weak.upgrade() {
                this.change(|choices, _| {
                    // A menu has an item at least.
                    if choices.items.len() > 1 && index < choices.items.len() {
                        choices.items.remove(index);
                    }
                });
            }
        });
        let keys = gtk::ShortcutController::new();
        keys.set_propagation_phase(gtk::PropagationPhase::Capture);
        for (key, step) in [("<Alt>Up", -1), ("<Alt>Down", 1)] {
            let weak = Rc::downgrade(self);
            keys.add_shortcut(gtk::Shortcut::new(
                gtk::ShortcutTrigger::parse_string(key),
                Some(gtk::CallbackAction::new(move |_, _| {
                    if let (Some(this), Some(to)) = (weak.upgrade(), index.checked_add_signed(step))
                    {
                        this.move_item(index, to);
                    }
                    glib::Propagation::Stop
                })),
            ));
        }
        row.add_controller(keys);
        let drag = gtk::DragSource::builder()
            .actions(gdk::DragAction::MOVE)
            .build();
        drag.connect_prepare(move |_, _, _| {
            let dragged = format!("{DRAGGED}{index}").to_value();
            Some(gdk::ContentProvider::for_value(&dragged))
        });
        handle.add_controller(drag);
        let drop = gtk::DropTarget::new(glib::Type::STRING, gdk::DragAction::MOVE);
        let weak = Rc::downgrade(self);
        let target = row.downgrade();
        drop.connect_drop(move |drop, value, _, y| {
            let (Some(this), Some(target)) = (weak.upgrade(), target.upgrade()) else {
                return false;
            };
            let count = this.items.borrow().len();
            let Some(from) = crate::formatting::dragged_index(drop, value, DRAGGED, count) else {
                return false;
            };
            let after = y > f64::from(target.height()) / 2.0;
            this.move_item(from, dropped_at(from, index, after));
            true
        });
        row.add_controller(drop);
        ItemRow { row, name }
    }

    fn name_rows(&self, choices: &Choices, editor: &TextEditor) {
        let locale = editor.locale();
        for (item, row) in choices.items.iter().zip(self.items.borrow().iter()) {
            let text = item.text(&locale);
            if !row.name.is_editing() && row.name.text() != text {
                row.name.set_text(&text);
            }
        }
    }

    /// Has the rows go.
    pub(super) fn hide(&self) {
        self.add.set_visible(false);
        rows::Row::show(&self.start, false);
        self.last.set_visible(false);
    }

    /// Shows the menu that the cells share. Cells with menus of their own
    /// show no items: a change would give them all the same.
    pub(super) fn show(self: &Rc<Self>, editor: &TextEditor, formats: &[Format]) {
        self.last.set_visible(true);
        let choices = shared_choices(formats);
        self.updating.set(true);
        let shown = choices.is_some();
        self.add.set_visible(shown);
        rows::Row::show(&self.start, shown);
        let count = choices.as_ref().map_or(0, |c| c.items.len());
        let had = self.items.borrow().len();
        if let Some(group) = self.group.borrow().as_ref()
            && count != had
        {
            let gone: Vec<ItemRow> = self.items.borrow_mut().drain(count.min(had)..).collect();
            for item in gone {
                group.remove(&item.row);
            }
            if count > had {
                // A group takes rows at its end alone.
                group.remove(&self.add);
                group.remove(&self.start);
                group.remove(&self.last);
                for index in had..count {
                    let row = self.item_row(index);
                    group.add(&row.row);
                    self.items.borrow_mut().push(row);
                }
                self.add_last(group);
            }
        }
        if let Some(choices) = &choices {
            self.name_rows(choices, editor);
            self.add.set_sensitive(count < MOST_CHOICES);
            self.start.set_selected(u32::from(choices.blank));
        }
        self.updating.set(false);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::editing::surfaces_test::{last, on_every_surface, select_cells};
    use desk_model::table::{Content, Num};

    /// T089, AC-22 (NS-0377, NS-1612): the items are added, renamed, moved
    /// and deleted, and the cell follows the one it has.
    #[test]
    fn b122_ac22_t089_the_items_of_a_menu_are_edited() {
        crate::with_gtk(|| {
            on_every_surface(|editor, surface| {
                if surface != "sheet" {
                    return;
                }
                editor.insert_table();
                let id = last(editor);
                select_cells(editor, id, (1, 1), (1, 1));
                editor.set_cell_format(editor.fitted_control(Format::PopUp(Arc::default())));
                let of = editor.clone();
                let pane = super::super::FormatRows::new(Rc::new(move || Some(of.clone()))).0;
                let items = &pane.items;
                pane.show(editor);
                let names = || -> Vec<String> {
                    pane.show(editor);
                    let items = items.items.borrow();
                    items.iter().map(|item| item.name.text().into()).collect()
                };
                let content = || {
                    let table = editor.table_selection().unwrap().0;
                    table.cell(1, 1).content.clone()
                };
                assert_eq!(names(), ["Item 1", "Item 2", "Item 3"]);
                items.change(|choices, editor| {
                    choices
                        .items
                        .push(Choice::typed("Item 4", &editor.locale()));
                });
                assert_eq!(names().len(), 4);
                items.rename(0, "7");
                assert_eq!(content(), Content::Number(Num(7.0)));
                items.rename(1, "  ");
                assert_eq!(names(), ["7", "Item 2", "Item 3", "Item 4"]);
                items.move_item(0, 2);
                assert_eq!(names(), ["Item 2", "Item 3", "7", "Item 4"]);
                assert_eq!(content(), Content::Number(Num(7.0)));
                items.start.set_selected(1);
                // Without its item, the cell starts again: here, blank.
                items.change(|choices, _| {
                    choices.items.remove(2);
                });
                assert_eq!(names(), ["Item 2", "Item 3", "Item 4"]);
                assert_eq!(content(), Content::Empty);
                // The row of the custom formats stays the last.
                let list = items.last.widget().parent().unwrap();
                assert_eq!(
                    list.last_child().as_ref(),
                    Some(items.last.widget().upcast_ref())
                );
            });
        });
    }
}

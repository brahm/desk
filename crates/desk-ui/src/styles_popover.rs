// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The button of the style in use, whose popover lists the styles of its
//! kind, each drawn as it looks, as the List Styles popover of iWork does
//! (mockup writer/410): a click applies a style, + makes one from the
//! selection, and the arrow of a style opens the menu of its commands.

use std::cell::RefCell;
use std::rc::Rc;

use adw::prelude::*;
use desk_model::StyleId;
use gtk::{gio, glib};

use crate::formatting::labelled;
use crate::i18n::tr;

/// The tallest that the list grows before it scrolls, in pixels.
const MAX_HEIGHT: i32 = 540;

/// A style of the list.
pub struct Entry {
    /// The style, or none for the choice of no style.
    pub id: Option<StyleId>,
    /// Its name.
    pub name: String,
    /// How it looks, before its name.
    pub sample: Option<gtk::Widget>,
    /// Whether it is the style in use.
    pub current: bool,
}

/// The button and its popover.
pub struct StylesPopover {
    button: gtk::MenuButton,
    popover: gtk::Popover,
    list: gtk::ListBox,
    ids: RefCell<Vec<Option<StyleId>>>,
    menu: gio::Menu,
    entries: Box<dyn Fn() -> Vec<Entry>>,
}

impl StylesPopover {
    /// The popover named `title`, with the action that makes a new style,
    /// the menu of each style, whose commands act on the style that
    /// `styles.choose` names, the styles, read each time it opens, and
    /// what a click on one does.
    pub fn new(
        title: &str,
        new_action: &str,
        menu: gio::Menu,
        entries: impl Fn() -> Vec<Entry> + 'static,
        chosen: impl Fn(Option<StyleId>) + 'static,
    ) -> Rc<Self> {
        let add = gtk::Button::builder()
            .icon_name("list-add-symbolic")
            .action_name(new_action)
            .tooltip_text(tr("New Style from Selection"))
            .build();
        labelled(&add, &tr("New Style from Selection"));
        let heading = crate::ready::heading(title);
        heading.set_hexpand(true);
        let header = gtk::Box::builder().spacing(6).build();
        header.append(&heading);
        header.append(&add);
        let list = gtk::ListBox::builder()
            .selection_mode(gtk::SelectionMode::None)
            .css_classes(["boxed-list"])
            .build();
        labelled(&list, title);
        let scrolled = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .propagate_natural_height(true)
            .max_content_height(MAX_HEIGHT)
            .child(&list)
            .build();
        let content = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .spacing(12)
            .width_request(280)
            .build();
        content.append(&header);
        content.append(&scrolled);
        let popover = gtk::Popover::builder().child(&content).build();
        // The dialog of the new style takes its place.
        let weak = popover.downgrade();
        add.connect_clicked(move |_| {
            if let Some(popover) = weak.upgrade() {
                popover.popdown();
            }
        });
        let button = gtk::MenuButton::builder()
            .popover(&popover)
            .valign(gtk::Align::Center)
            .build();
        let this = Rc::new(Self {
            button,
            popover,
            list,
            ids: RefCell::default(),
            menu,
            entries: Box::new(entries),
        });
        let weak = Rc::downgrade(&this);
        this.button.set_create_popup_func(move |_| {
            if let Some(this) = weak.upgrade() {
                this.fill();
            }
        });
        let weak = Rc::downgrade(&this);
        this.list.connect_row_activated(move |_, row| {
            let Some(this) = weak.upgrade() else { return };
            let id = usize::try_from(row.index())
                .ok()
                .and_then(|index| this.ids.borrow().get(index).copied());
            this.popover.popdown();
            if let Some(id) = id {
                chosen(id);
            }
        });
        this
    }

    /// The button, for the end of a row.
    pub fn button(&self) -> &gtk::MenuButton {
        &self.button
    }

    fn fill(&self) {
        let entries = (self.entries)();
        self.list.remove_all();
        *self.ids.borrow_mut() = entries.iter().map(|e| e.id).collect();
        for entry in entries {
            let row = adw::ActionRow::builder()
                .use_markup(false)
                .title(&entry.name)
                .activatable(true)
                .build();
            if let Some(sample) = &entry.sample {
                row.add_prefix(sample);
            }
            if entry.current {
                let check = gtk::Image::builder()
                    .icon_name("object-select-symbolic")
                    .accessible_role(gtk::AccessibleRole::Img)
                    .build();
                labelled(&check, &tr("In use"));
                row.add_suffix(&check);
            }
            if let Some(id) = entry.id {
                row.add_suffix(&self.commands(id));
            }
            self.list.append(&row);
        }
    }

    /// The button of the menu of a style.
    fn commands(&self, id: StyleId) -> gtk::MenuButton {
        let button = gtk::MenuButton::builder()
            .icon_name("go-next-symbolic")
            .menu_model(&self.menu)
            .tooltip_text(tr("Style Commands"))
            .valign(gtk::Align::Center)
            .build();
        labelled(&button, &tr("Style Commands"));
        button.connect_active_notify(move |button| {
            if button.is_active()
                && let Err(error) =
                    button.activate_action("styles.choose", Some(&id.get().to_variant()))
            {
                glib::g_warning!("desk", "no commands for the style: {error}");
            }
        });
        // A command changes the list or opens a dialog: either way, the
        // list leaves with the menu.
        if let Some(menu) = button.popover() {
            let list = self.popover.downgrade();
            menu.connect_closed(move |_| {
                if let Some(list) = list.upgrade() {
                    list.popdown();
                }
            });
        }
        button
    }

    /// The names of the styles, as the popover shows them when it opens.
    #[cfg(test)]
    pub fn names(&self) -> Vec<String> {
        self.fill();
        let mut names = Vec::new();
        let mut index = 0;
        while let Some(row) = self.list.row_at_index(index) {
            names.push(row.downcast::<adw::ActionRow>().expect("a row").title());
            index += 1;
        }
        names.into_iter().map(Into::into).collect()
    }

    /// Clicks the style of a name.
    #[cfg(test)]
    pub fn choose(&self, name: &str) {
        let index = self.names().iter().position(|n| n == name);
        let index = index.expect("a style of that name") as i32;
        let row = self.list.row_at_index(index).expect("it is a row");
        self.list.emit_by_name::<()>("row-activated", &[&row]);
    }
}

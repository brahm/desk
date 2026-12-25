// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The button of the style in use, whose popover lists the styles of its
//! kind, each drawn as it looks, as the popovers of the styles of iWork do
//! (mockups writer/67, 410 and 411): a click applies a style, + makes one
//! from the selection, and the arrow of a style opens the menu of its
//! commands.

use std::cell::RefCell;
use std::rc::Rc;

use adw::prelude::*;
use desk_model::{CharFormat, StyleId};
use gtk::{gio, glib};

use crate::formatting::labelled;
use crate::i18n::tr;
use crate::style_looks::markup;

/// The tallest that the list grows before it scrolls, in pixels.
const MAX_HEIGHT: i32 = 540;

/// A style of the list.
pub struct Entry {
    /// The style, or none for the choice of no style.
    pub id: Option<StyleId>,
    /// Its name.
    pub name: String,
    /// The look that its name is drawn in, when it has one.
    pub look: Option<CharFormat>,
    /// How it looks, before its name.
    pub sample: Option<gtk::Widget>,
    /// Whether it is the style in use.
    pub current: bool,
    /// Whether the selection overrides it, being the style in use.
    pub changed: bool,
}

/// The name of a style in use, with an asterisk when the selection
/// overrides it.
pub fn in_use(name: &str, changed: bool) -> String {
    format!("{name}{}", if changed { "*" } else { "" })
}

/// The styles that a popover lists, read each time it opens.
type Entries = Box<dyn Fn() -> Vec<Entry>>;

/// The button and its popover.
pub struct StylesPopover {
    button: gtk::MenuButton,
    popover: gtk::Popover,
    list: gtk::ListBox,
    ids: RefCell<Vec<Option<StyleId>>>,
    menu: gio::Menu,
    /// The action that gives the style in use the look of the selection,
    /// for the lists that show it as the row selected, with Update when it
    /// is overridden, and not with a check (mockup writer/67).
    update: Option<&'static str>,
    entries: Entries,
}

impl StylesPopover {
    /// The popover named `title`, with the action that makes a new style,
    /// the menu of each style, whose commands act on the style that
    /// `styles.choose` names, the action of Update, for the lists that have
    /// it, the styles, read each time it opens, and what a click on one
    /// does.
    pub fn new(
        title: &str,
        new_action: &str,
        menu: gio::Menu,
        update: Option<&'static str>,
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
            .selection_mode(match update {
                Some(_) => gtk::SelectionMode::Single,
                None => gtk::SelectionMode::None,
            })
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
            update,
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
            let name = in_use(&entry.name, entry.changed);
            let row = adw::ActionRow::builder()
                .use_markup(entry.look.is_some())
                .title(match &entry.look {
                    Some(look) => markup(&name, look),
                    None => name,
                })
                .title_lines(1)
                .activatable(true)
                .build();
            if let Some(sample) = &entry.sample {
                row.add_prefix(sample);
            }
            if entry.current && self.update.is_none() {
                let check = gtk::Image::builder()
                    .icon_name("object-select-symbolic")
                    .accessible_role(gtk::AccessibleRole::Img)
                    .build();
                labelled(&check, &tr("In use"));
                row.add_suffix(&check);
            }
            if let Some(update) = self.update.filter(|_| entry.changed) {
                row.add_suffix(&self.update_button(update));
            }
            if let Some(id) = entry.id {
                row.add_suffix(&self.commands(id));
            }
            self.list.append(&row);
            if entry.current && self.update.is_some() {
                self.list.select_row(Some(&row));
            }
        }
    }

    /// Update, which gives the style in use the look of the selection.
    fn update_button(&self, action: &str) -> gtk::Button {
        let button = gtk::Button::builder()
            .label(tr("Update"))
            .action_name(action)
            .tooltip_text(tr("Redefine the Style from the Selection"))
            .valign(gtk::Align::Center)
            .css_classes(["flat"])
            .build();
        let popover = self.popover.downgrade();
        button.connect_clicked(move |_| {
            if let Some(popover) = popover.upgrade() {
                popover.popdown();
            }
        });
        button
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
        if self.update.is_some() {
            button.add_css_class("flat");
        }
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
            let row = row.downcast::<adw::ActionRow>().expect("a row");
            let title = match row.uses_markup() {
                true => gtk::pango::parse_markup(&row.title(), '\0').unwrap().1,
                false => row.title(),
            };
            names.push(title.into());
            index += 1;
        }
        names
    }

    /// The name of the row selected, in a list that marks the style in use
    /// so.
    #[cfg(test)]
    pub fn selected(&self) -> Option<String> {
        let names = self.names();
        let row = self.list.selected_row()?;
        names.get(row.index() as usize).cloned()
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

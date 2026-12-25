// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The context menu of one item of a list of samples, as a shape of the
//! library or an object style: the right button, a long press and the Menu
//! key open it.

use adw::prelude::*;
use gtk::{gdk, gio, glib};

/// Opens the menu that `menu` gives for `item`, at the pointer or under
/// the item.
pub(crate) fn connect(item: &impl IsA<gtk::Widget>, menu: impl Fn() -> gio::Menu + 'static) {
    let weak = item.as_ref().downgrade();
    let show = std::rc::Rc::new(move |at: Option<(f64, f64)>| {
        if let Some(item) = weak.upgrade() {
            open(&item, &menu(), at);
        }
    });
    let click = gtk::GestureClick::builder().button(3).build();
    let of = show.clone();
    click.connect_pressed(move |gesture, _, x, y| {
        gesture.set_state(gtk::EventSequenceState::Claimed);
        of(Some((x, y)));
    });
    let press = gtk::GestureLongPress::builder().touch_only(true).build();
    let of = show.clone();
    press.connect_pressed(move |gesture, x, y| {
        gesture.set_state(gtk::EventSequenceState::Claimed);
        of(Some((x, y)));
    });
    let keys = gtk::EventControllerKey::new();
    keys.connect_key_pressed(move |_, key, _, state| {
        let shift = state.contains(gdk::ModifierType::SHIFT_MASK);
        if key == gdk::Key::Menu || (key == gdk::Key::F10 && shift) {
            show(None);
            return glib::Propagation::Stop;
        }
        glib::Propagation::Proceed
    });
    item.add_controller(click);
    item.add_controller(press);
    item.add_controller(keys);
    // An item deleted from its own menu goes before the menu has closed.
    item.connect_destroy(|item| {
        while let Some(menu) = item.last_child().and_downcast::<gtk::PopoverMenu>() {
            menu.unparent();
        }
    });
}

/// Opens a menu at a point of an item that [`connect`] prepared, or under
/// it.
pub(crate) fn open(item: &impl IsA<gtk::Widget>, menu: &gio::Menu, at: Option<(f64, f64)>) {
    let menu = gtk::PopoverMenu::from_model(Some(menu));
    menu.set_parent(item);
    menu.set_has_arrow(false);
    if let Some((x, y)) = at {
        menu.set_pointing_to(Some(&gdk::Rectangle::new(x as i32, y as i32, 1, 1)));
    }
    // The item chosen is done after the menu closes.
    menu.connect_closed(|menu| {
        let menu = menu.clone();
        glib::idle_add_local_once(move || menu.unparent());
    });
    // GTK puts the lines between the sections of a new menu in at its next
    // idle time, and a menu that is open already does not grow for them.
    let menu = menu.downgrade();
    glib::idle_add_local_once(move || {
        if let Some(menu) = menu.upgrade().filter(|menu| menu.parent().is_some()) {
            menu.popup();
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Delete Style and Delete of a shape of the user take the sample away
    /// while its menu closes: the menu goes with it.
    #[test]
    fn pxv_48_a_menu_goes_with_its_item() {
        crate::with_gtk(|| {
            let item = gtk::Button::new();
            let window = gtk::Window::builder().child(&item).build();
            window.present();
            let model = gio::Menu::new();
            model.append(Some("Delete"), Some("win.delete"));
            let of = model.clone();
            connect(&item, move || of.clone());
            open(&item, &model, None);
            let menu = item.last_child().and_downcast::<gtk::PopoverMenu>();
            let menu = menu.expect("the menu is a child of the item").downgrade();
            drop(item);
            window.set_child(gtk::Widget::NONE);
            while glib::MainContext::default().iteration(false) {}
            assert!(menu.upgrade().is_none(), "the menu is left behind");
            window.destroy();
        });
    }
}

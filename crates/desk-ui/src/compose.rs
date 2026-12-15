// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Dead keys in the text fields of a window, when the input method lets
//! them through (B-111).
//!
//! Since GTK 4.20 the input method of GTK on Wayland leaves dead keys and
//! Compose to an input method of the compositor. Without one, as in KDE
//! Plasma by default, a field typed "nao" for "não". The document of Desk
//! Writer composes them itself (`TextEditor::connect_keyboard`); this does
//! the same for the fields: the input method of the field still goes
//! first, and a dead key it leaves reaches the window, which starts a
//! sequence of the simple input method of GTK.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use glib::translate::IntoGlib;
use gtk::prelude::*;
use gtk::{gdk, glib};

/// Whether a key starts a sequence that composes a letter: a dead key,
/// as the accents of a Brazilian keyboard, or Compose (W065).
pub(crate) fn is_compose_key(key: gdk::Key) -> bool {
    let value = key.into_glib();
    let dead = gdk::Key::dead_grave.into_glib()..=gdk::Key::dead_longsolidusoverlay.into_glib();
    dead.contains(&value) || key == gdk::Key::Multi_key
}

/// Composes in the fields of a window the dead keys that their input
/// method leaves.
pub(crate) fn attach(window: &gtk::Window) {
    let compose = gtk::IMContextSimple::new();
    // The field of the sequence open, if one is.
    let open: Rc<RefCell<Option<glib::WeakRef<gtk::Widget>>>> = Rc::default();
    // Counts the sequences begun, so that the end of one does not clear
    // the next.
    let begun: Rc<Cell<u64>> = Rc::default();

    // A dead key that no field took bubbles up to the window.
    let start = gtk::EventControllerKey::new();
    let (context, field_of, count) = (compose.clone(), open.clone(), begun.clone());
    start.connect_key_pressed(move |keys, key, _, _| {
        let field = keys
            .widget()
            .and_downcast::<gtk::Window>()
            .and_then(|w| GtkWindowExt::focus(&w));
        let Some(field) = field.filter(|f| is_compose_key(key) && writable(f).is_some()) else {
            return glib::Propagation::Proceed;
        };
        context.set_client_widget(Some(&field));
        if keys
            .current_event()
            .is_some_and(|event| context.filter_keypress(&event))
        {
            *field_of.borrow_mut() = Some(field.downgrade());
            count.set(count.get() + 1);
            return glib::Propagation::Stop;
        }
        glib::Propagation::Proceed
    });
    window.add_controller(start);

    // The keys of a sequence go to it before the field, which would type
    // the letter without its accent.
    let sequence = gtk::EventControllerKey::new();
    sequence.set_propagation_phase(gtk::PropagationPhase::Capture);
    let (context, field_of) = (compose.clone(), open.clone());
    sequence.connect_key_pressed(move |keys, _, _, _| {
        // Read before the key, whose letter clears it.
        let composing = field_of.borrow().is_some();
        if composing
            && keys
                .current_event()
                .is_some_and(|event| context.filter_keypress(&event))
        {
            glib::Propagation::Stop
        } else {
            glib::Propagation::Proceed
        }
    });
    window.add_controller(sequence);

    // A sequence ends with its letter, which goes in the field that began
    // it, or when it is dropped.
    // The field shows no accent pending while a sequence is open, only
    // the letter it gives.
    // shortcut: no pending accent in a field, when a user misses it
    // The end of the preedit comes just before the letter; a sequence
    // dropped, as by Escape, gives none, and ends once the key is done,
    // unless a dead key typed fast already began the next.
    let field_of = open.clone();
    compose.connect_preedit_end(move |_| {
        let (field_of, count) = (field_of.clone(), begun.clone());
        let ended = count.get();
        glib::idle_add_local_once(move || {
            if count.get() == ended {
                field_of.borrow_mut().take();
            }
        });
    });
    let field_of = open.clone();
    compose.connect_commit(move |_, text| {
        let field = field_of.borrow_mut().take().and_then(|f| f.upgrade());
        match field.as_ref().and_then(writable) {
            Some(Field::Line(editable)) => {
                editable.delete_selection();
                let mut at = editable.position();
                editable.insert_text(text, &mut at);
                editable.set_position(at);
            }
            Some(Field::Lines(view)) => {
                let buffer = view.buffer();
                buffer.delete_selection(true, true);
                buffer.insert_interactive_at_cursor(text, true);
            }
            None => {}
        }
    });
    // The focus moving to another widget, or leaving the window, drops
    // the sequence.
    let drop_sequence = move || {
        if open.borrow_mut().take().is_some() {
            compose.reset();
        }
    };
    let drop = drop_sequence.clone();
    window.connect_focus_widget_notify(move |_| drop());
    window.connect_is_active_notify(move |window| {
        if !window.is_active() {
            drop_sequence();
        }
    });
}

/// A field that takes typing.
enum Field {
    Line(gtk::Editable),
    Lines(gtk::TextView),
}

/// The field a widget in focus is, when it can be typed in.
fn writable(widget: &gtk::Widget) -> Option<Field> {
    if let Some(view) = widget.downcast_ref::<gtk::TextView>() {
        return view.is_editable().then(|| Field::Lines(view.clone()));
    }
    let editable = widget.downcast_ref::<gtk::Editable>()?;
    editable
        .is_editable()
        .then(|| Field::Line(editable.clone()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn w065_dead_keys_and_compose_start_a_sequence() {
        for key in [
            gdk::Key::dead_acute,
            gdk::Key::dead_tilde,
            gdk::Key::dead_circumflex,
            gdk::Key::dead_grave,
            gdk::Key::dead_diaeresis,
            gdk::Key::Multi_key,
        ] {
            assert!(is_compose_key(key), "{key:?}");
        }
        for key in [
            gdk::Key::a,
            gdk::Key::ccedilla,
            gdk::Key::space,
            gdk::Key::Return,
        ] {
            assert!(!is_compose_key(key), "{key:?}");
        }
    }
}

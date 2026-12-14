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

use std::cell::Cell;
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
    let composing = Rc::new(Cell::new(false));

    // A dead key that no field took bubbles up to the window.
    let start = gtk::EventControllerKey::new();
    let (context, open) = (compose.clone(), composing.clone());
    start.connect_key_pressed(move |keys, key, _, _| {
        let field = keys.widget().and_then(|w| w.root()).and_then(|r| r.focus());
        if !is_compose_key(key) || field.as_ref().and_then(writable).is_none() {
            return glib::Propagation::Proceed;
        }
        context.set_client_widget(field.as_ref());
        if keys
            .current_event()
            .is_some_and(|event| context.filter_keypress(&event))
        {
            open.set(true);
            return glib::Propagation::Stop;
        }
        glib::Propagation::Proceed
    });
    window.add_controller(start);

    // The keys of a sequence go to it before the field, which would type
    // the letter without its accent.
    let sequence = gtk::EventControllerKey::new();
    sequence.set_propagation_phase(gtk::PropagationPhase::Capture);
    let (context, open) = (compose.clone(), composing.clone());
    sequence.connect_key_pressed(move |keys, _, _, _| {
        if open.get()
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

    // A sequence ends with its letter, or when it is dropped: the focus
    // leaving the window drops it.
    // shortcut: the field does not show the accent pending while a
    // sequence is open, only the letter it gives; upgrade when a user
    // misses it, by drawing the preedit over the field.
    let open = composing.clone();
    compose.connect_preedit_end(move |_| open.set(false));
    let open = composing.clone();
    let weak = window.downgrade();
    compose.connect_commit(move |_, text| {
        open.set(false);
        let field = weak.upgrade().and_then(|w| GtkWindowExt::focus(&w));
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
    let context = compose.clone();
    window.connect_is_active_notify(move |window| {
        if !window.is_active() {
            context.reset();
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

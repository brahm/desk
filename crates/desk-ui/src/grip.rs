// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! A handle that the pointer drags along a bar, as those of the levels of
//! an image and of the waveform of a recording: the arrow keys move it, and
//! a screen reader says its value and sets it.

use gtk::prelude::*;
use gtk::subclass::prelude::*;
use gtk::{gdk, glib};

use crate::formatting::labelled;

mod imp {
    use super::*;
    use std::cell::RefCell;

    /// What a value set by a screen reader calls.
    type Set = Box<dyn Fn(f64)>;

    #[derive(Default)]
    pub struct Grip {
        pub set: RefCell<Option<Set>>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Grip {
        const NAME: &'static str = "DeskGrip";
        type Type = super::Grip;
        type ParentType = gtk::DrawingArea;
        type Interfaces = (gtk::AccessibleRange,);
    }

    impl ObjectImpl for Grip {}
    impl WidgetImpl for Grip {}
    impl DrawingAreaImpl for Grip {}
    impl AccessibleImpl for Grip {}

    impl AccessibleRangeImpl for Grip {
        fn set_current_value(&self, value: f64) -> bool {
            let set = self.set.borrow();
            if let Some(set) = &*set {
                set(value);
            }
            set.is_some()
        }
    }
}

glib::wrapper! {
    /// The handle, which draws itself as the draw function it is given.
    pub struct Grip(ObjectSubclass<imp::Grip>)
        @extends gtk::DrawingArea, gtk::Widget,
        @implements gtk::Accessible, gtk::AccessibleRange, gtk::Buildable, gtk::ConstraintTarget;
}

impl Grip {
    /// A handle of a name, which is its tip too.
    pub fn new(name: &str) -> Self {
        let this: Self = glib::Object::builder()
            .property("accessible-role", gtk::AccessibleRole::Slider)
            .property("focusable", true)
            .property("tooltip-text", name)
            .build();
        this.add_css_class("desk-level");
        labelled(&this, name);
        this
    }

    /// Says its value, and what it goes from and to.
    pub fn say(&self, value: f64, (least, most): (f64, f64)) {
        self.update_property(&[
            gtk::accessible::Property::ValueMin(least),
            gtk::accessible::Property::ValueMax(most),
            gtk::accessible::Property::ValueNow(value),
        ]);
    }

    /// Calls `f` with the value that a screen reader sets.
    pub fn connect_set(&self, f: impl Fn(f64) + 'static) {
        self.imp().set.replace(Some(Box::new(f)));
    }

    /// Calls `f` with how many steps a key moves it: one for an arrow, ten
    /// for a page, and to an end for Home and End.
    pub fn connect_stepped(&self, f: impl Fn(f64) + 'static) {
        let keys = gtk::EventControllerKey::new();
        keys.connect_key_pressed(move |_, key, _, _| {
            f(match key {
                gdk::Key::Left | gdk::Key::Down | gdk::Key::KP_Left | gdk::Key::KP_Down => -1.0,
                gdk::Key::Right | gdk::Key::Up | gdk::Key::KP_Right | gdk::Key::KP_Up => 1.0,
                gdk::Key::Page_Down | gdk::Key::KP_Page_Down => -10.0,
                gdk::Key::Page_Up | gdk::Key::KP_Page_Up => 10.0,
                gdk::Key::Home | gdk::Key::KP_Home => f64::NEG_INFINITY,
                gdk::Key::End | gdk::Key::KP_End => f64::INFINITY,
                _ => return glib::Propagation::Proceed,
            });
            glib::Propagation::Stop
        });
        self.add_controller(keys);
    }
}

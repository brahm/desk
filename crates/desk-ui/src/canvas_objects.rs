// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The objects of the canvas in the accessibility tree (SF-69, GNM-04). The
//! pages are drawn on one widget, so each object of a page in sight has a
//! widget over it that draws nothing and takes no press, with the role, the
//! name, the description and the place of the object. A screen reader finds
//! them there, and selects one by its action.

use std::cell::RefCell;

use desk_model::NodeId;
use gtk::glib;
use gtk::prelude::*;
use gtk::subclass::prelude::*;

/// An object as assistive technologies find it on its page.
#[derive(Clone, Debug, PartialEq)]
pub struct CanvasObject {
    /// What its action selects: the object, or the one that holds it.
    pub id: NodeId,
    pub role: gtk::AccessibleRole,
    pub name: String,
    pub description: String,
    /// The box that holds it, as it is turned, in pixels of the canvas: its
    /// left, top, width and height.
    pub place: (f64, f64, f64, f64),
    /// The objects of a group.
    pub members: Vec<CanvasObject>,
}

/// The action that selects the object.
const SELECT: &str = "object.select";

mod imp {
    use super::*;

    /// What the action of an object calls.
    type Select = Box<dyn Fn()>;

    #[derive(Default)]
    pub struct ObjectProxy {
        pub select: RefCell<Option<Select>>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for ObjectProxy {
        const NAME: &'static str = "DeskObjectProxy";
        type Type = super::ObjectProxy;
        type ParentType = gtk::Fixed;

        fn class_init(class: &mut Self::Class) {
            class.install_action(SELECT, None, |this, _, _| {
                if let Some(select) = &*this.imp().select.borrow() {
                    select();
                }
            });
        }
    }

    impl ObjectImpl for ObjectProxy {}
    impl WidgetImpl for ObjectProxy {}
    impl FixedImpl for ObjectProxy {}
}

glib::wrapper! {
    /// The widget of an object, which holds those of its members.
    pub struct ObjectProxy(ObjectSubclass<imp::ObjectProxy>)
        @extends gtk::Fixed, gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl ObjectProxy {
    fn new(object: &CanvasObject, select: &(impl Fn(NodeId) + Clone + 'static)) -> Self {
        let this: Self = glib::Object::builder()
            .property("accessible-role", object.role)
            .property("can-target", false)
            .build();
        this.update_property(&[gtk::accessible::Property::Label(&object.name)]);
        if !object.description.is_empty() {
            this.update_property(&[gtk::accessible::Property::Description(&object.description)]);
        }
        let (left, top, width, height) = object.place;
        this.set_size_request(width.ceil() as i32, height.ceil() as i32);
        for member in &object.members {
            let (x, y, ..) = member.place;
            this.put(&Self::new(member, select), x - left, y - top);
        }
        let (id, select) = (object.id, select.clone());
        this.imp()
            .select
            .replace(Some(Box::new(move || select(id))));
        this
    }
}

/// The objects of the pages in sight, over the canvas.
pub struct CanvasObjects {
    layer: gtk::Fixed,
    shown: RefCell<Vec<(CanvasObject, ObjectProxy)>>,
}

impl Default for CanvasObjects {
    fn default() -> Self {
        Self {
            layer: gtk::Fixed::builder().can_target(false).build(),
            shown: RefCell::default(),
        }
    }
}

impl CanvasObjects {
    /// The widget to put over the canvas.
    pub fn widget(&self) -> &gtk::Fixed {
        &self.layer
    }

    /// Shows these objects and no others. One that did not change keeps its
    /// widget, so that a screen reader that is on it stays there.
    pub fn show(&self, objects: Vec<CanvasObject>, select: impl Fn(NodeId) + Clone + 'static) {
        let mut old = self.shown.take();
        let mut shown: Vec<(CanvasObject, ObjectProxy)> = Vec::with_capacity(objects.len());
        for object in objects {
            let kept = old.iter().position(|(before, _)| *before == object);
            let widget = if let Some(kept) = kept {
                old.swap_remove(kept).1
            } else {
                let widget = ObjectProxy::new(&object, &select);
                self.layer.put(&widget, object.place.0, object.place.1);
                widget
            };
            // From back to front, the order in which they are read.
            widget.insert_after(&self.layer, shown.last().map(|(_, before)| before));
            shown.push((object, widget));
        }
        for (_, widget) in old {
            self.layer.remove(&widget);
        }
        self.shown.replace(shown);
    }
}

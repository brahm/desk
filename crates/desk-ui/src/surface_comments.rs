// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The comments on a sheet or a slide itself, over the canvas (T174, S158):
//! each a box that is always open, in the color of its author. Its heading
//! moves it, its corner resizes it, and its text is written in it, as in
//! Numbers and Keynote. The box keeps its place and its size on the sheet
//! or the slide at every zoom, and its text the size of the interface.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

use desk_model::{AuthorColor, NodeId};
use gtk::prelude::*;
use gtk::subclass::prelude::*;
use gtk::{gdk, glib};

use crate::formatting::labelled;
use crate::i18n::tr;

/// How long the text waits after the last key before it goes into the
/// document, as the presenter notes do.
const REST: Duration = Duration::from_millis(500);

/// The smallest box, in pixels: its heading and a line of text.
const SMALLEST: (f64, f64) = (150.0, 90.0);

/// The largest side of a box, in pixels, whatever its file asks for.
const LARGEST: f64 = 10_000.0;

/// The size of the corner that resizes a box, in pixels.
const CORNER: i32 = 16;

/// A place over the canvas, in pixels: left, top, width and height.
type Place = (f64, f64, f64, f64);

/// Where the pointer took a box, and the place of the box then.
type Taken = ((f64, f64), Place);

/// A comment as its box shows it.
#[derive(Clone, Debug, PartialEq)]
pub struct Shown {
    pub id: NodeId,
    /// The name of its author now, their color, and when it was written.
    pub author: String,
    pub color: AuthorColor,
    pub date: Option<String>,
    pub text: String,
    pub place: Place,
    /// Whether the document takes changes.
    pub editable: bool,
}

/// What a person does with a box.
#[derive(Clone, Debug, PartialEq)]
pub enum Said {
    /// The keyboard goes in it.
    Entered,
    /// The keyboard goes back to the document.
    Left,
    /// Its text is another. It joins the change before, when that is of
    /// the same visit to the text.
    Wrote { text: String, joins: bool },
    /// It is in another place, by its heading, or has another size, by its
    /// corner. A key held joins its changes.
    Placed {
        place: Place,
        resized: bool,
        joins: bool,
    },
    /// Delete.
    Deleted,
}

/// What the boxes tell the editor.
pub type Tell = Rc<dyn Fn(NodeId, Said)>;

mod imp {
    use super::*;

    #[derive(Default)]
    pub struct Layer;

    #[glib::object_subclass]
    impl ObjectSubclass for Layer {
        const NAME: &'static str = "DeskSurfaceComments";
        type Type = super::Layer;
        type ParentType = gtk::Fixed;
    }

    impl ObjectImpl for Layer {}
    impl WidgetImpl for Layer {
        /// The boxes take the presses on them, and the canvas the others.
        fn contains(&self, _x: f64, _y: f64) -> bool {
            false
        }
    }
    impl FixedImpl for Layer {}
}

glib::wrapper! {
    /// The layer of the boxes over the canvas.
    pub struct Layer(ObjectSubclass<imp::Layer>)
        @extends gtk::Fixed, gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

/// The boxes of the sheets or the slides in sight.
#[derive(Default)]
pub struct SurfaceComments {
    layer: Layer,
    boxes: RefCell<Vec<Rc<CommentBox>>>,
    /// The comment whose text takes the keyboard once it shows.
    wanted: Cell<Option<NodeId>>,
}

impl Default for Layer {
    fn default() -> Self {
        glib::Object::new()
    }
}

impl SurfaceComments {
    /// The widget to put over the canvas.
    pub fn widget(&self) -> &gtk::Fixed {
        self.layer.upcast_ref()
    }

    /// Shows these comments and no others. A box that is there stays, with
    /// the keyboard and the text being written in it.
    pub fn show(&self, comments: Vec<Shown>, tell: &Tell) {
        // The keyboard in a box that goes returns to the document, once
        // the text written there is in it, before any box changes.
        let holds = |b: &&Rc<CommentBox>| b.root.focus_child().is_some();
        let held = self.boxes.borrow().iter().find(holds).cloned();
        if let Some(held) = held.filter(|b| !comments.iter().any(|c| c.id == b.id)) {
            held.keep_text();
            held.say(Said::Left);
        }
        let mut old = self.boxes.take();
        let mut boxes = Vec::with_capacity(comments.len());
        for comment in comments {
            let kept = old.iter().position(|b| b.serves(&comment));
            let shown = match kept {
                Some(kept) => old.swap_remove(kept),
                None => CommentBox::new(&comment, tell),
            };
            shown.update(comment, &self.layer);
            boxes.push(shown);
        }
        for gone in old {
            self.layer.remove(&gone.root);
        }
        self.boxes.replace(boxes);
        self.give_keyboard();
    }

    /// Puts the keyboard in the text of a comment, now or once it shows.
    pub fn focus(&self, id: NodeId) {
        self.wanted.set(Some(id));
        self.give_keyboard();
    }

    fn give_keyboard(&self) {
        let Some(id) = self.wanted.get() else { return };
        let boxes = self.boxes.borrow();
        let Some(shown) = boxes.iter().find(|b| b.id == id) else {
            return;
        };
        self.wanted.set(None);
        let view = shown.view.clone();
        // Once the canvas has done with the keyboard.
        glib::idle_add_local_once(move || {
            view.grab_focus();
        });
    }
}

#[cfg(test)]
impl SurfaceComments {
    /// The boxes that show: their comments, places and texts.
    pub fn shown(&self) -> Vec<(NodeId, Place, String)> {
        let boxes = self.boxes.borrow();
        boxes.iter().map(|b| (b.id, b.place(), b.text())).collect()
    }

    /// Types in the box of a comment, as the keyboard does, and lets the
    /// text go into the document.
    pub fn write(&self, id: NodeId, text: &str) {
        let shown = self.boxes.borrow().iter().find(|b| b.id == id).cloned();
        let shown = shown.expect("no box");
        shown.view.buffer().insert_at_cursor(text);
        shown.keep_text();
    }

    /// Does with the box of a comment what a person does.
    pub fn say(&self, id: NodeId, said: Said) {
        let shown = self.boxes.borrow().iter().find(|b| b.id == id).cloned();
        shown.expect("no box").say(said);
    }
}

/// The box of a comment.
struct CommentBox {
    id: NodeId,
    root: gtk::Box,
    view: gtk::TextView,
    shown: RefCell<Option<Shown>>,
    tell: Tell,
    /// Whether text waits to go into the document, and whether some went
    /// since the keyboard came in.
    due: Cell<bool>,
    wrote: Cell<bool>,
    /// Set while the text of the document goes in the box.
    loading: Cell<bool>,
    /// Set while the pointer moves or resizes it.
    dragged: Cell<bool>,
}

impl CommentBox {
    fn new(comment: &Shown, tell: &Tell) -> Rc<Self> {
        let button = |icon: &str, name: &str| {
            let button = gtk::Button::builder()
                .icon_name(icon)
                .valign(gtk::Align::Start)
                .tooltip_text(name)
                .css_classes(["flat", "circular"])
                .build();
            labelled(&button, name);
            button
        };
        let previous = button("go-previous-symbolic", &tr("Previous Comment"));
        previous.set_action_name(Some("win.previous-comment"));
        let next = button("go-next-symbolic", &tr("Next Comment"));
        next.set_action_name(Some("win.next-comment"));
        let delete = button("user-trash-symbolic", &tr("Delete Comment"));
        let heading = crate::comments_page::heading(
            &comment.author,
            None,
            comment.date.as_deref(),
            &[&previous, &next, &delete],
        );
        let view = gtk::TextView::builder()
            .wrap_mode(gtk::WrapMode::WordChar)
            .accepts_tab(false)
            .left_margin(8)
            .right_margin(8)
            .bottom_margin(8)
            .build();
        view.update_property(&[gtk::accessible::Property::Label(&tr("Comment"))]);
        let text = gtk::Overlay::builder()
            .child(
                &gtk::ScrolledWindow::builder()
                    .child(&view)
                    .hscrollbar_policy(gtk::PolicyType::Never)
                    .vexpand(true)
                    .build(),
            )
            .build();
        // At the right in every language, as the place of the box is on the
        // canvas.
        let right = match view.direction() {
            gtk::TextDirection::Rtl => gtk::Align::Start,
            _ => gtk::Align::End,
        };
        let corner = gtk::Box::builder()
            .halign(right)
            .valign(gtk::Align::End)
            .width_request(CORNER)
            .height_request(CORNER)
            .css_classes(["desk-comment-corner"])
            .build();
        text.add_overlay(&corner);
        let root = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .accessible_role(gtk::AccessibleRole::Group)
            .css_classes(["desk-surface-comment", "desk-comments", comment.color.key()])
            .build();
        let name = tr("Comment by {author}").replace("{author}", &comment.author);
        root.update_property(&[gtk::accessible::Property::Label(&name)]);
        root.append(&heading);
        root.append(&text);
        let this = Rc::new(Self {
            id: comment.id,
            root,
            view,
            shown: RefCell::new(None),
            tell: tell.clone(),
            due: Cell::new(false),
            wrote: Cell::new(false),
            loading: Cell::new(false),
            dragged: Cell::new(false),
        });
        this.connect_handle(&heading, false);
        this.connect_handle(&corner, true);
        this.connect_text();
        let weak = Rc::downgrade(&this);
        delete.connect_clicked(move |_| {
            if let Some(this) = weak.upgrade() {
                this.due.set(false);
                this.say(Said::Deleted);
            }
        });
        this
    }

    fn say(&self, said: Said) {
        (self.tell)(self.id, said);
    }

    /// Whether this box can go on showing a comment: the same one, of the
    /// same author, with another text or place at most.
    fn serves(&self, comment: &Shown) -> bool {
        let shown = self.shown.borrow();
        shown.as_ref().is_some_and(|old| {
            (old.id, &old.author, old.color, &old.date)
                == (comment.id, &comment.author, comment.color, &comment.date)
        })
    }

    /// Shows the comment as it is now, on its layer.
    fn update(&self, comment: Shown, layer: &Layer) {
        if self.root.parent().is_none() {
            layer.put(&self.root, comment.place.0, comment.place.1);
        }
        if !self.dragged.get() {
            self.put(comment.place);
        }
        self.view.set_editable(comment.editable);
        // Text being written stays until it goes into the document.
        if !self.due.get() && self.text() != comment.text {
            self.loading.set(true);
            self.view.buffer().set_text(&comment.text);
            self.loading.set(false);
        }
        self.shown.replace(Some(comment));
    }

    /// Puts the box in a place, no smaller than its heading and a line.
    fn put(&self, (left, top, width, height): Place) {
        if let Some(layer) = self.root.parent().and_downcast::<gtk::Fixed>() {
            layer.move_(&self.root, left, top);
        }
        self.root.set_size_request(
            width.clamp(SMALLEST.0, LARGEST).round() as i32,
            height.clamp(SMALLEST.1, LARGEST).round() as i32,
        );
    }

    /// Where the box is, with the size that it has on the canvas: its
    /// heading may need more than the comment asks for.
    fn place(&self) -> Place {
        let place = self.shown.borrow().as_ref().map(|s| s.place);
        let (left, top, _, _) = place.unwrap_or_default();
        let (width, ..) = self.root.measure(gtk::Orientation::Horizontal, -1);
        let (height, ..) = self.root.measure(gtk::Orientation::Vertical, width);
        (left, top, f64::from(width), f64::from(height))
    }

    fn text(&self) -> String {
        let buffer = self.view.buffer();
        let (start, end) = buffer.bounds();
        buffer.text(&start, &end, false).into()
    }

    /// Puts the text written in the document.
    fn keep_text(&self) {
        if self.due.replace(false) {
            let joins = self.wrote.replace(true);
            let text = self.text();
            self.say(Said::Wrote { text, joins });
        }
    }

    fn connect_text(self: &Rc<Self>) {
        let weak = Rc::downgrade(self);
        self.view.buffer().connect_changed(move |_| {
            let Some(this) = weak.upgrade() else { return };
            if this.loading.get() || this.due.replace(true) {
                return;
            }
            let weak = weak.clone();
            glib::timeout_add_local_once(REST, move || {
                if let Some(this) = weak.upgrade() {
                    this.keep_text();
                }
            });
        });
        let focus = gtk::EventControllerFocus::new();
        let weak = Rc::downgrade(self);
        focus.connect_enter(move |_| {
            if let Some(this) = weak.upgrade() {
                this.say(Said::Entered);
            }
        });
        let weak = Rc::downgrade(self);
        focus.connect_leave(move |_| {
            if let Some(this) = weak.upgrade() {
                this.keep_text();
                this.wrote.set(false);
            }
        });
        self.root.add_controller(focus);
        let keys = gtk::EventControllerKey::new();
        let weak = Rc::downgrade(self);
        keys.connect_key_pressed(move |_, key, _, modifiers| {
            let enter = matches!(key, gdk::Key::Return | gdk::Key::KP_Enter);
            let done = enter && modifiers.contains(gdk::ModifierType::CONTROL_MASK);
            if !done && key != gdk::Key::Escape {
                return glib::Propagation::Proceed;
            }
            if let Some(this) = weak.upgrade() {
                this.say(Said::Left);
            }
            glib::Propagation::Stop
        });
        self.root.add_controller(keys);
    }

    /// The place after its heading, or its corner when `resizing`, moves so
    /// much, in pixels.
    fn moved(&self, from: Place, (dx, dy): (f64, f64), resizing: bool) -> Place {
        let (left, top, width, height) = from;
        if resizing {
            let (width, height) = (width + dx, height + dy);
            (left, top, width.max(SMALLEST.0), height.max(SMALLEST.1))
        } else {
            (left + dx, top + dy, width, height)
        }
    }

    /// Has the pointer and the arrow keys on `handle` move the box, or
    /// resize it.
    fn connect_handle(self: &Rc<Self>, handle: &gtk::Box, resizing: bool) {
        let (name, cursor) = if resizing {
            (tr("Resize Comment"), "se-resize")
        } else {
            (tr("Move Comment"), "move")
        };
        handle.set_focusable(true);
        handle.set_cursor_from_name(Some(cursor));
        handle.add_css_class("desk-comment-handle");
        handle.update_property(&[
            gtk::accessible::Property::Label(&name),
            gtk::accessible::Property::Description(&tr("Use the arrow keys")),
        ]);
        let drag = gtk::GestureDrag::new();
        // Where the pointer took it, over the canvas, and where the box was.
        // The pointer is measured over the canvas, as the handle moves too.
        let from: Rc<Cell<Option<Taken>>> = Rc::default();
        let over = {
            let weak = Rc::downgrade(self);
            move |handle: &gtk::Widget, x: f64, y: f64| {
                let layer = weak.upgrade()?.root.parent()?;
                let at = gtk::graphene::Point::new(x as f32, y as f32);
                let at = handle.compute_point(&layer, &at)?;
                Some((f64::from(at.x()), f64::from(at.y())))
            }
        };
        let weak = Rc::downgrade(self);
        drag.connect_drag_begin(glib::clone!(
            #[strong]
            from,
            #[strong]
            over,
            move |gesture, x, y| {
                let (Some(this), Some(handle)) = (weak.upgrade(), gesture.widget()) else {
                    return;
                };
                gesture.set_state(gtk::EventSequenceState::Claimed);
                handle.grab_focus();
                let editable = this.shown.borrow().as_ref().is_some_and(|s| s.editable);
                from.set(
                    over(&handle, x, y)
                        .filter(|_| editable)
                        .map(|at| (at, this.place())),
                );
            }
        ));
        let to = {
            let weak = Rc::downgrade(self);
            move |gesture: &gtk::GestureDrag, dx: f64, dy: f64| {
                let ((x0, y0), place) = from.get()?;
                let (x, y) = gesture.start_point()?;
                let (x, y) = over(&gesture.widget()?, x + dx, y + dy)?;
                let this = weak.upgrade()?;
                let to = this.moved(place, (x - x0, y - y0), resizing);
                Some((this, place, to))
            }
        };
        let moving = to.clone();
        drag.connect_drag_update(move |gesture, dx, dy| {
            if let Some((this, _, place)) = moving(gesture, dx, dy) {
                this.dragged.set(true);
                this.put(place);
            }
        });
        drag.connect_drag_end(move |gesture, dx, dy| {
            if let Some((this, old, place)) = to(gesture, dx, dy) {
                this.dragged.set(false);
                if place != old {
                    let joins = false;
                    this.say(Said::Placed {
                        place,
                        resized: resizing,
                        joins,
                    });
                }
            }
        });
        // One that ends without the button, as when the window goes away,
        // leaves the box where the document has it.
        let weak = Rc::downgrade(self);
        drag.connect_cancel(move |_, _| {
            if let Some(this) = weak.upgrade() {
                this.dragged.set(false);
            }
        });
        handle.add_controller(drag);
        let keys = gtk::EventControllerKey::new();
        let held = Rc::new(Cell::new(false));
        let weak = Rc::downgrade(self);
        keys.connect_key_pressed(glib::clone!(
            #[strong]
            held,
            move |_, key, _, modifiers| {
                let step = if modifiers.contains(gdk::ModifierType::SHIFT_MASK) {
                    10.0
                } else {
                    1.0
                };
                let by = match key {
                    gdk::Key::Left | gdk::Key::KP_Left => (-step, 0.0),
                    gdk::Key::Right | gdk::Key::KP_Right => (step, 0.0),
                    gdk::Key::Up | gdk::Key::KP_Up => (0.0, -step),
                    gdk::Key::Down | gdk::Key::KP_Down => (0.0, step),
                    _ => return glib::Propagation::Proceed,
                };
                if let Some(this) = weak.upgrade() {
                    this.say(Said::Placed {
                        place: this.moved(this.place(), by, resizing),
                        resized: resizing,
                        joins: held.replace(true),
                    });
                }
                glib::Propagation::Stop
            }
        ));
        keys.connect_key_released(move |_, _, _, _| held.set(false));
        handle.add_controller(keys);
    }
}

/// The style of the boxes: the color of each author, as their highlights
/// have it on the text, with the text dark on it in the dark style too.
pub fn css() -> String {
    let mut css = String::from(
        ".desk-surface-comment { border-radius: 6px; padding: 0; \
         color: rgb(0 0 0 / 85%); border: 1px solid; \
         box-shadow: 0 1px 4px rgb(0 0 0 / 25%); }\n\
         .desk-surface-comment textview, .desk-surface-comment textview > text { \
         background: none; color: inherit; caret-color: currentColor; }\n\
         .desk-surface-comment .dim-label { opacity: 0.75; }\n\
         .desk-surface-comment button { opacity: 0; color: inherit; \
         min-width: 26px; min-height: 26px; padding: 0; }\n\
         .desk-surface-comment:hover button, \
         .desk-surface-comment:focus-within button { opacity: 1; }\n\
         .desk-surface-comment > .desk-comment-handle { padding: 6px 6px 4px 8px; }\n\
         .desk-comment-handle:focus-visible { outline: 2px solid var(--accent-color); \
         outline-offset: -2px; border-radius: 6px; }\n\
         .desk-comment-corner { background-image: linear-gradient(135deg, \
         transparent 55%, rgb(0 0 0 / 35%) 55%, rgb(0 0 0 / 35%) 63%, transparent 63%, \
         transparent 75%, rgb(0 0 0 / 35%) 75%, rgb(0 0 0 / 35%) 83%, transparent 83%); }\n",
    );
    for color in AuthorColor::ALL {
        let rgb = |c: desk_model::Rgba| format!("rgb({} {} {})", c.r, c.g, c.b);
        css += &format!(
            ".desk-surface-comment.{} {{ background-color: {}; border-color: {}; }}\n",
            color.key(),
            rgb(color.highlight()),
            rgb(color.ink()),
        );
    }
    css
}

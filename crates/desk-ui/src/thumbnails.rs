// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The page thumbnails beside the pages (INT-19, EST-17, TXT-02).
//!
//! Each page shows small, with its number, and the pages of a section in
//! one frame. A click on a page shows it and selects its section, with a
//! frame in the accent color; Ctrl and Shift select more. In a presentation
//! the slide shown is always one of those selected. The sections selected
//! are cut, copied, pasted, duplicated and deleted, after a question, from
//! the keys and the menu of the thumbnails, and dragged to another place,
//! or copied there with Ctrl.

use crate::commands;
use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};
use std::time::Duration;

use adw::prelude::*;
use gtk::{gdk, gio, glib};

use crate::editing::{TextEditor, has_sections_clip};
use crate::formatting::EditorOf;
use crate::i18n::{tr, trn};
use crate::view::DocumentView;

/// The longer side of a page, of a page in a spread and of a slide, in
/// pixels: a page of A4 about 80 px wide and a slide 132 px wide, as the
/// mockups of the sidebar draw them.
const WIDTH: u32 = 112;
const SPREAD_PAGE_WIDTH: u32 = 58;
const SLIDE_WIDTH: u32 = 132;

/// The longer side of a thumbnail in pixels of a screen of that scale.
fn pixels(width: u32, scale: f64) -> u32 {
    (f64::from(width) * scale).round() as u32
}

/// A page drawn with its longer side at `pixels` of the screen, as an image
/// that takes `size` in the interface.
fn sharp(
    painter: &mut desk_render::Painter,
    page: &desk_render::DisplayList,
    pixels: u32,
    size: (i32, i32),
) -> Option<gdk::Paintable> {
    let png = painter.thumbnail_png(page, pixels).ok()?;
    let texture = gdk::Texture::from_bytes(&glib::Bytes::from_owned(png)).ok()?;
    at_size(&texture, size)
}

/// The size in the interface of a page whose longer side is `width`.
fn size_of(page: &desk_render::DisplayList, width: u32) -> (i32, i32) {
    let (w, h) = (page.width.max(1.0), page.height.max(1.0));
    let scale = width as f32 / w.max(h);
    let side = |points: f32| ((points * scale).round() as i32).max(1);
    (side(w), side(h))
}

/// A page in miniature, its longer side at `width` in the interface, as sharp
/// as a screen of that scale shows it (B-228).
pub(crate) fn miniature(
    painter: &mut desk_render::Painter,
    page: &desk_render::DisplayList,
    width: u32,
    scale: f64,
) -> Option<gdk::Paintable> {
    sharp(painter, page, pixels(width, scale), size_of(page, width))
}

/// How many pixels of the screen a pixel of the interface has where a widget
/// is.
pub(crate) fn screen_scale(widget: &impl IsA<gtk::Widget>) -> f64 {
    let surface = widget.native().and_then(|native| native.surface());
    surface.map_or(1.0, |surface| surface.scale())
}

/// Calls `changed` when the scale of the screen changes, or when the window
/// of a widget goes to a screen of another scale (B-228).
pub(crate) fn follow_scale(widget: &impl IsA<gtk::Widget>, changed: impl Fn() + Clone + 'static) {
    widget.connect_realize(move |widget| {
        let changed = changed.clone();
        if let Some(surface) = widget.native().and_then(|native| native.surface()) {
            surface.connect_scale_notify(move |_| changed());
        }
    });
}

/// An image that takes `size` in the interface and keeps all its pixels, for
/// a screen that has more than one for each of the interface.
fn at_size(texture: &gdk::Texture, size: (i32, i32)) -> Option<gdk::Paintable> {
    let (w, h) = (size.0 as f32, size.1 as f32);
    let snapshot = gtk::Snapshot::new();
    snapshot.append_texture(texture, &gtk::graphene::Rect::new(0.0, 0.0, w, h));
    snapshot.to_paintable(Some(&gtk::graphene::Size::new(w, h)))
}

/// A page as its thumbnail shows it: what it draws, its picture and
/// whether the picture shows it yet (B-059).
struct Thumb {
    page: desk_render::DisplayList,
    /// The item with the picture and the number, and its section.
    item: gtk::Box,
    section: usize,
    picture: gtk::Picture,
    /// The longer side the page is drawn at, in pixels of the screen
    /// (B-228).
    pixels: u32,
    drawn: bool,
    /// How many times drawing it failed since it changed: it is tried
    /// again, up to three times.
    failed: u8,
}

impl Thumb {
    /// Whether it is still to be drawn.
    fn waiting(&self) -> bool {
        !self.drawn && self.failed < 3
    }
}

/// What the frames and rows of the thumbnails follow: the section of
/// each page, facing pages, and the slides skipped. While it stays the
/// same, an edit draws again only the pages that changed (B-059).
#[derive(Clone, PartialEq)]
struct Shape {
    sections: Vec<usize>,
    facing: bool,
    presentation: bool,
    skipped: Vec<bool>,
    /// The width and height of each page, in their bits, which the size
    /// of its picture follows.
    sizes: Vec<(u32, u32)>,
}

/// The thumbnails of a document window.
pub struct Thumbnails {
    root: gtk::ScrolledWindow,
    list: gtk::Box,
    editor: EditorOf,
    view: DocumentView,
    /// The sections selected, by index, in the order chosen.
    selected: RefCell<Vec<usize>>,
    /// The slide of a presentation that the view shows, once followed.
    current: Cell<Option<usize>>,
    /// The frames of the sections.
    frames: RefCell<Vec<(usize, gtk::Box)>>,
    shown: Cell<bool>,
    /// Whether a refresh is on its way.
    pending: Cell<bool>,
    /// The window to ask in.
    parent: RefCell<Option<gtk::Window>>,
    /// Cut, Copy, Paste, Duplicate and Delete.
    actions: gio::SimpleActionGroup,
    /// The pages shown, in order.
    thumbs: RefCell<Vec<Thumb>>,
    /// What the widgets were made for.
    shape: RefCell<Option<Shape>>,
    /// Whether pages are being drawn while the window is idle.
    drawing: Cell<bool>,
    /// The pages before it are drawn, but for those changed since.
    cursor: Cell<usize>,
}

impl Thumbnails {
    /// The thumbnails of the document of a view.
    pub fn new(view: &DocumentView, editor: EditorOf) -> Rc<Self> {
        let list = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .spacing(8)
            .margin_top(12)
            .margin_bottom(12)
            .margin_start(12)
            .margin_end(12)
            .accessible_role(gtk::AccessibleRole::List)
            .build();
        let root = gtk::ScrolledWindow::builder()
            .child(&list)
            .hscrollbar_policy(gtk::PolicyType::Never)
            .width_request(i32::try_from(WIDTH).unwrap_or(120) + 48)
            .focusable(true)
            .build();
        root.update_property(&[gtk::accessible::Property::Label(&tr("Page Thumbnails"))]);
        let this = Rc::new(Self {
            root,
            list,
            editor,
            view: view.clone(),
            selected: RefCell::new(Vec::new()),
            current: Cell::new(None),
            frames: RefCell::new(Vec::new()),
            shown: Cell::new(false),
            pending: Cell::new(false),
            parent: RefCell::new(None),
            actions: gio::SimpleActionGroup::new(),
            thumbs: RefCell::new(Vec::new()),
            shape: RefCell::new(None),
            drawing: Cell::new(false),
            cursor: Cell::new(0),
        });
        this.add_actions();
        this.connect_keys();
        this.connect_menu();
        let weak = Rc::downgrade(&this);
        follow_scale(&this.root, move || {
            if let Some(this) = weak.upgrade() {
                this.refresh();
            }
        });
        this
    }

    /// Cuts, copies, pastes or duplicates the pages selected, when the
    /// thumbnails have the keyboard: the shortcuts of the window come
    /// here first. Whether they did.
    pub fn take_shortcut(&self, action: &str) -> bool {
        if !self.root.has_focus() || self.selected.borrow().is_empty() && action != "paste" {
            return false;
        }
        self.root
            .activate_action(&format!("thumbs.{action}"), None)
            .is_ok()
    }

    /// The widget.
    pub fn widget(&self) -> &gtk::ScrolledWindow {
        &self.root
    }

    /// Shows or hides them; they draw only while they show.
    pub fn set_shown(self: &Rc<Self>, shown: bool, parent: &gtk::Window) {
        self.shown.set(shown);
        *self.parent.borrow_mut() = Some(parent.clone());
        if shown {
            self.refresh();
        }
    }

    /// Draws them again soon, after the document changed.
    pub fn refresh(self: &Rc<Self>) {
        if !self.shown.get() || self.pending.replace(true) {
            return;
        }
        let weak = Rc::downgrade(self);
        glib::timeout_add_local_once(Duration::from_millis(300), move || {
            if let Some(this) = weak.upgrade() {
                this.pending.set(false);
                this.rebuild();
            }
        });
    }

    fn rebuild(self: &Rc<Self>) {
        let Some(editor) = (self.editor)() else {
            // No document: no pages of the one before.
            while let Some(child) = self.list.first_child() {
                self.list.remove(&child);
            }
            self.frames.borrow_mut().clear();
            self.thumbs.borrow_mut().clear();
            *self.shape.borrow_mut() = None;
            return;
        };
        let pages = editor.pages();
        let sections = editor.page_sections();
        let presentation = editor.is_presentation();
        let shape = Shape {
            facing: editor.facing_pages(),
            presentation,
            skipped: (0..pages.len())
                .map(|index| presentation && editor.slide_skipped(index))
                .collect(),
            sections,
            sizes: pages
                .iter()
                .map(|p| (p.width.to_bits(), p.height.to_bits()))
                .collect(),
        };
        // A spread of two pages is about as wide as a page alone.
        let width = if presentation {
            SLIDE_WIDTH
        } else if shape.facing {
            SPREAD_PAGE_WIDTH
        } else {
            WIDTH
        };
        let pixels = pixels(width, screen_scale(&self.root));
        // The same frames and rows: only the pages that changed are drawn
        // again (B-059).
        if self.shape.borrow().as_ref() == Some(&shape) && self.thumbs.borrow().len() == pages.len()
        {
            for (thumb, page) in self.thumbs.borrow_mut().iter_mut().zip(pages) {
                if thumb.page != page || thumb.pixels != pixels {
                    thumb.page = page;
                    thumb.pixels = pixels;
                    thumb.drawn = false;
                    thumb.failed = 0;
                }
            }
            self.draw_soon();
            return;
        }
        while let Some(child) = self.list.first_child() {
            self.list.remove(&child);
        }
        self.frames.borrow_mut().clear();
        let old = std::mem::take(&mut *self.thumbs.borrow_mut());
        // Pages added or taken out before a page move it by as many.
        let shift = pages.len() as isize - old.len() as isize;
        let count = shape.sections.iter().max().map_or(0, |m| m + 1);
        self.selected.borrow_mut().retain(|&s| s < count);
        let facing = shape.facing;
        let mut frame: Option<(usize, gtk::Box)> = None;
        // With facing pages, a left page and the right page after it are
        // a spread side by side; the first page is a right page alone.
        let mut spread: Option<gtk::Box> = None;
        let mut thumbs = Vec::with_capacity(pages.len());
        for (index, page) in pages.into_iter().enumerate() {
            let section = shape.sections.get(index).copied().unwrap_or(0);
            if frame.as_ref().is_none_or(|(s, _)| *s != section) {
                let new = self.section_frame(section);
                self.list.append(&new);
                self.frames.borrow_mut().push((section, new.clone()));
                frame = Some((section, new));
                spread = None;
            }
            let picture = gtk::Picture::builder()
                .can_shrink(false)
                .css_classes(["desk-thumb-page"])
                .halign(gtk::Align::Center)
                .build();
            // Its size before it is drawn, so that the list does not move
            // as the pages are drawn.
            let (w, h) = size_of(&page, width);
            picture.set_size_request(w, h);
            // A page drawn before, here or where pages added before it
            // moved it, keeps its picture.
            let before = [Some(index), index.checked_add_signed(-shift)];
            let kept = before.into_iter().flatten().find_map(|at| {
                old.get(at)
                    .filter(|t| t.drawn && t.pixels == pixels && t.page == page)
            });
            let drawn = kept.is_some_and(|t| {
                picture.set_paintable(t.picture.paintable().as_ref());
                true
            });
            let number = (index + 1).to_string();
            let label = gtk::Label::builder()
                .label(&number)
                .css_classes(["caption", "dim-label", "numeric"])
                .build();
            // A page has its number under it, a slide at its start, as the
            // mockups of the sidebar draw them (50-sidebar-pages,
            // 50-sidebar-navigator).
            let item = gtk::Box::builder()
                .accessible_role(gtk::AccessibleRole::ListItem)
                .orientation(if presentation {
                    gtk::Orientation::Horizontal
                } else {
                    gtk::Orientation::Vertical
                })
                .spacing(4)
                // At the width of its page: a picture given more room
                // grows with it.
                .halign(gtk::Align::Center)
                .build();
            if presentation {
                label.set_xalign(1.0);
                label.set_width_chars(2);
                label.set_valign(gtk::Align::Start);
                item.append(&label);
                item.append(&picture);
            } else {
                item.append(&picture);
                item.append(&label);
            }
            // The navigator of Desk Slides names slides, and dims those
            // that the presentation skips (KINT-07, KSLD-06).
            let name = if presentation {
                let name = tr("Slide {n}").replace("{n}", &number);
                if shape.skipped[index] {
                    picture.set_opacity(0.4);
                    let skipped = tr("{slide}, skipped").replace("{slide}", &name);
                    item.set_tooltip_text(Some(&skipped));
                    skipped
                } else {
                    name
                }
            } else {
                tr("Page {n}").replace("{n}", &number)
            };
            picture.set_alternative_text(Some(&name));
            item.update_property(&[gtk::accessible::Property::Label(&name)]);
            self.connect_page(&item, index, section);
            thumbs.push(Thumb {
                page,
                item: item.clone(),
                section,
                picture,
                pixels,
                drawn,
                failed: 0,
            });
            let Some((_, frame)) = &frame else {
                continue;
            };
            if !facing {
                frame.append(&item);
                continue;
            }
            let right = index % 2 == 0;
            let row = match spread.take() {
                Some(row) if right => row,
                _ => {
                    let row = gtk::Box::builder()
                        .orientation(gtk::Orientation::Horizontal)
                        .spacing(4)
                        .halign(gtk::Align::Center)
                        .build();
                    if right {
                        row.append(
                            &gtk::Box::builder()
                                .width_request(i32::try_from(width).unwrap_or(0))
                                .build(),
                        );
                    }
                    frame.append(&row);
                    row
                }
            };
            row.append(&item);
            if !right {
                spread = Some(row);
            }
        }
        *self.thumbs.borrow_mut() = thumbs;
        *self.shape.borrow_mut() = Some(shape);
        self.show_selection();
        // The new rows have their places once the list is laid out.
        if presentation {
            let weak = Rc::downgrade(self);
            glib::idle_add_local_once(move || {
                if let Some(this) = weak.upgrade()
                    && let Some(slide) = this.current.get()
                {
                    this.reveal(slide);
                }
            });
        }
        self.draw_soon();
    }

    /// Draws the pages not drawn yet while the window is idle, a few at a
    /// time, those in view first, so that a document of thousands of
    /// pages does not hold the window (B-059).
    fn draw_soon(self: &Rc<Self>) {
        self.cursor.set(0);
        if self.drawing.replace(true) {
            return;
        }
        let weak = Rc::downgrade(self);
        glib::idle_add_local(move || {
            let Some(this) = weak.upgrade() else {
                return glib::ControlFlow::Break;
            };
            let started = std::time::Instant::now();
            while started.elapsed() < Duration::from_millis(12) {
                let Some(index) = this.next_to_draw() else {
                    this.drawing.set(false);
                    return glib::ControlFlow::Break;
                };
                let mut thumbs = this.thumbs.borrow_mut();
                let thumb = &mut thumbs[index];
                let size = thumb.picture.size_request();
                // With the painter of the view: a large photo is decoded once,
                // and not again at each move of a slider (B-287).
                let image = this
                    .view
                    .with_painter(|painter| sharp(painter, &thumb.page, thumb.pixels, size))
                    .flatten();
                if let Some(image) = image {
                    thumb.picture.set_paintable(Some(&image));
                    thumb.drawn = true;
                } else {
                    thumb.failed += 1;
                }
            }
            glib::ControlFlow::Continue
        });
    }

    /// The page to draw next: the first not drawn in view, or else the
    /// first not drawn after those already looked at.
    fn next_to_draw(&self) -> Option<usize> {
        if !self.shown.get() {
            return None;
        }
        let thumbs = self.thumbs.borrow();
        let top = self.root.vadjustment().value();
        let bottom = top + f64::from(self.root.height());
        // The pages are in order down the list: the first whose bottom is
        // below the top of the view, by halves.
        let bounds = |thumb: &Thumb| {
            thumb
                .picture
                .compute_bounds(&self.list)
                .map(|b| (f64::from(b.y()), f64::from(b.y() + b.height())))
        };
        let first = thumbs.partition_point(|t| bounds(t).is_some_and(|(_, end)| end < top));
        let in_view = thumbs[first..]
            .iter()
            .take_while(|t| bounds(t).is_some_and(|(start, _)| start <= bottom))
            .position(Thumb::waiting)
            .map(|at| first + at);
        if in_view.is_some() {
            return in_view;
        }
        let from = self.cursor.get();
        let next = thumbs[from.min(thumbs.len())..]
            .iter()
            .position(Thumb::waiting)
            .map(|at| from + at);
        self.cursor.set(next.unwrap_or(thumbs.len()));
        next
    }

    /// The frame of the pages of a section, which drags start from and
    /// drops land on.
    fn section_frame(self: &Rc<Self>, section: usize) -> gtk::Box {
        let frame = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .spacing(8)
            .css_classes(["desk-thumb-section"])
            .build();
        let drag = gtk::DragSource::builder()
            .actions(gdk::DragAction::MOVE | gdk::DragAction::COPY)
            .build();
        let weak = Rc::downgrade(self);
        drag.connect_prepare(move |_, _, _| {
            let this = weak.upgrade()?;
            if !this.selected.borrow().contains(&section) {
                *this.selected.borrow_mut() = vec![section];
                this.show_selection();
            }
            Some(gdk::ContentProvider::for_value(&"desk-sections".to_value()))
        });
        frame.add_controller(drag);
        let drop = gtk::DropTarget::new(
            glib::Type::STRING,
            gdk::DragAction::MOVE | gdk::DragAction::COPY,
        );
        let weak = Rc::downgrade(self);
        let target = frame.downgrade();
        drop.connect_drop(move |drop, value, _, y| {
            let (Some(this), Some(target)) = (weak.upgrade(), target.upgrade()) else {
                return false;
            };
            // Only the thumbnails of this app drag the sections selected
            // (B-192).
            if drop.current_drop().and_then(|d| d.drag()).is_none()
                || value.get::<String>().ok().as_deref() != Some("desk-sections")
            {
                return false;
            }
            // Before the section, or after it, by the half dropped on.
            let before = if y < f64::from(target.height()) / 2.0 {
                section
            } else {
                section + 1
            };
            let copy = drop
                .current_event_state()
                .contains(gdk::ModifierType::CONTROL_MASK);
            this.move_selected(before, copy);
            true
        });
        frame.add_controller(drop);
        frame
    }

    fn connect_page(self: &Rc<Self>, item: &gtk::Box, page: usize, section: usize) {
        let click = gtk::GestureClick::builder()
            .button(gdk::BUTTON_PRIMARY)
            .build();
        let weak = Rc::downgrade(self);
        click.connect_pressed(move |gesture, _, _, _| {
            let Some(this) = weak.upgrade() else {
                return;
            };
            this.root.grab_focus();
            let modifiers = gesture.current_event_state();
            let alone = this.view.shows_alone();
            {
                let mut selected = this.selected.borrow_mut();
                if modifiers.contains(gdk::ModifierType::CONTROL_MASK) {
                    if let Some(at) = selected.iter().position(|&s| s == section) {
                        // The slide shown is always one of those selected.
                        if !alone || selected.len() > 1 {
                            selected.remove(at);
                        }
                    } else {
                        selected.push(section);
                    }
                } else if modifiers.contains(gdk::ModifierType::SHIFT_MASK)
                    && let Some(&from) = selected.last()
                {
                    let (a, b) = (from.min(section), from.max(section));
                    *selected = (a..=b).collect();
                } else {
                    *selected = vec![section];
                }
            }
            this.show_selection();
            if !alone {
                this.view.scroll_to_page(page);
                return;
            }
            // Each slide is a section of its own. One taken out of those
            // selected leaves the last of them shown.
            let slide = match this.selected.borrow().last() {
                Some(&last) if !this.selected.borrow().contains(&page) => last,
                _ => page,
            };
            if let Some(editor) = (this.editor)() {
                editor.go_to_page(slide);
            }
        });
        item.add_controller(click);
    }

    /// Scrolls to the slide that the view shows and frames it. Several
    /// selected keep their frames while it is one of them (S001).
    pub fn follow(&self, slide: usize) {
        let moved = self.current.replace(Some(slide)) != Some(slide);
        let known = self.selected.borrow().contains(&slide);
        if !known {
            *self.selected.borrow_mut() = vec![slide];
            self.show_selection();
        }
        if moved || !known {
            self.reveal(slide);
        }
    }

    /// Scrolls so that a page shows whole.
    fn reveal(&self, page: usize) {
        let thumbs = self.thumbs.borrow();
        let bounds = thumbs
            .get(page)
            .and_then(|thumb| thumb.item.compute_bounds(&self.list));
        if let Some(bounds) = bounds {
            let (top, bottom) = (
                f64::from(bounds.y()),
                f64::from(bounds.y() + bounds.height()),
            );
            let gap = f64::from(self.list.spacing());
            self.root.vadjustment().clamp_page(top - gap, bottom + gap);
        }
    }

    /// Takes away the selection. A presentation keeps the slide shown.
    fn clear_selection(&self) {
        self.selected.borrow_mut().clear();
        if self.view.shows_alone()
            && let Some(slide) = self.view.current_page()
        {
            self.follow(slide);
        }
    }

    /// Frames the sections selected, and tells a screen reader which they
    /// are.
    fn show_selection(&self) {
        let selected = self.selected.borrow();
        let mark = |widget: &gtk::Widget, on: bool| {
            if on {
                widget.add_css_class("selected");
            } else {
                widget.remove_css_class("selected");
            }
        };
        // The frame goes around the picture of a slide, without its number,
        // as mockup slides/50-sidebar-navigator draws it.
        let slides = self.view.shows_alone();
        for (section, frame) in self.frames.borrow().iter() {
            mark(frame.upcast_ref(), !slides && selected.contains(section));
        }
        for thumb in self.thumbs.borrow().iter() {
            let on = selected.contains(&thumb.section);
            mark(thumb.picture.upcast_ref(), slides && on);
            thumb
                .item
                .update_state(&[gtk::accessible::State::Selected(Some(on))]);
        }
        let any = !selected.is_empty();
        for name in ["cut", "copy", "duplicate", "delete"] {
            if let Some(action) = self
                .actions
                .lookup_action(name)
                .and_then(|a| a.downcast::<gio::SimpleAction>().ok())
            {
                action.set_enabled(any);
            }
        }
    }

    /// The pages selected, from 0: none while the thumbnails do not show.
    pub fn selected_pages(&self) -> Vec<usize> {
        let Some(editor) = (self.editor)().filter(|_| self.shown.get()) else {
            return Vec::new();
        };
        let selected = self.selected.borrow();
        let sections = editor.page_sections().into_iter().enumerate();
        sections
            .filter(|(_, section)| selected.contains(section))
            .map(|(page, _)| page)
            .collect()
    }

    fn selection(&self) -> Vec<usize> {
        let mut selected = self.selected.borrow().clone();
        selected.sort_unstable();
        selected.dedup();
        selected
    }

    fn with_editor(&self, f: impl FnOnce(&TextEditor, Vec<usize>)) {
        let selected = self.selection();
        if let Some(editor) = (self.editor)() {
            f(&editor, selected);
        }
    }

    fn move_selected(self: &Rc<Self>, before: usize, copy: bool) {
        let selected = self.selection();
        if selected.is_empty() || (!copy && selected.contains(&before) && selected.len() == 1) {
            return;
        }
        if let Some(editor) = (self.editor)() {
            editor.move_sections(&selected, before, copy);
        }
        self.clear_selection();
    }

    /// Deletes the sections selected, after asking.
    fn delete_selected(self: &Rc<Self>) {
        let selected = self.selection();
        if selected.is_empty() {
            return;
        }
        let count = selected.len() as u64;
        // Each page of a page layout document is a section (EST-16).
        let pages = (self.editor)().is_some_and(|e| e.is_page_layout());
        let (heading, body) = if pages {
            (
                if count == 1 {
                    tr("Delete Page?")
                } else {
                    tr("Delete Pages?")
                },
                trn(
                    "The page and all its objects will be deleted.",
                    "The {n} pages and all their objects will be deleted.",
                    count,
                ),
            )
        } else {
            (
                // The heading has no number, so it says one or many
                // rather than taking the plural form of the count, which
                // in Slovenian or Russian is the singular for 101 or 21.
                if count == 1 {
                    tr("Delete Section?")
                } else {
                    tr("Delete Sections?")
                },
                trn(
                    "The section and all its pages will be deleted.",
                    "The {n} sections and all their pages will be deleted.",
                    count,
                ),
            )
        };
        let dialog = adw::AlertDialog::new(
            Some(&heading),
            Some(&body.replace("{n}", &selected.len().to_string())),
        );
        dialog.add_response("cancel", &tr("_Cancel"));
        dialog.add_response("delete", &tr("_Delete"));
        dialog.set_response_appearance("delete", adw::ResponseAppearance::Destructive);
        dialog.set_default_response(Some("cancel"));
        dialog.set_close_response("cancel");
        let weak = Rc::downgrade(self);
        dialog.choose(
            self.parent.borrow().as_ref(),
            gio::Cancellable::NONE,
            move |response| {
                if let (Some(this), "delete") = (weak.upgrade(), response.as_str()) {
                    this.with_editor(|editor, selected| editor.delete_sections(&selected));
                    this.clear_selection();
                }
            },
        );
    }

    fn add_actions(self: &Rc<Self>) {
        let group = &self.actions;
        let add = |name: &str, run: fn(&Rc<Self>)| {
            let action = gio::SimpleAction::new(name, None);
            let weak: Weak<Self> = Rc::downgrade(self);
            action.connect_activate(move |_, _| {
                if let Some(this) = weak.upgrade() {
                    run(&this);
                }
            });
            group.add_action(&action);
        };
        add("cut", |this| {
            this.with_editor(|editor, selected| editor.cut_sections(&selected));
            this.clear_selection();
        });
        add("copy", |this| {
            this.with_editor(|editor, selected| editor.copy_sections(&selected));
        });
        add("paste", |this| {
            // After the last section selected, or at the end.
            let count = (this.editor)()
                .map(|e| e.page_sections().last().map_or(0, |s| s + 1))
                .unwrap_or(0);
            let before = this.selection().last().map_or(count, |s| s + 1);
            if has_sections_clip()
                && let Some(editor) = (this.editor)()
            {
                editor.paste_sections(before);
            }
        });
        // Every section, or every page of a page layout document (EST-17).
        add("select-all", |this| {
            let count = (this.editor)()
                .map(|e| e.page_sections().last().map_or(0, |s| s + 1))
                .unwrap_or(0);
            *this.selected.borrow_mut() = (0..count).collect();
            this.show_selection();
        });
        add("duplicate", |this| {
            let selected = this.selection();
            this.with_editor(|editor, selected| editor.duplicate_sections(&selected));
            // The copies are selected, after the last of them.
            if let Some(&last) = selected.last() {
                *this.selected.borrow_mut() = (last + 1..=last + selected.len()).collect();
            }
        });
        add("delete", Self::delete_selected);
        self.root.insert_action_group("thumbs", Some(group));
    }

    fn connect_keys(self: &Rc<Self>) {
        let keys = gtk::EventControllerKey::new();
        let weak = Rc::downgrade(self);
        keys.connect_key_pressed(move |_, key, _, modifiers| {
            let Some(this) = weak.upgrade() else {
                return glib::Propagation::Proceed;
            };
            let control = modifiers.contains(gdk::ModifierType::CONTROL_MASK);
            let action = match key {
                gdk::Key::Delete | gdk::Key::BackSpace => "delete",
                gdk::Key::x if control => "cut",
                gdk::Key::c if control => "copy",
                gdk::Key::v if control => "paste",
                gdk::Key::d if control => "duplicate",
                gdk::Key::a if control => "select-all",
                // The menu of the thumbnails, as a right click opens it
                // (AC-14 of B-165).
                gdk::Key::Menu => {
                    this.popup_menu(None);
                    return glib::Propagation::Stop;
                }
                gdk::Key::F10 if modifiers.contains(gdk::ModifierType::SHIFT_MASK) => {
                    this.popup_menu(None);
                    return glib::Propagation::Stop;
                }
                _ => return glib::Propagation::Proceed,
            };
            let _ = this.root.activate_action(&format!("thumbs.{action}"), None);
            glib::Propagation::Stop
        });
        self.root.add_controller(keys);
    }

    fn connect_menu(self: &Rc<Self>) {
        let click = gtk::GestureClick::builder()
            .button(gdk::BUTTON_SECONDARY)
            .build();
        let weak = Rc::downgrade(self);
        click.connect_pressed(move |gesture, _, x, y| {
            let Some(this) = weak.upgrade() else { return };
            let at = gtk::graphene::Point::new(x as f32, y as f32);
            if let Some(at) = this.list.compute_point(&this.root, &at) {
                this.popup_menu(Some((at.x(), at.y())));
            }
            gesture.set_state(gtk::EventSequenceState::Claimed);
        });
        self.list.add_controller(click);
    }

    /// Opens the menu of the thumbnails at a point of the scrolled list,
    /// or under the first selected section. The menu hangs from the
    /// scrolled window, never from the list, whose children are taken
    /// away each time the thumbnails are drawn again: a menu taken with
    /// them had no window to open in, and the app ended (B-132, B-174).
    fn popup_menu(&self, at: Option<(f32, f32)>) {
        let at = at.or_else(|| {
            let selected = self.selected.borrow();
            let frames = self.frames.borrow();
            let frame = frames
                .iter()
                .find(|(section, _)| selected.contains(section))
                .or(frames.first())?;
            let bounds = frame.1.compute_bounds(&self.root)?;
            Some((
                bounds.x() + bounds.width() / 2.0,
                bounds.y() + bounds.height() / 2.0,
            ))
        });
        let Some((x, y)) = at else { return };
        let presentation = self.shape.borrow().as_ref().is_some_and(|s| s.presentation);
        let popover = gtk::PopoverMenu::from_model(Some(&thumbnails_menu(presentation)));
        popover.set_parent(&self.root);
        popover.set_has_arrow(false);
        popover.set_pointing_to(Some(&gdk::Rectangle::new(x as i32, y as i32, 1, 1)));
        popover.connect_closed(|popover| {
            // After the action of the item chosen has run.
            let popover = popover.clone();
            glib::idle_add_local_once(move || popover.unparent());
        });
        popover.popup();
    }
}

/// The context menu of the thumbnails: of pages, or of slides with New
/// Slide and Skip Slide, as the mockup `slides/69-menu-context-slide`
/// draws it.
pub(crate) fn thumbnails_menu(presentation: bool) -> gio::Menu {
    let menu = gio::Menu::new();
    let edit = gio::Menu::new();
    edit.append_item(&commands::item("thumbs.cut"));
    edit.append_item(&commands::item("thumbs.copy"));
    edit.append_item(&commands::item("thumbs.paste"));
    edit.append_item(&commands::item("thumbs.duplicate"));
    edit.append_item(&commands::item("thumbs.delete"));
    menu.append_section(None, &edit);
    let more = gio::Menu::new();
    if presentation {
        more.append_item(&commands::item("win.new-slide"));
        more.append_item(&commands::item("win.skip-slide"));
    } else {
        more.append_item(&commands::item("thumbs.select-all"));
    }
    menu.append_section(None, &more);
    if presentation {
        let comment = gio::Menu::new();
        comment.append_item(&commands::item("win.comment-slide"));
        menu.append_section(None, &comment);
    }
    menu
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn w040_s004_a_thumbnail_is_drawn_at_the_scale_of_the_screen() {
        assert_eq!(pixels(WIDTH, 1.0), 112);
        assert_eq!(pixels(WIDTH, 1.5), 168);
        assert_eq!(pixels(SLIDE_WIDTH, 2.0), 264);
        let page = |width, height| desk_render::DisplayList {
            width,
            height,
            ..desk_render::DisplayList::default()
        };
        assert_eq!(size_of(&page(595.0, 842.0), WIDTH), (79, 112));
        assert_eq!(size_of(&page(1920.0, 1080.0), SLIDE_WIDTH), (132, 74));
        // A line with no height is still seen.
        assert_eq!(size_of(&page(200.0, 0.0), 48), (48, 1));
        let found = crate::with_gtk(|| {
            use gtk::gsk;
            use gtk::gsk::prelude::*;
            // A black and white checkerboard of 4 by 4 pixels, shown at 2
            // by 2 on a screen of scale 2.
            let board: Vec<u8> = (0..16)
                .flat_map(|i| {
                    let light = if (i + i / 4) % 2 == 0 { 255 } else { 0 };
                    [light, light, light, 255]
                })
                .collect();
            let bytes = glib::Bytes::from(&board);
            let format = gdk::MemoryFormat::B8g8r8a8Premultiplied;
            let texture = gdk::MemoryTexture::new(4, 4, format, &bytes, 16);
            let shown = at_size(texture.upcast_ref(), (2, 2)).unwrap();
            let size = (shown.intrinsic_width(), shown.intrinsic_height());
            let screen = gtk::Snapshot::new();
            screen.scale(2.0, 2.0);
            shown.snapshot(&screen, 2.0, 2.0);
            let renderer = gsk::CairoRenderer::new();
            renderer
                .realize_for_display(&gdk::Display::default().unwrap())
                .unwrap();
            let drawn = renderer.render_texture(
                screen.to_node().unwrap(),
                Some(&gtk::graphene::Rect::new(0.0, 0.0, 4.0, 4.0)),
            );
            renderer.unrealize();
            let mut pixels = vec![0; 64];
            drawn.download(&mut pixels, 16);
            (size, pixels == board)
        });
        if let Some(found) = found {
            assert_eq!(found, ((2, 2), true));
        }
    }
}

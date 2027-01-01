// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The document area: the pages of a document on a grey background, with
//! scrolling and zoom.
//!
//! The pages are drawn from their display lists with the same painter that
//! writes PDF, only those in sight, at the zoom of the window.

use std::cell::RefCell;
use std::rc::Rc;

use desk_layout::Turn;
use desk_render::{DisplayList, Painter};
use gtk::prelude::*;
use gtk::{gdk, glib};

use crate::area::DocumentArea;
use crate::frozen::{FrozenTable, Strip, shift_of, shift_under};
use crate::geometry::{self, PIXELS_PER_POINT, PageRect};
use crate::i18n::tr;
use crate::reference_tabs::{self, Part, ReferenceTabs};
use crate::text_nav::{CaretRect, Invisible, InvisibleMark, LaidOut, SpanRect};

/// Four-sided parts of a page, by its index and their corners in points.
pub(crate) type Cross = (usize, Vec<[(f64, f64); 4]>);

/// The radius of the dots of the cells that a formula reads, in pixels.
const REFERENCE_HANDLE: f64 = 4.0;

/// The mark on some cells that a formula reads, in the color of their
/// reference.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct ReferenceMark {
    pub(crate) at: SpanRect,
    pub(crate) color: (u8, u8, u8),
    /// Whether the cells are tinted, and not only outlined.
    pub(crate) tint: bool,
    /// Whether the dots at two of its corners change the cells.
    pub(crate) handles: bool,
}

struct State {
    pages: Rc<Vec<DisplayList>>,
    zoom: f64,
    /// One page to a row, or two side by side (INT-08).
    columns: usize,
    /// Whether the pages face each other, which side by side makes
    /// spreads (EST-11).
    book: bool,
    /// The page shown alone, as a slide is, or none when the pages show
    /// one after the other (S001).
    alone: Option<usize>,
    /// Whether the page shown alone has no edges, as a sheet (T172).
    edgeless: bool,
    /// How far the comments on each sheet itself go, which its size does
    /// not count, in points (T174).
    comment_room: Vec<(usize, (f64, f64))>,
    /// Whether the zoom follows the size of the window (INT-08).
    fit: Option<geometry::Fit>,
    /// Whether a change of zoom keeps the page in sight in the middle of
    /// the view, as Auto-Center of Keynote does (B-027).
    auto_center: bool,
    painter: Option<Painter>,
    on_zoom: Vec<Box<dyn Fn(f64)>>,
    on_pages: Vec<Box<dyn Fn()>>,
    /// Whether it shows the text in one flow as wide as the view, without
    /// the edges of pages (Screen View, PXV-01).
    screen: bool,
    /// What to call when the width of the flow in Screen View changes.
    /// Each says whether it is still wanted.
    on_width: Vec<Box<dyn Fn() -> bool>>,
    /// The selection and the cursor, drawn over the pages.
    selection: Vec<SpanRect>,
    caret: Option<CaretRect>,
    /// Whether the cursor shows now: it blinks, and hides without focus.
    caret_on: bool,
    /// The marks of the invisible characters, when they show (INT-10).
    invisibles: Vec<InvisibleMark>,
    /// The color they are drawn in.
    invisibles_color: desk_model::Rgba,
    /// The lines under misspelled words and mistakes (TXT-10, TXT-11).
    squiggles: Vec<Squiggle>,
    /// The cells that the formula being edited reads, each in the color of
    /// its reference (NFOR-06).
    reference_marks: Vec<ReferenceMark>,
    /// The text under comments, marked as with a highlighter, each in the
    /// colour of its author (W149, W150).
    comment_marks: Vec<(SpanRect, desk_model::AuthorColor)>,
    /// The marks of the comments beside what they are on (W149, W150).
    comment_flags: Vec<CommentFlag>,
    /// The text of tracked changes, with what each did and the colour of
    /// its author (W148, W150).
    change_marks: Vec<ChangeMark>,
    /// The bars in the margin beside the lines with changes (REV-04).
    change_bars: Vec<ChangeBar>,
    /// The color around the pages that full screen chose (DOC-07); none
    /// leaves the grey of the window.
    backdrop: Option<desk_model::Rgba>,
    /// The outlines and handles of the selected objects (OBJ-21).
    objects: Vec<ObjectMark>,
    /// The reference tabs of the table whose cells are selected (T058).
    tabs: Option<ReferenceTabs>,
    /// The tables of the pages with headers that stay in sight (T055).
    frozen: Vec<FrozenTable>,
    /// The row and the column of the cell under the pointer with Alt, by the
    /// corners of each on a page (T081).
    cross: Option<Cross>,
    /// How far from its place the header that was pressed is drawn, which a
    /// drag counts from.
    held: (f64, f64),
    /// The alignment guides that a drag of objects snaps to (OBJ-27).
    guides: Vec<Guide>,
    /// Their color (OBJ-27).
    guide_color: desk_model::Rgba,
    /// What a drag of objects tells next to the pointer (OBJ-23).
    drag_label: Option<DragLabel>,
    paths: Vec<PathMark>,
    /// The image whose mask is changed on the page (OBJ-04).
    mask: Option<MaskMark>,
    /// The galleries with no images.
    empty_galleries: Vec<EmptyGallery>,
    /// The movie that plays, or stands still, over its page.
    player: Option<PlayerMark>,
    /// The rectangle a drag draws to select the objects it touches
    /// (OBJ-21).
    marquee: Option<Marquee>,
    /// The outlines that the layout view shows: of the body, the columns,
    /// the headers, the footers and the text boxes (INT-09).
    outlines: Vec<Outline>,
    /// The guides fixed on the pages (OBJ-28).
    fixed_guides: Vec<desk_model::FixedGuide>,
    /// Those of the page templates, on the pages that have them.
    template_guides: Vec<desk_model::FixedGuide>,
    template_guide_color: desk_model::Rgba,
    /// A guide being dragged out of a ruler or along the page, and
    /// whether it is of a page template.
    dragged_guide: Option<(desk_model::FixedGuide, bool)>,
    /// Where a dragged list item would go (PXV-11).
    list_drop: Option<ListDropMark>,
    /// The pins of the selected objects that move with the text.
    pins: Vec<PinMark>,
    /// The circles and numbers of the threads of text boxes (PXV-13).
    threads: Vec<ThreadMark>,
    /// Where the text of an object does not fit (OBJ-12).
    clipped: Vec<ClippedMark>,
    /// The badges of the objects with a link (B-316).
    link_badges: Vec<LinkBadge>,
}

/// The mark of a text box in the threads of the document, while a text box
/// is selected (PXV-13): an empty circle for a box in no thread, which a
/// click puts in one, or the place of the box in its thread, in the color
/// of the thread.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ThreadMark {
    /// The page it is on.
    pub page: usize,
    /// The center of its circle, in points on the page.
    pub at: (f64, f64),
    /// The place of the box in its thread, from 1, or none for a box in
    /// no thread.
    pub number: Option<usize>,
    /// The box is the one selected, whose number has an arrow.
    pub selected: bool,
    /// The corners of the box, when it is another of the thread of the one
    /// selected, which has an outline.
    pub outline: Option<[(f64, f64); 4]>,
    /// The color of the thread.
    pub color: desk_model::Rgba,
}

/// The badge of an object with a link: a round arrow inside its lower right
/// corner (B-316).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LinkBadge {
    /// The page it is on.
    pub page: usize,
    /// The corner of the object, in points on the page.
    pub corner: (f64, f64),
    /// How far its center is from the corner, in pixels.
    pub inward: (f64, f64),
}

/// The radius of the badge of a link with its white edge, in pixels.
const LINK_RADIUS: f64 = 9.5;

/// The radius of the dot of a pin, in pixels.
const PIN_RADIUS: f64 = 5.0;

/// The radius of the circle of a thread, in pixels.
const THREAD_RADIUS: f64 = 8.0;

impl ThreadMark {
    /// How far its right end is from the center of the circle, in pixels:
    /// a number of more digits and the arrow make it a tablet.
    fn right(&self) -> f64 {
        let digits = self.number.map_or(1, |n| n.to_string().len()) as f64;
        let arrow = if self.selected && self.number.is_some() {
            9.0
        } else {
            0.0
        };
        THREAD_RADIUS + (digits - 1.0) * 7.0 + arrow
    }

    /// Whether a point, in pixels from the center of the circle, is on it.
    pub fn holds(&self, (x, y): (f64, f64)) -> bool {
        let middle = (self.right() - THREAD_RADIUS).max(0.0);
        (x - x.clamp(0.0, middle)).hypot(y) <= THREAD_RADIUS
    }
}

/// The mark of a text that does not fit in its object: a square with a
/// plus sign on the bottom edge (OBJ-12).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ClippedMark {
    /// The page it is on.
    pub page: usize,
    /// The middle of the bottom edge, in points on the page.
    pub at: (f64, f64),
    /// The object has a handle there, and the mark goes below it.
    pub below: bool,
}

/// The pin in the text of an object that moves with it: at the start of
/// the paragraph it moves with, in points on its page.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PinMark {
    /// The page it is on.
    pub page: usize,
    /// The top left corner of the first line of the paragraph.
    pub at: (f64, f64),
}

/// Where a dragged list item would go, as Pages shows it: a blue line
/// across the column, with a triangle where the level the item takes
/// starts (PXV-11). In points on its page.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ListDropMark {
    /// The page it is on.
    pub page: usize,
    /// Where the triangle is.
    pub at: (f64, f64),
    /// Where the line ends on the right.
    pub right: f64,
    /// How the lines of the text are turned on the page, for the vertical
    /// text of an object: the places are those before (PXV-41).
    pub turn: Option<Turn>,
}

/// What a drag of objects tells next to the pointer: where the objects
/// are, how big they are or how far they are turned (OBJ-23).
#[derive(Clone, Debug, PartialEq)]
pub struct DragLabel {
    /// The page the pointer is on.
    pub page: usize,
    /// The point of the page it is next to, in points.
    pub at: (f64, f64),
    /// What it says.
    pub text: String,
}

/// A box that the layout view outlines on a page, in points (INT-09).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Outline {
    /// The page it is on.
    pub page: usize,
    /// Its left edge, its top, its width and its height.
    pub rect: (f64, f64, f64, f64),
}

/// The rectangle of a drag that selects objects, between two corners in
/// points on its page (OBJ-21).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Marquee {
    /// The page it is on.
    pub page: usize,
    /// Where the drag started.
    pub from: (f64, f64),
    /// Where the pointer is.
    pub to: (f64, f64),
    /// The rows and the columns drawn in it, for a table.
    pub cells: (u32, u32),
}

/// A selected object, drawn over the pages: its outline and its handles,
/// in points on its page.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ObjectMark {
    /// The page it is on.
    pub page: usize,
    /// The corners of its frame, rotated, in order around it; a line has
    /// two, and a connection line the points along its curve.
    pub outline: Vec<(f64, f64)>,
    /// Whether the outline goes back around to its first point.
    pub closed: bool,
    /// Where its handles are.
    pub handles: Vec<(f64, f64)>,
    /// Whether they are round, as those that pull nothing.
    pub round: bool,
    /// Whether it is locked, which its handles show.
    pub locked: bool,
    /// Whether it is the group that the selected objects are inside of,
    /// which has a thin gray outline alone (B-124 AC-18).
    pub holder: bool,
    /// Whether it is an equation in the line of the text, which looks like
    /// selected text (PS-1074).
    pub in_line: bool,
    /// Whether its points show, and not its frame (W114).
    pub points: bool,
    /// Whether it is an object of a master, whose handles are blue
    /// (EST-21).
    pub master: bool,
    /// Where the arrows of a selected image gallery are, and whether each
    /// goes forward (W111).
    pub arrows: Vec<((f64, f64), bool)>,
    /// Where the dots below it are, one for each image, and whether each is
    /// of the image shown.
    pub dots: Vec<((f64, f64), bool)>,
    /// Where the handle that turns a selected 3D object is (W116).
    pub turn: Option<(f64, f64)>,
    /// Where the green controls of a selected shape are (OBJ-11).
    pub controls: Vec<(f64, f64)>,
    /// The round button of a movie or a sound.
    pub button: Option<MediaButton>,
}

/// The round button in the middle of a selected movie or sound, which plays
/// it (B-124-media AC-9, AC-13).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MediaButton {
    /// Its middle.
    pub at: (f64, f64),
    /// Its radius on the page, for a sound, which is the button and has a
    /// blue ring; a movie has one of the same size at any zoom.
    pub sound: Option<f64>,
    /// What it shows: a triangle, or two bars while a sound plays. A sound
    /// that has not played keeps its speaker.
    pub shows: Option<Playing>,
    /// How much of a sound has played, from 0 to 1, as a light arc on its
    /// edge (B-124-media AC-13).
    pub progress: Option<f64>,
}

/// What a round button does when it is pressed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Playing {
    /// It plays.
    Play,
    /// It pauses.
    Pause,
}

/// The movie over its page: the player shows its frames between the page
/// and what the page draws over the movie (B-124-media AC-10).
#[derive(Clone, Debug, PartialEq)]
pub struct PlayerMark {
    /// The page it is on.
    pub page: usize,
    /// Its corners, in points on its page: the top left, the top right and
    /// the bottom left of the movie, rotated and flipped as it is.
    pub corners: [(f64, f64); 3],
    /// How opaque it is, from 0 to 1.
    pub opacity: f64,
    /// What the page draws over it.
    pub over: DisplayList,
}

/// The radius of the button of a movie, in pixels.
pub const MOVIE_BUTTON: f64 = 17.0;

/// An image gallery with no images, which the view says to drag images to
/// (B-124-images AC-27). In points on its page.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EmptyGallery {
    /// The page it is on.
    pub page: usize,
    /// The gallery.
    pub id: desk_model::NodeId,
    /// The middle of its frame, its width and height, and the angle it is
    /// turned by, in radians, counterclockwise.
    pub center: (f64, f64),
    pub size: (f64, f64),
    pub angle: f64,
    /// Whether it has the button that adds images: a locked one has none.
    pub button: bool,
}

/// An image whose mask is changed on the page, as the mockups draw it:
/// the whole picture faint outside the mask, the dashed outline of the mask
/// and the black handles of what the drags move (OBJ-04). All in points on
/// the page.
#[derive(Clone, Debug)]
pub struct MaskMark {
    /// The page it is on.
    pub page: usize,
    /// The whole picture, and where its corner is.
    pub picture: DisplayList,
    pub at: (f64, f64),
    /// How opaque it is outside the mask.
    pub faint: f64,
    /// The outline of the mask.
    pub outline: Vec<desk_model::PathSegment>,
    /// The corners of the picture, and those of the mask, in order around.
    pub corners: [(f64, f64); 4],
    pub mask: [(f64, f64); 4],
    /// Where the handles are.
    pub handles: Vec<(f64, f64)>,
    /// Whether they are those of the picture, which then has a line around.
    pub picture_held: bool,
}

/// A shape being drawn with the pen or having its points edited: its
/// outline, its points and the handles of its curves (OBJ-09, OBJ-10).
#[derive(Clone, Debug, PartialEq)]
pub struct PathMark {
    /// The page it is on.
    pub page: usize,
    /// The outline, in points on the page.
    pub outline: Vec<desk_model::PathSegment>,
    /// Its points.
    pub points: Vec<PointMark>,
    /// The handles of its curves, from their point.
    pub handles: Vec<((f64, f64), (f64, f64))>,
    /// The middles of its lines, which a drag makes into points.
    pub middles: Vec<(f64, f64)>,
    /// The colour and the width, in points, of a line being drawn in a
    /// drawing, which shows as it will be (W117); none for the thin blue
    /// line of a shape.
    pub ink: Option<(desk_model::Rgba, f64)>,
}

/// A point of a shape over the page.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PointMark {
    /// Where it is, in points on the page.
    pub at: (f64, f64),
    pub selected: bool,
    /// Whether it is on a curve and not a corner.
    pub curve: bool,
}

impl PointMark {
    /// A corner that is not selected.
    pub fn corner(at: (f64, f64)) -> Self {
        Self {
            at,
            selected: false,
            curve: false,
        }
    }
}

/// How far the stroke at the end of the line of a size goes to each side,
/// in pixels.
const MEASURE_END: f64 = 3.5;

/// How long the arrow at the end of that line is, and how far it goes to
/// each side, in pixels.
const MEASURE_ARROW: (f64, f64) = (5.0, 2.5);

/// What a guide shows, and so how it is drawn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GuideLook {
    /// An alignment: a line.
    Alignment,
    /// A size or a space: a line with an arrow and a stroke at each end,
    /// as in Keynote 16.0 (D-159).
    Measure,
    /// The way of a corner that keeps the proportions: a dotted line.
    Diagonal,
}

/// An alignment guide, from one point of a page to another.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Guide {
    /// The page it is on.
    pub page: usize,
    /// Where it starts.
    pub from: (f64, f64),
    /// Where it ends.
    pub to: (f64, f64),
    /// What it shows.
    pub look: GuideLook,
}

/// A line under text that the spelling checker or the proofreader marks.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Squiggle {
    /// Where the text is.
    pub span: SpanRect,
    /// Whether it is a mistake of the proofreader, drawn in green, rather
    /// than a misspelling, in red.
    pub proofreading: bool,
}

/// The document area of a window.
#[derive(Clone)]
pub struct DocumentView {
    scrolled: gtk::ScrolledWindow,
    area: gtk::DrawingArea,
    /// Holds the text being composed with an input method, over the area.
    fixed: gtk::Fixed,
    preedit: gtk::Label,
    /// The movie that plays, and what its page draws over it.
    player: gtk::Picture,
    over: gtk::DrawingArea,
    state: Rc<RefCell<State>>,
}

impl DocumentView {
    /// An empty document area.
    pub fn new() -> Self {
        let area: gtk::DrawingArea = DocumentArea::default().upcast();
        area.set_focusable(true);
        area.set_can_focus(true);
        area.add_css_class("desk-document");
        area.set_cursor_from_name(Some("text"));
        let fixed = gtk::Fixed::builder().can_target(false).build();
        let preedit = gtk::Label::builder().visible(false).build();
        preedit.add_css_class("desk-preedit");
        fixed.put(&preedit, 0.0, 0.0);
        let player = gtk::Picture::builder()
            .content_fit(gtk::ContentFit::Fill)
            .accessible_role(gtk::AccessibleRole::Presentation)
            .visible(false)
            .build();
        fixed.put(&player, 0.0, 0.0);
        let over = gtk::DrawingArea::builder()
            .accessible_role(gtk::AccessibleRole::Presentation)
            .visible(false)
            .build();
        fixed.put(&over, 0.0, 0.0);
        let overlay = gtk::Overlay::builder().child(&area).build();
        overlay.add_overlay(&fixed);
        let scrolled = gtk::ScrolledWindow::builder()
            .child(&overlay)
            .hexpand(true)
            .vexpand(true)
            .build();
        // The area is as big as all the pages, so the viewport would
        // scroll to its top whenever it takes the keyboard back from a
        // button: a click on a later page would show the first. The
        // editor scrolls to the cursor itself.
        if let Some(viewport) = scrolled.child().and_downcast::<gtk::Viewport>() {
            viewport.set_scroll_to_focus(false);
        }
        let state = Rc::new(RefCell::new(State {
            pages: Rc::default(),
            zoom: geometry::DEFAULT_ZOOM,
            columns: 1,
            book: false,
            alone: None,
            edgeless: false,
            comment_room: Vec::new(),
            fit: None,
            auto_center: false,
            painter: Painter::new().ok(),
            on_zoom: Vec::new(),
            on_pages: Vec::new(),
            screen: false,
            on_width: Vec::new(),
            selection: Vec::new(),
            caret: None,
            caret_on: true,
            invisibles: Vec::new(),
            invisibles_color: crate::preferences::INVISIBLES_COLOR,
            backdrop: None,
            objects: Vec::new(),
            tabs: None,
            frozen: Vec::new(),
            cross: None,
            held: (0.0, 0.0),
            guides: Vec::new(),
            guide_color: crate::preferences::GUIDE_COLOR,
            drag_label: None,
            paths: Vec::new(),
            mask: None,
            empty_galleries: Vec::new(),
            player: None,
            marquee: None,
            list_drop: None,
            pins: Vec::new(),
            threads: Vec::new(),
            clipped: Vec::new(),
            link_badges: Vec::new(),
            outlines: Vec::new(),
            fixed_guides: Vec::new(),
            template_guides: Vec::new(),
            template_guide_color: crate::preferences::TEMPLATE_GUIDE_COLOR,
            dragged_guide: None,
            squiggles: Vec::new(),
            reference_marks: Vec::new(),
            comment_marks: Vec::new(),
            comment_flags: Vec::new(),
            change_marks: Vec::new(),
            change_bars: Vec::new(),
        }));
        let view = Self {
            scrolled,
            area,
            fixed,
            preedit,
            player,
            over,
            state,
        };
        view.connect_drawing();
        view.connect_player();
        view.connect_zoom_gestures();
        // A zoom that fits the window follows it, once GTK has laid the
        // window out: a size that the area asks for in the middle of that is
        // lost, and the page stayed off the middle (B-222).
        let due = Rc::new(std::cell::Cell::new(false));
        for adjustment in [view.scrolled.hadjustment(), view.scrolled.vadjustment()] {
            let (weak, due) = (view.downgrade(), due.clone());
            adjustment.connect_page_size_notify(move |_| {
                if due.replace(true) {
                    return;
                }
                let (weak, due) = (weak.clone(), due.clone());
                glib::idle_add_local_full(glib::Priority::HIGH_IDLE, move || {
                    due.set(false);
                    if let Some(view) = weak.upgrade() {
                        view.refit();
                        view.width_changed();
                    }
                    glib::ControlFlow::Break
                });
            });
        }
        view
    }

    /// The widget to put in a window.
    pub fn widget(&self) -> &gtk::ScrolledWindow {
        &self.scrolled
    }

    /// The pages as they are drawn now.
    pub(crate) fn drawn_pages(&self) -> Rc<Vec<DisplayList>> {
        self.state.borrow().pages.clone()
    }

    /// Shows the pages of a document.
    pub fn set_pages(&self, pages: Vec<DisplayList>) {
        {
            let mut state = self.state.borrow_mut();
            let last = pages.len().saturating_sub(1);
            state.alone = state.alone.map(|page| page.min(last));
            state.pages = Rc::new(pages);
        }
        self.resize();
        self.pages_moved();
    }

    /// Shows one page at a time, as a presentation shows its slides, or
    /// the pages one after the other (S001).
    pub fn set_alone(&self, on: bool) {
        self.state.borrow_mut().edgeless = false;
        if self.shows_alone() == on {
            return;
        }
        self.state.borrow_mut().alone = on.then_some(0);
        self.resize();
    }

    /// Shows one page at a time, without edges, as a spreadsheet shows its
    /// sheets (T172).
    pub fn set_sheets(&self) {
        self.set_alone(true);
        self.state.borrow_mut().edgeless = true;
        self.resize();
    }

    /// The part of the page shown alone that is in sight, in points: its
    /// left, top, right and bottom.
    pub fn in_sight(&self) -> Option<(f64, f64, f64, f64)> {
        self.in_sight_of(self.current_page()?)
    }

    /// What is in sight, in points of a page: its left, top, right and
    /// bottom.
    pub fn in_sight_of(&self, page: usize) -> Option<(f64, f64, f64, f64)> {
        let (h, v) = (self.scrolled.hadjustment(), self.scrolled.vadjustment());
        let (x0, y0) = self.on_page(page, h.value(), v.value())?;
        let (x1, y1) = self.on_page(page, h.value() + h.page_size(), v.value() + v.page_size())?;
        Some((x0, y0, x1, y1))
    }

    /// The pages of which some part is in sight.
    pub fn pages_in_sight(&self) -> Vec<usize> {
        let (h, v) = (self.scrolled.hadjustment(), self.scrolled.vadjustment());
        let sees = |at: &gtk::Adjustment, start: f64, length: f64| {
            start < at.value() + at.page_size() && start + length > at.value()
        };
        let (rects, _, _) = self.layout();
        rects
            .iter()
            .filter(|(_, r)| sees(&h, r.x, r.width) && sees(&v, r.y, r.height))
            .map(|(page, _)| *page)
            .collect()
    }

    /// Puts a widget over the area, which scrolls with it, and under the
    /// input method and the player, whose layer `WeakView::upgrade` finds
    /// as the last one.
    pub fn add_over(&self, widget: &impl IsA<gtk::Widget>) {
        if let Some(overlay) = self.area.parent().and_downcast::<gtk::Overlay>() {
            overlay.add_overlay(widget);
            widget.insert_before(&overlay, Some(&self.fixed));
        }
    }

    /// A point near the middle of the part in sight, on the area.
    pub fn middle_in_sight(&self) -> (f64, f64) {
        let (h, v) = (self.scrolled.hadjustment(), self.scrolled.vadjustment());
        (
            h.value() + h.page_size() / 2.0,
            v.value() + v.page_size() / 3.0,
        )
    }

    /// Whether it shows one page at a time.
    pub fn shows_alone(&self) -> bool {
        self.state.borrow().alone.is_some()
    }

    /// Shows a page in the place of the one shown alone, if it shows them
    /// so.
    pub fn turn_to(&self, page: usize) {
        {
            let mut state = self.state.borrow_mut();
            if state.alone.is_none_or(|shown| shown == page) || page >= state.pages.len() {
                return;
            }
            state.alone = Some(page);
        }
        self.resize();
        self.pages_moved();
    }

    /// Tells those who follow the pages that they changed. The callbacks
    /// may read the view, so they run without the borrow.
    fn pages_moved(&self) {
        let callbacks = std::mem::take(&mut self.state.borrow_mut().on_pages);
        for callback in &callbacks {
            callback();
        }
        let mut state = self.state.borrow_mut();
        let added = std::mem::take(&mut state.on_pages);
        state.on_pages = callbacks;
        state.on_pages.extend(added);
    }

    /// Shows one page again, drawn otherwise, as a drawing being animated
    /// draws it (W117): the pages keep their sizes.
    pub fn set_page(&self, index: usize, page: DisplayList) {
        if let Some(shown) = Rc::make_mut(&mut self.state.borrow_mut().pages).get_mut(index) {
            *shown = page;
        }
        self.area.queue_draw();
    }

    /// Runs `draw` with the painter of the pages, which has their pictures
    /// ready, for what else shows them (B-287).
    pub(crate) fn with_painter<R>(&self, draw: impl FnOnce(&mut Painter) -> R) -> Option<R> {
        self.state.borrow_mut().painter.as_mut().map(draw)
    }

    /// The widget that takes the keyboard and the pointer.
    pub fn area(&self) -> &gtk::DrawingArea {
        &self.area
    }

    /// The widget that gives screen readers the text.
    pub fn access(&self) -> DocumentArea {
        self.area
            .clone()
            .downcast()
            .expect("the area is a document area")
    }

    /// Sets the selection and the cursor drawn over the pages.
    pub fn set_marks(&self, selection: Vec<SpanRect>, caret: Option<CaretRect>) {
        {
            let mut state = self.state.borrow_mut();
            state.selection = selection;
            state.caret = caret;
            state.caret_on = true;
        }
        self.area.queue_draw();
    }

    /// The parts of the selection drawn on a page.
    #[cfg(test)]
    pub(crate) fn shown_selection(&self, page: usize) -> Vec<SpanRect> {
        self.state.borrow().shown_selection(page).copied().collect()
    }

    /// Shows the reference tabs of a table over its page, with its selected
    /// cells as they draw them, or none (T058).
    pub(crate) fn set_reference_tabs(&self, mut tabs: Option<ReferenceTabs>) {
        let mut state = self.state.borrow_mut();
        // What the pointer does with them goes on.
        if let (Some(tabs), Some(was)) = (&mut tabs, &state.tabs) {
            (tabs.hover, tabs.side, tabs.hint) = (was.hover, was.side, was.hint);
        }
        state.tabs = tabs;
        drop(state);
        self.area.queue_draw();
    }

    /// Sets the tables with headers that stay in sight (T055).
    pub(crate) fn set_frozen(&self, tables: Vec<FrozenTable>) {
        let mut state = self.state.borrow_mut();
        if state.frozen != tables {
            state.frozen = tables;
            drop(state);
            self.area.queue_draw();
        }
    }

    /// The headers that stay on a page now, away from their places.
    fn strips(&self, page: usize) -> Vec<Strip> {
        if self.state.borrow().frozen.is_empty() {
            return Vec::new();
        }
        let sight = self.in_sight_of(page);
        let scale = self.scale();
        sight.map_or_else(Vec::new, |sight| {
            strips(&self.state.borrow(), page, sight, scale)
        })
    }

    /// Starts or ends a press at a point of the area: until it ends, the
    /// points of the page are counted from the header that is drawn there.
    pub(crate) fn hold(&self, at: Option<(f64, f64)>) {
        let held = at.and_then(|(x, y)| {
            let (page, ..) = self.page_at(x, y)?;
            Some(shift_under(&self.strips(page), self.on_page(page, x, y)?))
        });
        self.state.borrow_mut().held = held.unwrap_or_default();
    }

    /// The part of the reference tabs under a point of a page (B-122).
    pub(crate) fn bar_at(&self, page: usize, x: f64, y: f64) -> Option<Part> {
        let scale = self.scale();
        let state = self.state.borrow();
        let tabs = state.tabs.as_ref().filter(|tabs| tabs.page == page)?;
        tabs.at(x, y, scale)
    }

    /// What `ask` finds in the reference tabs, if they show.
    pub(crate) fn with_bars<R>(&self, ask: impl FnOnce(&ReferenceTabs) -> Option<R>) -> Option<R> {
        self.state.borrow().tabs.as_ref().and_then(ask)
    }

    /// Shows the outline of what a drag of the reference tabs would leave,
    /// or none.
    pub(crate) fn set_bar_hint(&self, hint: Option<reference_tabs::Box>) {
        if let Some(tabs) = &mut self.state.borrow_mut().tabs {
            tabs.hint = hint;
        }
        self.area.queue_draw();
    }

    /// Lights the part of the reference tabs under a point of a page, and
    /// takes the yellow dot to the side of the cells that is there.
    pub(crate) fn hover_bars(&self, at: Option<(usize, f64, f64)>) {
        let scale = self.scale();
        let mut state = self.state.borrow_mut();
        let Some(tabs) = &mut state.tabs else { return };
        let at = at.filter(|(page, ..)| *page == tabs.page);
        let was = (tabs.hover, tabs.side);
        if let Some((_, x, y)) = at {
            tabs.side = tabs.side_at(x, y, scale);
        }
        tabs.hover = at.and_then(|(_, x, y)| tabs.at(x, y, scale));
        let changed = was != (tabs.hover, tabs.side);
        drop(state);
        if changed {
            self.area.queue_draw();
        }
    }

    /// Shows the row and the column of a cell, or none (T081).
    pub(crate) fn set_cross(&self, cross: Option<Cross>) {
        let was = std::mem::replace(&mut self.state.borrow_mut().cross, cross);
        if was != self.state.borrow().cross {
            self.area.queue_draw();
        }
    }

    /// Whether it shows the row and the column of a cell.
    #[cfg(test)]
    pub(crate) fn has_cross(&self) -> bool {
        self.state.borrow().cross.is_some()
    }

    /// Sets the color of the alignment guides, and of the guides fixed on
    /// the pages (OBJ-27).
    pub fn set_guide_color(&self, color: desk_model::Rgba) {
        self.state.borrow_mut().guide_color = color;
        self.area.queue_draw();
    }

    /// Sets the color of the guides of the page templates.
    pub fn set_template_guide_color(&self, color: desk_model::Rgba) {
        self.state.borrow_mut().template_guide_color = color;
        self.area.queue_draw();
    }

    /// What shows next to the pointer during a drag.
    #[cfg(test)]
    pub(crate) fn drag_label(&self) -> Option<String> {
        let state = self.state.borrow();
        state.drag_label.as_ref().map(|label| label.text.clone())
    }

    /// Shows a few words next to a point of a page while objects are
    /// dragged, or none (OBJ-23).
    pub fn set_drag_label(&self, label: Option<DragLabel>) {
        {
            let mut state = self.state.borrow_mut();
            if state.drag_label == label {
                return;
            }
            state.drag_label = label;
        }
        self.area.queue_draw();
        self.over.queue_draw();
    }

    /// The words next to the pointer in a drag, how many guides show, and
    /// whether they are drawn on a page in a color.
    #[cfg(test)]
    pub(crate) fn drag_marks(&self, page: usize, color: (u8, u8, u8)) -> (String, usize, bool) {
        let rect = self.page_rect(page).unwrap();
        let scale = self.scale();
        let state = self.state.borrow();
        let (width, height) = (2000, 2000);
        let format = gtk::cairo::Format::ARgb32;
        let mut surface = gtk::cairo::ImageSurface::create(format, width, height).unwrap();
        let cr = gtk::cairo::Context::new(&surface).unwrap();
        draw_objects(&cr, &state, page, &rect, scale);
        drop(cr);
        let wanted = [color.2, color.1, color.0, 255];
        let drawn = surface.data().unwrap().as_chunks::<4>().0.contains(&wanted);
        let label = state.drag_label.as_ref().map(|l| l.text.clone());
        (label.unwrap_or_default(), state.guides.len(), drawn)
    }

    /// What is drawn around the selected objects.
    #[cfg(test)]
    pub(crate) fn object_marks(&self) -> Vec<ObjectMark> {
        self.state.borrow().objects.clone()
    }

    /// Sets the selected objects and the guides drawn over the pages.
    pub fn set_object_marks(&self, objects: Vec<ObjectMark>, guides: Vec<Guide>) {
        {
            let mut state = self.state.borrow_mut();
            if state.objects == objects && state.guides == guides {
                return;
            }
            state.objects = objects;
            state.guides = guides;
        }
        self.area.queue_draw();
        self.over.queue_draw();
    }

    /// Shows the rectangle of a drag that selects objects, or none
    /// (OBJ-21).
    pub fn set_marquee(&self, marquee: Option<Marquee>) {
        if self.state.borrow().marquee == marquee {
            return;
        }
        self.state.borrow_mut().marquee = marquee;
        self.area.queue_draw();
    }

    /// Shows where a dragged list item would go, or nothing (PXV-11).
    pub fn set_list_drop(&self, mark: Option<ListDropMark>) {
        if self.state.borrow().list_drop == mark {
            return;
        }
        self.state.borrow_mut().list_drop = mark;
        self.area.queue_draw();
    }

    /// Shows the pins of the objects that move with the text.
    pub fn set_pins(&self, pins: Vec<PinMark>) {
        if self.state.borrow().pins == pins {
            return;
        }
        self.state.borrow_mut().pins = pins;
        self.area.queue_draw();
    }

    /// The pins that show.
    #[cfg(test)]
    pub fn pins(&self) -> Vec<PinMark> {
        self.state.borrow().pins.clone()
    }

    /// Shows the marks of the threads of text boxes (PXV-13), and of the
    /// text that does not fit (OBJ-12).
    pub fn set_thread_marks(&self, marks: Vec<ThreadMark>, clipped: Vec<ClippedMark>) {
        let mut state = self.state.borrow_mut();
        if state.threads == marks && state.clipped == clipped {
            return;
        }
        (state.threads, state.clipped) = (marks, clipped);
        drop(state);
        self.area.queue_draw();
    }

    /// Shows the badges of the objects with a link (B-316).
    pub fn set_link_badges(&self, badges: Vec<LinkBadge>) {
        if self.state.borrow().link_badges == badges {
            return;
        }
        self.state.borrow_mut().link_badges = badges;
        self.area.queue_draw();
    }

    /// Whether a point of the area is on a badge.
    pub fn on_link_badge(&self, badge: &LinkBadge, x: f64, y: f64) -> bool {
        let scale = self.scale();
        let ((cx, cy), (dx, dy)) = (badge.corner, badge.inward);
        self.to_area(badge.page, cx + dx / scale, cy + dy / scale)
            .is_some_and(|(cx, cy)| (x - cx).hypot(y - cy) <= LINK_RADIUS)
    }

    /// Shows the outlines of the layout view, or none (INT-09).
    pub fn set_outlines(&self, outlines: Vec<Outline>) {
        if self.state.borrow().outlines == outlines {
            return;
        }
        self.state.borrow_mut().outlines = outlines;
        self.area.queue_draw();
    }

    /// Shows the guides fixed on the pages (OBJ-28), and those of the page
    /// templates.
    pub fn set_fixed_guides(
        &self,
        own: Vec<desk_model::FixedGuide>,
        template: Vec<desk_model::FixedGuide>,
    ) {
        {
            let mut state = self.state.borrow_mut();
            if state.fixed_guides == own && state.template_guides == template {
                return;
            }
            state.fixed_guides = own;
            state.template_guides = template;
        }
        self.area.queue_draw();
    }

    /// Shows a guide being dragged, and whether it is of a page template.
    pub fn set_dragged_guide(&self, guide: Option<(desk_model::FixedGuide, bool)>) {
        if self.state.borrow().dragged_guide != guide {
            self.state.borrow_mut().dragged_guide = guide;
            self.area.queue_draw();
        }
    }

    /// The page under a point of another widget, such as a ruler, the
    /// point on it, in points, and whether the point is over the pages
    /// in sight at all.
    pub fn page_at_widget(
        &self,
        widget: &impl IsA<gtk::Widget>,
        x: f64,
        y: f64,
    ) -> Option<(usize, f64, f64, bool)> {
        let point = widget.compute_point(
            &self.scrolled,
            &gtk::graphene::Point::new(x as f32, y as f32),
        )?;
        let (vx, vy) = (f64::from(point.x()), f64::from(point.y()));
        let inside = vx >= 0.0
            && vy >= 0.0
            && vx <= f64::from(self.scrolled.width())
            && vy <= f64::from(self.scrolled.height());
        let (page, px, py) = self.page_at(
            vx + self.scrolled.hadjustment().value(),
            vy + self.scrolled.vadjustment().value(),
        )?;
        Some((page, px, py, inside))
    }

    /// Shows the frames of a movie over its page, or takes them away
    /// (B-124-media AC-10).
    pub fn set_player(&self, player: Option<(&crate::playback::Player, PlayerMark)>) {
        let (stream, mark) = player.unzip();
        self.player.set_paintable(stream);
        self.state.borrow_mut().player = mark;
        self.place_player();
        self.over.queue_draw();
    }

    #[cfg(test)]
    pub(crate) fn player(&self) -> Option<PlayerMark> {
        self.state.borrow().player.clone()
    }

    /// Puts the movie where its page is now.
    fn place_player(&self) {
        let corners = self.state.borrow().player.as_ref().map(|player| {
            self.player.set_opacity(player.opacity);
            (player.page, player.corners)
        });
        let at = |(page, corners): (usize, [(f64, f64); 3])| {
            let [a, b, c] = corners.map(|(x, y)| self.to_area(page, x, y));
            Some([a?, b?, c?])
        };
        let placed = corners.and_then(at);
        self.player.set_visible(placed.is_some());
        self.over.set_visible(placed.is_some());
        let Some([a, b, c]) = placed else { return };
        let side = |to: (f64, f64)| (to.0 - a.0).hypot(to.1 - a.1).max(1.0);
        let (width, height) = (side(b).ceil(), side(c).ceil());
        self.player.set_size_request(width as i32, height as i32);
        // Turned around its top left corner, and flipped when its corners
        // go around the other way. Not a matrix, which GTK takes for a
        // transform in three dimensions, and cannot draw without a GPU.
        let turned = (b.1 - a.1).atan2(b.0 - a.0).to_degrees();
        let flipped = (b.0 - a.0) * (c.1 - a.1) < (b.1 - a.1) * (c.0 - a.0);
        let placed = gtk::gsk::Transform::new()
            .translate(&gtk::graphene::Point::new(a.0 as f32, a.1 as f32))
            .rotate(turned as f32)
            .scale(1.0, if flipped { -1.0 } else { 1.0 });
        self.fixed.set_child_transform(&self.player, Some(&placed));
        let (x, y, width, height) = around([a, b, c]);
        self.fixed.move_(&self.over, x, y);
        self.over.set_content_width(width as i32);
        self.over.set_content_height(height as i32);
    }

    /// Draws over the movie what its page draws there, and the marks.
    fn connect_player(&self) {
        let view = self.downgrade();
        self.area.connect_resize(move |_, _, _| {
            // The size of a widget changes once GTK has laid out the others.
            let view = view.clone();
            glib::idle_add_local_once(move || {
                if let Some(view) = view.upgrade() {
                    view.place_player();
                }
            });
        });
        let view = self.downgrade();
        self.over.set_draw_func(move |_, cr, _, _| {
            let Some(view) = view.upgrade() else { return };
            let page = view.state.borrow().player.as_ref().map(|p| p.page);
            let Some((page, rect)) = page.and_then(|page| Some((page, view.page_rect(page)?)))
            else {
                return;
            };
            let state = &mut *view.state.borrow_mut();
            let Some(player) = &state.player else { return };
            let scale = state.zoom * PIXELS_PER_POINT;
            let paper = (state.pages.get(page))
                .filter(|list| list.vertical)
                .map(|list| f64::from(list.width));
            let [a, b, c] = player.corners.map(|(x, y)| {
                let (x, y) = paper.map_or((x, y), |paper| (paper - y, x));
                (rect.x + x * scale, rect.y + y * scale)
            });
            let (x, y, ..) = around([a, b, c]);
            cr.translate(-x, -y);
            cr.move_to(a.0, a.1);
            for (x, y) in [b, (b.0 + c.0 - a.0, b.1 + c.1 - a.1), c] {
                cr.line_to(x, y);
            }
            cr.clip();
            if let Some(painter) = state.painter.as_mut() {
                cr.save().ok();
                cr.translate(rect.x, rect.y);
                cr.scale(scale, scale);
                if let Err(error) = painter.paint(cr, &player.over) {
                    glib::g_warning!("desk", "cannot draw over a movie: {error}");
                }
                cr.restore().ok();
            }
            draw_page_marks(cr, state, &view.area, page, &rect, scale);
        });
    }

    /// Shows the galleries with no images, as `set_pages` draws the pages.
    pub fn set_empty_galleries(&self, empty: Vec<EmptyGallery>) {
        self.state.borrow_mut().empty_galleries = empty;
    }

    /// The galleries with no images.
    pub fn empty_galleries(&self) -> Vec<EmptyGallery> {
        self.state.borrow().empty_galleries.clone()
    }

    /// Shows the image whose mask is changed on the page.
    pub fn set_mask_mark(&self, mark: Option<MaskMark>) {
        if mark.is_none() && self.state.borrow().mask.is_none() {
            return;
        }
        self.state.borrow_mut().mask = mark;
        self.area.queue_draw();
    }

    /// Shows the shapes being drawn with the pen or edited.
    pub fn set_path_marks(&self, marks: Vec<PathMark>) {
        if self.state.borrow().paths == marks {
            return;
        }
        self.state.borrow_mut().paths = marks;
        self.area.queue_draw();
    }

    /// Sets the lines under misspelled words and mistakes.
    pub fn set_squiggles(&self, squiggles: Vec<Squiggle>) {
        let changed = {
            let mut state = self.state.borrow_mut();
            let changed = state.squiggles != squiggles;
            state.squiggles = squiggles;
            changed
        };
        if changed {
            self.area.queue_draw();
        }
    }

    /// Marks the cells that the formula being edited reads.
    pub(crate) fn set_reference_marks(&self, marks: Vec<ReferenceMark>) {
        let changed = {
            let mut state = self.state.borrow_mut();
            let changed = state.reference_marks != marks;
            state.reference_marks = marks;
            changed
        };
        if changed {
            self.area.queue_draw();
        }
    }

    /// The cells marked for the formula being edited, with their colors.
    #[cfg(test)]
    pub(crate) fn shown_reference_marks(&self) -> Vec<ReferenceMark> {
        self.state.borrow().reference_marks.clone()
    }

    /// The part of the area that is in sight: its left, its top, its width and
    /// its height, in pixels.
    pub(crate) fn sight(&self) -> (f64, f64, f64, f64) {
        let (h, v) = (self.scrolled.hadjustment(), self.scrolled.vadjustment());
        (h.value(), v.value(), h.page_size(), v.page_size())
    }

    /// Marks the text under comments (W149).
    pub fn set_comment_marks(&self, marks: Vec<(SpanRect, desk_model::AuthorColor)>) {
        let changed = {
            let mut state = self.state.borrow_mut();
            let changed = state.comment_marks != marks;
            state.comment_marks = marks;
            changed
        };
        if changed {
            self.area.queue_draw();
        }
    }

    /// Marks the text of tracked changes (W148).
    pub fn set_change_marks(&self, marks: Vec<ChangeMark>) {
        let changed = {
            let mut state = self.state.borrow_mut();
            let changed = state.change_marks != marks;
            state.change_marks = marks;
            changed
        };
        if changed {
            self.area.queue_draw();
        }
    }

    /// Puts the change bars in the margin (REV-04).
    pub fn set_change_bars(&self, bars: Vec<ChangeBar>) {
        let changed = {
            let mut state = self.state.borrow_mut();
            let changed = state.change_bars != bars;
            state.change_bars = bars;
            changed
        };
        if changed {
            self.area.queue_draw();
        }
    }

    /// The colors of the marks of the comments: on the text, then the
    /// squares and the corners.
    #[cfg(test)]
    pub(crate) fn comment_mark_colors(&self) -> Vec<desk_model::AuthorColor> {
        let state = self.state.borrow();
        let texts = state.comment_marks.iter().map(|(_, color)| *color);
        texts
            .chain(state.comment_flags.iter().map(|f| f.color))
            .collect()
    }

    /// Says how far the comments on each sheet itself go, in points, so that
    /// the view scrolls to them (T174).
    pub fn set_comment_room(&self, room: Vec<(usize, (f64, f64))>) {
        if self.state.borrow().comment_room != room {
            self.state.borrow_mut().comment_room = room;
            self.resize();
        }
    }

    /// Puts the marks of the comments in the margin (W149).
    pub fn set_comment_flags(&self, flags: Vec<CommentFlag>) {
        let changed = {
            let mut state = self.state.borrow_mut();
            let changed = state.comment_flags != flags;
            state.comment_flags = flags;
            changed
        };
        if changed {
            self.area.queue_draw();
        }
    }

    /// Sets the color of the invisible characters (INT-10).
    pub fn set_invisibles_color(&self, color: desk_model::Rgba) {
        self.state.borrow_mut().invisibles_color = color;
        self.area.queue_draw();
    }

    /// Sets the color around the pages, or gives back the window's
    /// (DOC-07).
    pub fn set_backdrop(&self, color: Option<desk_model::Rgba>) {
        self.state.borrow_mut().backdrop = color;
        self.area.queue_draw();
    }

    /// Sets the marks of the invisible characters; none hides them.
    pub fn set_invisibles(&self, marks: Vec<InvisibleMark>) {
        self.state.borrow_mut().invisibles = marks;
        self.area.queue_draw();
    }

    /// Shows or hides the cursor, for blinking.
    pub fn set_caret_on(&self, on: bool) {
        let changed = {
            let mut state = self.state.borrow_mut();
            let changed = state.caret_on != on;
            state.caret_on = on;
            changed
        };
        if changed {
            self.area.queue_draw();
        }
    }

    /// The page under a point of the area and the point on it, in points.
    /// Between pages, the nearest page.
    pub fn page_at(&self, x: f64, y: f64) -> Option<(usize, f64, f64)> {
        let (rects, _, _) = self.layout();
        let scale = self.zoom() * PIXELS_PER_POINT;
        let (index, rect) = rects.into_iter().min_by(|(_, a), (_, b)| {
            let d = |r: &PageRect| {
                let dy = if y < r.y {
                    r.y - y
                } else if y > r.y + r.height {
                    y - r.y - r.height
                } else {
                    0.0
                };
                // Two pages side by side are as far down.
                let dx = if x < r.x {
                    r.x - x
                } else if x > r.x + r.width {
                    x - r.x - r.width
                } else {
                    0.0
                };
                dy + dx
            };
            d(a).total_cmp(&d(b))
        })?;
        let (px, py) = ((x - rect.x) / scale, (y - rect.y) / scale);
        // A page of vertical text is laid out turned: the point on the
        // page it was laid out on (W071).
        Some(match self.turned_width(index) {
            Some(paper) => (index, py, paper - px),
            None => {
                let (dx, dy) = shift_under(&self.strips(index), (px, py));
                (index, px - dx, py - dy)
            }
        })
    }

    /// The width of the paper of a page of vertical text, which is laid
    /// out turned a quarter turn counterclockwise and drawn turned back,
    /// or none for a page whose text runs across (W071). Points on such a
    /// page, given and taken by the view, are on the page laid out.
    fn turned_width(&self, page: usize) -> Option<f64> {
        let state = self.state.borrow();
        let list = state.pages.get(page)?;
        list.vertical.then_some(f64::from(list.width))
    }

    /// The page in the middle of the part of the view in sight, or the one
    /// shown alone.
    pub fn current_page(&self) -> Option<usize> {
        let alone = self.state.borrow().alone;
        if alone.is_some() && self.page_count() > 0 {
            return alone;
        }
        let (h, v) = (self.scrolled.hadjustment(), self.scrolled.vadjustment());
        self.page_at(
            h.value() + h.page_size() / 2.0,
            v.value() + v.page_size() / 3.0,
        )
        .map(|(page, _, _)| page)
    }

    /// Scrolls so that the top of a page is at the top of the view, or
    /// shows it in the place of the page shown alone.
    pub fn scroll_to_page(&self, page: usize) {
        self.turn_to(page);
        if let Some(rect) = self.page_rect(page) {
            self.scrolled
                .vadjustment()
                .set_value(rect.y - geometry::PAGE_GAP / 2.0);
        }
    }

    /// Where a point of a page falls in the area.
    pub fn to_area(&self, page: usize, x: f64, y: f64) -> Option<(f64, f64)> {
        self.to_area_with(page, (x, y), (x, y))
    }

    /// The same, with the header that stays, if one does, at the point `of`.
    fn to_area_with(&self, page: usize, (x, y): (f64, f64), of: (f64, f64)) -> Option<(f64, f64)> {
        let (dx, dy) = shift_of(&self.strips(page), of);
        let (x, y) = (x + dx, y + dy);
        let rect = self.page_rect(page)?;
        let scale = self.zoom() * PIXELS_PER_POINT;
        let (x, y) = match self.turned_width(page) {
            Some(paper) => (paper - y, x),
            None => (x, y),
        };
        Some((rect.x + x * scale, rect.y + y * scale))
    }

    /// The rectangle of the area that a rectangle of a page covers, from
    /// its corners `(x0, y0)` and `(x1, y1)`: its left, top, width and
    /// height, at least a pixel each way. A rectangle of a page of
    /// vertical text turns with it (W071).
    pub fn to_area_rect(
        &self,
        page: usize,
        (x0, y0): (f64, f64),
        (x1, y1): (f64, f64),
    ) -> Option<(f64, f64, f64, f64)> {
        let middle = ((x0 + x1) / 2.0, (y0 + y1) / 2.0);
        let (ax, ay) = self.to_area_with(page, (x0, y0), middle)?;
        let (bx, by) = self.to_area_with(page, (x1, y1), middle)?;
        let (left, top) = (ax.min(bx), ay.min(by));
        Some((
            left,
            top,
            (ax.max(bx) - left).max(1.0),
            (ay.max(by) - top).max(1.0),
        ))
    }

    /// The point of a page under a point of the area, in points, wherever
    /// the point is, on the page or off it: the inverse of
    /// [`Self::to_area`] (W071). While a header that stays in sight is
    /// pressed, it is counted from there.
    pub fn from_area(&self, page: usize, x: f64, y: f64) -> Option<(f64, f64)> {
        let (dx, dy) = self.state.borrow().held;
        let (x, y) = self.on_page(page, x, y)?;
        Some((x - dx, y - dy))
    }

    /// The same, or with the headers that stay, the point of what shows there:
    /// for the pointer out of the window, of what shows at its edge.
    pub(crate) fn point_under(&self, page: usize, x: f64, y: f64) -> Option<(f64, f64)> {
        let (px, py) = self.on_page(page, x, y)?;
        let (x0, y0, x1, y1) = self.in_sight_of(page)?;
        let edge = (
            px.min(x1 - 1.0).max(x0 + 1.0),
            py.min(y1 - 1.0).max(y0 + 1.0),
        );
        let (dx, dy) = shift_under(&self.strips(page), edge);
        Some((px - dx, py - dy))
    }

    /// The point of a page at its place under a point of the area.
    fn on_page(&self, page: usize, x: f64, y: f64) -> Option<(f64, f64)> {
        let rect = self.page_rect(page)?;
        let scale = self.zoom() * PIXELS_PER_POINT;
        let (px, py) = ((x - rect.x) / scale, (y - rect.y) / scale);
        Some(match self.turned_width(page) {
            Some(paper) => (py, paper - px),
            None => (px, py),
        })
    }

    /// Where a point of the paper of a page falls in the part of the view
    /// in sight, in pixels from its top left corner: the paper as it is,
    /// even where vertical text is laid out turned on it (W071).
    pub fn paper_to_visible(&self, page: usize, x: f64, y: f64) -> Option<(f64, f64)> {
        let rect = self.page_rect(page)?;
        let scale = self.zoom() * PIXELS_PER_POINT;
        Some((
            rect.x + x * scale - self.scrolled.hadjustment().value(),
            rect.y + y * scale - self.scrolled.vadjustment().value(),
        ))
    }

    /// How many pixels one point of a page takes at this zoom.
    pub fn scale(&self) -> f64 {
        self.zoom() * PIXELS_PER_POINT
    }

    /// The cursor, if it shows.
    pub fn caret(&self) -> Option<CaretRect> {
        self.state.borrow().caret
    }

    /// Calls `f` whenever the pages move in the view: on scrolling, on a
    /// change of zoom or of size, and when the pages change.
    pub fn connect_moved(&self, f: impl Fn() + 'static) {
        let f = Rc::new(f);
        for adjustment in [self.scrolled.hadjustment(), self.scrolled.vadjustment()] {
            let f = f.clone();
            adjustment.connect_value_changed(move |_| f());
        }
        let resized = f.clone();
        self.area.connect_resize(move |_, _, _| resized());
        let zoomed = f.clone();
        self.connect_zoom_changed(move |_| zoomed());
        self.connect_pages_changed(move || f());
    }

    /// Calls `f` whenever the pages change, or the page shown alone does.
    pub fn connect_pages_changed(&self, f: impl Fn() + 'static) {
        self.state.borrow_mut().on_pages.push(Box::new(f));
    }

    /// Scrolls as little as it takes for a box of a page to be in sight, or
    /// its top left corner when it is larger than the view.
    pub fn scroll_to_box(&self, page: usize, (x0, y0, x1, y1): (f64, f64, f64, f64)) {
        const MARGIN: f64 = 24.0;
        self.turn_to(page);
        let middle = ((x0 + x1) / 2.0, (y0 + y1) / 2.0);
        let corner = |at| self.to_area_with(page, at, middle);
        let (Some((left, top)), Some((right, bottom))) = (corner((x0, y0)), corner((x1, y1)))
        else {
            return;
        };
        // Beside the headers that stay, and not under them.
        let (before, over, after) = self.covered(page, middle);
        let (_, width, height) = self.layout();
        for (adjustment, size, start, end) in [
            (
                self.scrolled.hadjustment(),
                width,
                left - before,
                right + after,
            ),
            (self.scrolled.vadjustment(), height, top - over, bottom),
        ] {
            // The adjustments learn the new size of the area only when GTK
            // lays it out again, so they are told now.
            adjustment.set_upper(adjustment.upper().max(size));
            let (start, end) = (start - MARGIN, end + MARGIN);
            let seen = adjustment.page_size();
            adjustment.set_value(adjustment.value().max(end - seen).min(start));
        }
    }

    /// How much of the view the headers that stay take from what is around a
    /// point of a page, in pixels: at the left, over it and at the right.
    fn covered(&self, page: usize, at: (f64, f64)) -> (f64, f64, f64) {
        let state = self.state.borrow();
        let tables = state.frozen.iter().filter(|table| table.page == page);
        let most = tables
            .map(|table| table.covers(at))
            .fold((0.0, 0.0, 0.0), |a: (f64, f64, f64), b| {
                (a.0.max(b.0), a.1.max(b.1), a.2.max(b.2))
            });
        let scale = state.zoom * PIXELS_PER_POINT;
        (most.0 * scale, most.1 * scale, most.2 * scale)
    }

    /// Scrolls so that a cursor is in sight, on the page it is on.
    pub fn scroll_to(&self, caret: &CaretRect) {
        self.turn_to(caret.page);
        let Some((_, top)) = self.to_area(caret.page, caret.x, caret.top) else {
            return;
        };
        let Some((_, bottom)) = self.to_area(caret.page, caret.x, caret.bottom) else {
            return;
        };
        let vadj = self.scrolled.vadjustment();
        let margin = 24.0;
        let top = top - self.covered(caret.page, (caret.x, caret.top)).1;
        if top - margin < vadj.value() {
            vadj.set_value(top - margin);
        } else if bottom + margin > vadj.value() + vadj.page_size() {
            vadj.set_value(bottom + margin - vadj.page_size());
        }
    }

    /// Shows the text being composed with an input method at the cursor,
    /// or hides it when `text` is empty.
    pub fn set_preedit(&self, text: &str) {
        let caret = self.state.borrow().caret;
        let place = caret.and_then(|c| self.to_area(c.page, c.x, c.top));
        match place {
            Some((x, y)) if !text.is_empty() => {
                let escaped = glib::markup_escape_text(text);
                self.preedit.set_markup(&format!("<u>{escaped}</u>"));
                self.fixed.move_(&self.preedit, x, y);
                self.preedit.set_visible(true);
            }
            _ => self.preedit.set_visible(false),
        }
    }

    /// How many pages it shows.
    pub fn page_count(&self) -> usize {
        self.state.borrow().pages.len()
    }

    /// The zoom, as a fraction.
    pub fn zoom(&self) -> f64 {
        self.state.borrow().zoom
    }

    /// Sets the zoom, keeping the middle of the view where it was. The
    /// zoom no longer follows the window.
    pub fn set_zoom(&self, zoom: f64) {
        self.state.borrow_mut().fit = None;
        self.apply_zoom(zoom);
    }

    /// The box around what is selected, on its page, in points: the
    /// selected objects, or else the selected text (B-027).
    pub fn selection_bounds(&self) -> Option<(usize, (f64, f64, f64, f64))> {
        let state = self.state.borrow();
        if let Some(mask) = &state.mask {
            // All of the picture under a mask that is being changed.
            let points = mask.corners.iter().chain(&mask.mask).copied();
            return geometry::bounds(points).map(|b| (mask.page, b));
        }
        if let Some(page) = state.objects.first().map(|o| o.page) {
            let points = state
                .objects
                .iter()
                .filter(|o| o.page == page)
                .flat_map(|o| o.outline.iter().chain(o.dots.iter().map(|(at, _)| at)))
                .copied();
            return geometry::bounds(points).map(|b| (page, b));
        }
        let page = state.selection.first()?.page;
        let points = state
            .selection
            .iter()
            .filter(|s| s.page == page)
            .flat_map(|s| [(s.x0, s.y0), (s.x1, s.y1)]);
        geometry::bounds(points).map(|b| (page, b))
    }

    /// Zooms so that a box of a page fills the view, and scrolls it to the
    /// middle (Zoom to Selection, Zoom to Fit Content). The zoom no longer
    /// follows the window.
    pub fn zoom_to_box(&self, page: usize, (x0, y0, x1, y1): (f64, f64, f64, f64)) {
        let zoom = geometry::fit_box(
            x1 - x0,
            y1 - y0,
            f64::from(self.scrolled.width()),
            f64::from(self.scrolled.height()),
        );
        self.state.borrow_mut().fit = None;
        self.apply_zoom(zoom);
        self.center_on(page, (x0 + x1) / 2.0, (y0 + y1) / 2.0);
    }

    /// Zooms so that a page and whatever reaches beyond it, `beyond`, fill
    /// the view (Zoom to Fit Content, B-027).
    pub fn zoom_to_content(&self, page: usize, beyond: Option<(f64, f64, f64, f64)>) {
        let Some((width, height)) = self.sizes().get(page).copied() else {
            return;
        };
        let corners = [(0.0, 0.0), (width, height)];
        let more = beyond.map(|(x0, y0, x1, y1)| [(x0, y0), (x1, y1)]);
        if let Some(bounds) =
            geometry::bounds(corners.into_iter().chain(more.into_iter().flatten()))
        {
            self.zoom_to_box(page, bounds);
        }
    }

    /// Whether a change of zoom keeps the page in sight in the middle of
    /// the view (Auto-Center, B-027).
    pub fn set_auto_center(&self, on: bool) {
        self.state.borrow_mut().auto_center = on;
        if on && let Some(page) = self.current_page() {
            self.center_page(page);
        }
    }

    /// Scrolls so that a point of a page is in the middle of the view.
    fn center_on(&self, page: usize, x: f64, y: f64) {
        let (rects, width, height) = self.layout();
        let Some(&(_, rect)) = rects.iter().find(|(index, _)| *index == page) else {
            return;
        };
        let scale = self.scale();
        let (hadj, vadj) = (self.scrolled.hadjustment(), self.scrolled.vadjustment());
        // The adjustments learn the new size of the area only when GTK
        // lays it out again, so they are told now.
        hadj.set_upper(hadj.upper().max(width));
        vadj.set_upper(vadj.upper().max(height));
        hadj.set_value(rect.x + x * scale - hadj.page_size() / 2.0);
        vadj.set_value(rect.y + y * scale - vadj.page_size() / 2.0);
    }

    fn center_page(&self, page: usize) {
        let Some((width, height)) = self.sizes().get(page).copied() else {
            return;
        };
        self.center_on(page, width / 2.0, height / 2.0);
    }

    /// Makes the zoom fit the window, and follow it, or not.
    pub fn set_fit(&self, fit: Option<geometry::Fit>) {
        self.state.borrow_mut().fit = fit;
        self.refit();
    }

    /// How the zoom follows the window, if it does.
    pub fn fit(&self) -> Option<geometry::Fit> {
        self.state.borrow().fit
    }

    /// Shows one page to a row, or two side by side (INT-08).
    pub fn set_columns(&self, columns: usize) {
        let columns = columns.clamp(1, 2);
        if self.columns() == columns {
            return;
        }
        self.state.borrow_mut().columns = columns;
        self.resize();
        self.refit();
    }

    /// Shows facing pages side by side as spreads (EST-11).
    pub fn set_book(&self, book: bool) {
        if self.state.borrow().book != book {
            self.state.borrow_mut().book = book;
            self.resize();
        }
    }

    /// How many pages show side by side.
    pub fn columns(&self) -> usize {
        self.state.borrow().columns
    }

    fn refit(&self) {
        let zoom = match self.fit() {
            Some(geometry::Fit::Width) => self.fit_width_zoom(),
            Some(geometry::Fit::Page) => self.fit_page_zoom(),
            None => return,
        };
        if self.scrolled.width() > 0 {
            self.apply_zoom(zoom);
        }
    }

    fn apply_zoom(&self, zoom: f64) {
        let smallest = match self.fit() {
            Some(_) => geometry::SMALLEST_FIT,
            // Zoom Out stays at a zoom that fitted below the levels.
            None => geometry::ZOOM_LEVELS[0].min(self.zoom()),
        };
        let zoom = zoom.clamp(smallest, geometry::ZOOM_LEVELS[8]);
        let old = self.zoom();
        if (zoom - old).abs() < 1e-9 {
            return;
        }
        let vadj = self.scrolled.vadjustment();
        let middle = (vadj.value() + vadj.page_size() / 2.0) / old;
        let centered = self
            .state
            .borrow()
            .auto_center
            .then(|| self.current_page())
            .flatten();
        self.state.borrow_mut().zoom = zoom;
        self.resize();
        match centered {
            Some(page) => self.center_page(page),
            None => vadj.set_value(middle * zoom - vadj.page_size() / 2.0),
        }
        // The callbacks may read the view, so they run without the borrow.
        let callbacks = std::mem::take(&mut self.state.borrow_mut().on_zoom);
        for callback in &callbacks {
            callback(zoom);
        }
        self.state.borrow_mut().on_zoom = callbacks;
        self.width_changed();
    }

    /// Calls `f` with the new zoom whenever it changes.
    pub fn connect_zoom_changed(&self, f: impl Fn(f64) + 'static) {
        self.state.borrow_mut().on_zoom.push(Box::new(f));
    }

    /// The zoom at which the widest page fills the width of the view.
    pub fn fit_width_zoom(&self) -> f64 {
        let (width, _) = self.largest_page();
        geometry::fit_width(width, f64::from(self.scrolled.width()), self.columns())
    }

    /// The zoom at which a whole page fits in the view.
    pub fn fit_page_zoom(&self) -> f64 {
        let (width, height) = self.largest_page();
        geometry::fit_page(
            width,
            height,
            f64::from(self.scrolled.width()),
            f64::from(self.scrolled.height()),
            self.columns(),
        )
    }

    fn largest_page(&self) -> (f64, f64) {
        let sizes = self.sizes();
        if sizes.is_empty() {
            // US Letter, the paper of the blank templates.
            return (612.0, 792.0);
        }
        sizes.into_iter().fold((0.0, 0.0), |(w, h), (pw, ph)| {
            (f64::max(w, pw), f64::max(h, ph))
        })
    }

    fn sizes(&self) -> Vec<(f64, f64)> {
        self.state
            .borrow()
            .pages
            .iter()
            .map(|p| (f64::from(p.width), f64::from(p.height)))
            .collect()
    }

    /// The pages shown, by index, where they are in the area, and the size
    /// the area needs. The area is as large as the view when that is
    /// larger, which the adjustments know as soon as the zoom changes and
    /// the area only once GTK lays it out again.
    fn layout(&self) -> (Vec<(usize, PageRect)>, f64, f64) {
        let state = self.state.borrow();
        let room = (
            self.scrolled.hadjustment().page_size(),
            self.scrolled.vadjustment().page_size(),
        );
        place(&self.sizes(), &state, room)
    }

    /// The size of a page or of a sheet, in points.
    pub fn page_size(&self, page: usize) -> Option<(f64, f64)> {
        let rect = self.page_rect(page)?;
        let scale = self.scale();
        Some((rect.width / scale, rect.height / scale))
    }

    /// Where a page is in the area, if it shows.
    fn page_rect(&self, page: usize) -> Option<PageRect> {
        let (rects, _, _) = self.layout();
        rects
            .into_iter()
            .find_map(|(index, rect)| (index == page).then_some(rect))
    }

    /// Shows the text in one flow without the edges of pages, or the
    /// pages (Screen View, PXV-01).
    pub fn set_screen(&self, on: bool) {
        self.state.borrow_mut().screen = on;
        self.resize();
    }

    /// How wide the flow of Screen View is, in points: as wide as the
    /// view, at its zoom.
    pub fn screen_width(&self) -> f64 {
        let page = self.scrolled.hadjustment().page_size();
        let pixels = if page > 0.0 {
            page
        } else {
            f64::from(self.scrolled.width())
        };
        pixels.floor().max(1.0) / self.scale()
    }

    /// Calls `f` whenever the width of the flow of Screen View may have
    /// changed: when the view is resized or zoomed. `f` says whether it is
    /// still wanted: false once what it updates is gone.
    pub fn connect_width_changed(&self, f: impl Fn() -> bool + 'static) {
        self.state.borrow_mut().on_width.push(Box::new(f));
    }

    fn width_changed(&self) {
        // The callbacks may read the view, so they run without the borrow.
        let mut callbacks = std::mem::take(&mut self.state.borrow_mut().on_width);
        callbacks.retain(|callback| callback());
        let mut state = self.state.borrow_mut();
        let added = std::mem::take(&mut state.on_width);
        state.on_width = callbacks;
        state.on_width.extend(added);
    }

    fn resize(&self) {
        let (_, width, height) = place(&self.sizes(), &self.state.borrow(), (0.0, 0.0));
        self.area.set_content_width(width.ceil() as i32);
        self.area.set_content_height(height.ceil() as i32);
        self.area.queue_draw();
        self.place_player();
    }

    fn connect_drawing(&self) {
        let state = Rc::downgrade(&self.state);
        let scrolled = self.scrolled.downgrade();
        self.area.set_draw_func(move |area, cr, width, height| {
            let (Some(state), Some(scrolled)) = (state.upgrade(), scrolled.upgrade()) else {
                return;
            };
            let mut state = state.borrow_mut();
            let sizes: Vec<(f64, f64)> = state
                .pages
                .iter()
                .map(|p| (f64::from(p.width), f64::from(p.height)))
                .collect();
            let (hadj, vadj) = (scrolled.hadjustment(), scrolled.vadjustment());
            let room = (f64::from(width), f64::from(height));
            let (rects, _, _) = place(&sizes, &state, room);
            let (top, bottom) = (vadj.value(), vadj.value() + vadj.page_size());
            let (left, right) = (hadj.value(), hadj.value() + hadj.page_size());
            cr.rectangle(left, top, right - left, bottom - top);
            cr.clip();
            let scale = state.zoom * PIXELS_PER_POINT;
            let screen = crate::thumbnails::screen_scale(area);
            let dark = adw_is_dark(area);
            if let Some(color) = state.backdrop {
                set_backdrop(cr, color);
                cr.paint().ok();
            }
            // Screen View shows the text on white, without the edges of a
            // page, and a sheet has none.
            let edges = !state.screen && !state.edgeless;
            if !edges {
                cr.set_source_rgb(1.0, 1.0, 1.0);
                cr.paint().ok();
            }
            for (index, rect) in &rects {
                let index = *index;
                if rect.y + rect.height < top || rect.y > bottom {
                    continue;
                }
                if edges {
                    draw_page_frame(cr, rect, dark);
                }
                draw_page(cr, &mut state, area, (index, rect), (scale, screen));
                // The headers that stay, over the cells that go under them.
                let on_page = |x: f64, y: f64| ((x - rect.x) / scale, (y - rect.y) / scale);
                let ((x0, y0), (x1, y1)) = (on_page(left, top), on_page(right, bottom));
                for strip in strips(&state, index, (x0, y0, x1, y1), scale) {
                    let (dx, dy) = ((strip.by.0 * scale).round(), (strip.by.1 * scale).round());
                    let (x0, y0, x1, y1) = strip.part;
                    cr.save().ok();
                    cr.translate(dx, dy);
                    cr.rectangle(
                        rect.x + x0 * scale,
                        rect.y + y0 * scale,
                        (x1 - x0) * scale,
                        (y1 - y0) * scale,
                    );
                    cr.clip();
                    cr.set_source_rgb(1.0, 1.0, 1.0);
                    cr.paint().ok();
                    if let Some(color) = state.backdrop {
                        set_backdrop(cr, color);
                        cr.paint().ok();
                    }
                    draw_page(cr, &mut state, area, (index, rect), (scale, screen));
                    cr.restore().ok();
                }
            }
        });
        // Only what is in sight is drawn, so scrolling draws again.
        for along in [self.scrolled.hadjustment(), self.scrolled.vadjustment()] {
            let area = self.area.downgrade();
            let again = move || {
                if let Some(area) = area.upgrade() {
                    area.queue_draw();
                }
            };
            let more = again.clone();
            along.connect_value_changed(move |_| again());
            along.connect_page_size_notify(move |_| more());
        }
    }

    fn connect_zoom_gestures(&self) {
        // Control and the scroll wheel zoom, as in the document viewers of
        // GNOME.
        let scroll = gtk::EventControllerScroll::new(gtk::EventControllerScrollFlags::VERTICAL);
        let view = self.downgrade();
        scroll.connect_scroll(move |controller, _dx, dy| {
            let control = controller
                .current_event_state()
                .contains(gdk::ModifierType::CONTROL_MASK);
            let Some(view) = view.upgrade() else {
                return glib::Propagation::Proceed;
            };
            if !control || dy == 0.0 {
                return glib::Propagation::Proceed;
            }
            let zoom = view.zoom();
            view.set_zoom(if dy < 0.0 {
                geometry::zoom_in(zoom)
            } else {
                geometry::zoom_out(zoom)
            });
            glib::Propagation::Stop
        });
        self.scrolled.add_controller(scroll);

        let pinch = gtk::GestureZoom::new();
        let view = self.downgrade();
        let start = Rc::new(RefCell::new(geometry::DEFAULT_ZOOM));
        let begin = start.clone();
        let begun = view.clone();
        pinch.connect_begin(move |_, _| {
            if let Some(view) = begun.upgrade() {
                *begin.borrow_mut() = view.zoom();
            }
        });
        pinch.connect_scale_changed(move |_, scale| {
            if let Some(view) = view.upgrade() {
                view.set_zoom(*start.borrow() * scale);
            }
        });
        self.scrolled.add_controller(pinch);
    }

    pub(crate) fn downgrade(&self) -> WeakView {
        WeakView {
            scrolled: self.scrolled.downgrade(),
            area: self.area.downgrade(),
            state: Rc::downgrade(&self.state),
        }
    }
}

impl Default for DocumentView {
    fn default() -> Self {
        Self::new()
    }
}

pub(crate) struct WeakView {
    scrolled: glib::WeakRef<gtk::ScrolledWindow>,
    area: glib::WeakRef<gtk::DrawingArea>,
    state: std::rc::Weak<RefCell<State>>,
}

impl WeakView {
    pub(crate) fn upgrade(&self) -> Option<DocumentView> {
        let area = self.area.upgrade()?;
        let overlay = area.parent()?;
        let fixed = overlay.last_child()?.downcast::<gtk::Fixed>().ok()?;
        let preedit = fixed.first_child()?.downcast::<gtk::Label>().ok()?;
        let player = preedit.next_sibling()?.downcast::<gtk::Picture>().ok()?;
        let over = player.next_sibling()?.downcast().ok()?;
        Some(DocumentView {
            scrolled: self.scrolled.upgrade()?,
            area,
            fixed,
            preedit,
            player,
            over,
            state: self.state.upgrade()?,
        })
    }
}

impl Clone for WeakView {
    fn clone(&self) -> Self {
        Self {
            scrolled: self.scrolled.clone(),
            area: self.area.clone(),
            state: self.state.clone(),
        }
    }
}

/// Whether the window uses the dark style, which darkens the background
/// around the pages but never the pages themselves.
fn adw_is_dark(_widget: &gtk::DrawingArea) -> bool {
    adw::StyleManager::default().is_dark()
}

/// The round button that plays a selected movie or sound, as the mockups
/// draw it: a dark disc with a triangle or two bars, and the blue ring of a
/// sound. The page draws the disc and the speaker of a sound.
fn draw_media_button(
    cr: &gtk::cairo::Context,
    button: &MediaButton,
    (x, y): (f64, f64),
    scale: f64,
) {
    let disc = |r: f64| {
        cr.new_sub_path();
        cr.arc(x, y, r, 0.0, std::f64::consts::TAU);
    };
    let r = button.sound.map_or(MOVIE_BUTTON, |r| r * scale);
    if button.sound.is_some() {
        disc(r * 1.175);
        cr.set_source_rgb(0.21, 0.52, 0.89);
        cr.set_line_width(r * 0.12);
        cr.stroke().ok();
        cr.set_line_width(1.0);
    }
    let Some(shows) = button.shows else { return };
    disc(r);
    if button.sound.is_some() {
        cr.set_source_rgb(0.275, 0.275, 0.282);
    } else {
        cr.set_source_rgba(0.12, 0.12, 0.13, 0.82);
    }
    cr.fill().ok();
    if let Some(progress) = button.progress.filter(|p| *p > 0.0) {
        let top = -std::f64::consts::FRAC_PI_2;
        let to = top + progress * std::f64::consts::TAU;
        cr.new_sub_path();
        cr.arc(x, y, r * 0.92, top, to);
        cr.set_source_rgba(1.0, 1.0, 1.0, 0.8);
        cr.set_line_width(r * 0.1);
        cr.stroke().ok();
        cr.set_line_width(1.0);
    }
    let s = r * 0.45;
    match shows {
        Playing::Play => {
            cr.move_to(x - s * 0.6, y - s);
            cr.line_to(x + s * 0.8, y);
            cr.line_to(x - s * 0.6, y + s);
            cr.close_path();
        }
        Playing::Pause => {
            for side in [-0.75, 0.25] {
                cr.rectangle(x + side * s, y - s * 0.9, s * 0.5, s * 1.8);
            }
        }
    }
    cr.set_source_rgb(1.0, 1.0, 1.0);
    cr.fill().ok();
}

/// Whether a page shows vertical text (W071).
fn pages_vertical(state: &State, page: usize) -> bool {
    state.pages.get(page).is_some_and(|p| p.vertical)
}

/// What shows over a page while it is edited. The marks of a page of
/// vertical text are laid on the page laid out, and turn with it (W071).
fn draw_page_marks(
    cr: &gtk::cairo::Context,
    state: &mut State,
    area: &gtk::DrawingArea,
    page: usize,
    rect: &PageRect,
    scale: f64,
) {
    cr.save().ok();
    if pages_vertical(state, page) {
        let paper = f64::from(state.pages[page].width);
        cr.translate(rect.x + paper * scale, rect.y);
        cr.rotate(std::f64::consts::FRAC_PI_2);
        cr.translate(-rect.x, -rect.y);
    }
    draw_empty_galleries(cr, state, area, page, rect, scale);
    draw_masked(cr, state, page, rect, scale);
    draw_marks(cr, state, page, rect, scale, area.has_focus());
    cr.restore().ok();
}

/// The box of the area around a movie, from three of its corners: its left
/// and top, on a whole pixel, and its width and height.
fn around([a, b, c]: [(f64, f64); 3]) -> (f64, f64, f64, f64) {
    let across = [a.0, b.0, c.0, b.0 + c.0 - a.0];
    let down = [a.1, b.1, c.1, b.1 + c.1 - a.1];
    let least = |of: [f64; 4]| of.into_iter().fold(f64::MAX, f64::min).floor();
    let most = |of: [f64; 4]| of.into_iter().fold(f64::MIN, f64::max).ceil();
    let (x, y) = (least(across), least(down));
    (x, y, most(across) - x, most(down) - y)
}

impl State {
    /// The parts of the selection drawn on a page. The tabs of a table draw its
    /// selected cells; a text selected in a cell being edited has a cursor.
    fn shown_selection(&self, page: usize) -> impl Iterator<Item = &SpanRect> {
        let tabs = self.tabs.as_ref().is_some_and(|tabs| tabs.page == page);
        let shown = !tabs || self.caret.is_some();
        let spans = self.selection.iter();
        spans.filter(move |span| shown && span.page == page)
    }
}

/// Draws from here in the color around the pages.
fn set_backdrop(cr: &gtk::cairo::Context, color: desk_model::Rgba) {
    let [r, g, b, a] = [color.r, color.g, color.b, color.a].map(|part| f64::from(part) / 255.0);
    cr.set_source_rgba(r, g, b, a);
}

/// The headers that stay on a page, of which `sight` is in sight, at `scale`
/// pixels per point.
fn strips(state: &State, page: usize, sight: reference_tabs::Box, scale: f64) -> Vec<Strip> {
    let tables = state.frozen.iter().filter(|table| table.page == page);
    tables
        .flat_map(|table| {
            let tabs = state.tabs.as_ref().filter(|tabs| tabs.page == page);
            let tabs = tabs.filter(|tabs| tabs.grid() == Some(table.grid));
            table.strips(
                sight,
                tabs.map_or((0.0, 0.0, 0.0), |tabs| tabs.around_grid(scale)),
            )
        })
        .collect()
}

/// A page with its marks, at its place in the area and `scale` pixels per
/// point, on a screen with `screen` pixels for each.
fn draw_page(
    cr: &gtk::cairo::Context,
    state: &mut State,
    area: &gtk::DrawingArea,
    (index, rect): (usize, &PageRect),
    (scale, screen): (f64, f64),
) {
    let State {
        pages,
        painter,
        edgeless,
        ..
    } = &mut *state;
    if let Some(painter) = painter.as_mut() {
        painter.set_screen(Some(screen));
        cr.save().ok();
        cr.translate(rect.x, rect.y);
        cr.scale(scale, scale);
        if !*edgeless {
            let (width, height) = (pages[index].width, pages[index].height);
            cr.rectangle(0.0, 0.0, f64::from(width), f64::from(height));
            cr.clip();
        }
        if let Err(error) = painter.paint(cr, &pages[index]) {
            glib::g_warning!("desk", "cannot draw page {}: {error}", index + 1);
        }
        cr.restore().ok();
    }
    draw_page_marks(cr, state, area, index, rect, scale);
}

/// The selection and the cursor on a page.
fn draw_marks(
    cr: &gtk::cairo::Context,
    state: &State,
    page: usize,
    rect: &PageRect,
    scale: f64,
    focused: bool,
) {
    draw_comments(cr, state, page, rect, scale);
    draw_changes(cr, state, page, rect, scale);
    draw_change_bars(cr, state, page, rect, scale);
    draw_invisibles(cr, state, page, rect, scale);
    draw_squiggles(cr, state, page, rect, scale);
    // The accent color of GNOME, lighter without focus.
    let alpha = if focused { 0.3 } else { 0.15 };
    cr.set_source_rgba(0.21, 0.52, 0.89, alpha);
    if let Some((_, parts)) = state.cross.as_ref().filter(|cross| cross.0 == page) {
        for corners in parts {
            for &(x, y) in corners {
                cr.line_to(rect.x + x * scale, rect.y + y * scale);
            }
            cr.close_path();
            cr.new_sub_path();
        }
        cr.fill().ok();
    }
    let tabs = state.tabs.as_ref().filter(|tabs| tabs.page == page);
    if let Some(tabs) = tabs {
        tabs.draw(cr, rect, scale);
    }
    draw_reference_marks(cr, state, page, rect, scale);
    cr.set_source_rgba(0.21, 0.52, 0.89, alpha);
    for span in state.shown_selection(page) {
        span_path(cr, rect, scale, span);
    }
    cr.fill().ok();
    draw_objects(cr, state, page, rect, scale);
    draw_list_drop(cr, state, page, rect, scale);
    draw_pins(cr, state, page, rect, scale);
    draw_threads(cr, state, page, rect, scale);
    draw_clipped(cr, state, page, rect, scale);
    draw_link_badges(cr, state, page, rect, scale);
    draw_drag_label(cr, state, page, rect, scale);
    let Some(caret) = state.caret.filter(|c| c.page == page) else {
        return;
    };
    if !focused || !state.caret_on || !state.selection.is_empty() || !state.objects.is_empty() {
        return;
    }
    cr.set_source_rgb(0.0, 0.0, 0.0);
    cr.set_line_width(1.0);
    on_span(cr, rect, scale, &caret.span(), |at| {
        let x = (rect.x + at.x0 * scale).round() + 0.5;
        cr.move_to(x, rect.y + at.y0 * scale);
        cr.line_to(x, rect.y + at.y1 * scale);
        cr.stroke().ok();
    });
}

/// Draws a rectangle of a page as its line is laid out: `draw` takes it so,
/// and what it draws is turned with the line.
fn on_span(
    cr: &gtk::cairo::Context,
    rect: &PageRect,
    scale: f64,
    span: &SpanRect,
    draw: impl FnOnce(&SpanRect),
) {
    let Some(LaidOut {
        turn,
        x0,
        y0,
        x1,
        y1,
    }) = span.laid_out
    else {
        return draw(span);
    };
    cr.save().ok();
    turn_marks(cr, rect, scale, Some(turn));
    let (page, laid_out) = (span.page, None);
    draw(&SpanRect {
        page,
        x0,
        y0,
        x1,
        y1,
        laid_out,
    });
    cr.restore().ok();
}

/// Adds a rectangle of a page to the path, turned as its line is.
fn span_path(cr: &gtk::cairo::Context, rect: &PageRect, scale: f64, span: &SpanRect) {
    on_span(cr, rect, scale, span, |at| {
        cr.rectangle(
            rect.x + at.x0 * scale,
            rect.y + at.y0 * scale,
            (at.x1 - at.x0) * scale,
            (at.y1 - at.y0) * scale,
        );
    });
}

/// Draws the cells that the formula being edited reads, in the colors of
/// their references.
fn draw_reference_marks(
    cr: &gtk::cairo::Context,
    state: &State,
    page: usize,
    rect: &PageRect,
    scale: f64,
) {
    let here = state.reference_marks.iter();
    for mark in here.filter(|mark| mark.at.page == page) {
        let (at, (r, g, b)) = (mark.at, mark.color);
        let part = |color: u8| f64::from(color) / 255.0;
        let (r, g, b) = (part(r), part(g), part(b));
        cr.rectangle(
            rect.x + at.x0 * scale + 1.0,
            rect.y + at.y0 * scale + 1.0,
            (at.x1 - at.x0) * scale - 2.0,
            (at.y1 - at.y0) * scale - 2.0,
        );
        if mark.tint {
            cr.set_source_rgba(r, g, b, 0.22);
            cr.fill_preserve().ok();
        }
        cr.set_source_rgb(r, g, b);
        cr.set_line_width(2.0);
        cr.stroke().ok();
        for (x, y) in [(at.x0, at.y0), (at.x1, at.y1)] {
            if !mark.handles {
                break;
            }
            let (x, y) = (rect.x + x * scale, rect.y + y * scale);
            cr.arc(x, y, REFERENCE_HANDLE, 0.0, std::f64::consts::TAU);
            cr.set_source_rgb(1.0, 1.0, 1.0);
            cr.fill_preserve().ok();
            cr.set_source_rgb(r, g, b);
            cr.stroke().ok();
        }
    }
}

/// Turns what is drawn next, at the places of the lines of a page as they
/// are laid out, as those lines are.
fn turn_marks(cr: &gtk::cairo::Context, rect: &PageRect, scale: f64, turn: Option<Turn>) {
    let Some(turn) = turn else { return };
    let (right, down) = turn.on_page(0.0, 0.0);
    let right = rect.x + f64::from(right) * scale;
    let down = rect.y + f64::from(down) * scale;
    cr.translate(right, down);
    cr.rotate(turn.angle().into());
    cr.translate(-rect.x, -rect.y);
}

/// Where a dragged list item would go: a line in the accent color, with
/// a triangle pointing at it where the level of the item starts (PXV-11).
fn draw_list_drop(
    cr: &gtk::cairo::Context,
    state: &State,
    page: usize,
    rect: &PageRect,
    scale: f64,
) {
    let Some(mark) = state.list_drop.filter(|m| m.page == page) else {
        return;
    };
    let x = rect.x + mark.at.0 * scale;
    let y = (rect.y + mark.at.1 * scale).round();
    let right = rect.x + mark.right * scale;
    const SIZE: f64 = 6.0;
    cr.save().ok();
    turn_marks(cr, rect, scale, mark.turn);
    cr.set_source_rgb(0.21, 0.52, 0.89);
    cr.rectangle(x, y - 1.0, (right - x).max(0.0), 2.0);
    cr.fill().ok();
    cr.move_to(x - SIZE, y - SIZE);
    cr.line_to(x, y);
    cr.line_to(x - SIZE, y + SIZE);
    cr.close_path();
    cr.fill().ok();
    cr.restore().ok();
}

/// The pins of the objects that move with the text: a dot in the accent
/// color on a stem, over the start of the paragraph (B-124).
fn draw_pins(cr: &gtk::cairo::Context, state: &State, page: usize, rect: &PageRect, scale: f64) {
    cr.save().ok();
    cr.set_source_rgb(0.21, 0.52, 0.89);
    for pin in state.pins.iter().filter(|p| p.page == page) {
        let (x, y) = (rect.x + pin.at.0 * scale, rect.y + pin.at.1 * scale);
        cr.new_path();
        cr.arc(x, y, PIN_RADIUS, 0.0, std::f64::consts::TAU);
        cr.fill().ok();
        cr.rectangle(x - 1.0, y + 3.0, 2.0, 13.0);
        cr.fill().ok();
    }
    cr.restore().ok();
}

/// The marks of the threads of text boxes: a white circle with a border in
/// the accent color for a box in no thread, or a tablet of the color of the
/// thread with the place of the box in white (PXV-13).
fn draw_threads(cr: &gtk::cairo::Context, state: &State, page: usize, rect: &PageRect, scale: f64) {
    cr.save().ok();
    cr.select_font_face(
        "Sans",
        gtk::cairo::FontSlant::Normal,
        gtk::cairo::FontWeight::Bold,
    );
    cr.set_font_size(11.0);
    cr.set_line_width(1.5);
    for mark in state.threads.iter().filter(|m| m.page == page) {
        let (x, y) = (rect.x + mark.at.0 * scale, rect.y + mark.at.1 * scale);
        let c = mark.color;
        let part = |v: u8| f64::from(v) / 255.0;
        if let Some(corners) = mark.outline {
            cr.new_path();
            for (x, y) in corners {
                cr.line_to(rect.x + x * scale, rect.y + y * scale);
            }
            cr.close_path();
            cr.set_source_rgb(part(c.r), part(c.g), part(c.b));
            cr.stroke().ok();
        }
        let (quarter, right) = (std::f64::consts::FRAC_PI_2, mark.right());
        cr.new_path();
        cr.arc(x, y, THREAD_RADIUS, quarter, 3.0 * quarter);
        cr.arc(
            x + right - THREAD_RADIUS,
            y,
            THREAD_RADIUS,
            -quarter,
            quarter,
        );
        cr.close_path();
        match mark.number {
            Some(number) => {
                cr.set_source_rgb(part(c.r), part(c.g), part(c.b));
                cr.fill().ok();
                let arrow = if mark.selected { 9.0 } else { 0.0 };
                let x = x + (right - THREAD_RADIUS - arrow) / 2.0;
                let text = number.to_string();
                if let Ok(extents) = cr.text_extents(&text) {
                    cr.set_source_rgb(1.0, 1.0, 1.0);
                    cr.move_to(
                        x - extents.x_bearing() - extents.width() / 2.0,
                        y - extents.y_bearing() - extents.height() / 2.0,
                    );
                    cr.show_text(&text).ok();
                }
                if mark.selected {
                    let x = rect.x + mark.at.0 * scale + right - 8.0;
                    cr.new_path();
                    cr.move_to(x - 1.5, y - 3.0);
                    cr.line_to(x + 1.5, y);
                    cr.line_to(x - 1.5, y + 3.0);
                    cr.stroke().ok();
                }
            }
            None => {
                cr.set_source_rgb(1.0, 1.0, 1.0);
                cr.fill_preserve().ok();
                cr.set_source_rgb(part(c.r), part(c.g), part(c.b));
                cr.stroke().ok();
            }
        }
    }
    cr.restore().ok();
}

/// The badges of the objects with a link: an arrow in white on a circle of
/// the accent color, with a white edge (B-316).
fn draw_link_badges(
    cr: &gtk::cairo::Context,
    state: &State,
    page: usize,
    rect: &PageRect,
    scale: f64,
) {
    cr.save().ok();
    cr.set_line_width(1.6);
    for badge in state.link_badges.iter().filter(|b| b.page == page) {
        let x = rect.x + badge.corner.0 * scale + badge.inward.0;
        let y = rect.y + badge.corner.1 * scale + badge.inward.1;
        let circle = std::f64::consts::TAU;
        cr.new_path();
        cr.arc(x, y, LINK_RADIUS, 0.0, circle);
        cr.set_source_rgb(1.0, 1.0, 1.0);
        cr.fill().ok();
        cr.arc(x, y, LINK_RADIUS - 1.5, 0.0, circle);
        cr.set_source_rgb(0.21, 0.52, 0.89);
        cr.fill().ok();
        cr.set_source_rgb(1.0, 1.0, 1.0);
        cr.move_to(x - 3.0, y + 3.0);
        cr.line_to(x + 3.0, y - 3.0);
        cr.move_to(x - 1.6, y - 3.0);
        cr.line_to(x + 3.0, y - 3.0);
        cr.line_to(x + 3.0, y + 1.6);
        cr.stroke().ok();
    }
    cr.restore().ok();
}

/// The marks of the text that does not fit: a white square with a plus
/// sign on the bottom edge of the object, or below its handle (OBJ-12).
fn draw_clipped(cr: &gtk::cairo::Context, state: &State, page: usize, rect: &PageRect, scale: f64) {
    const HALF: f64 = 5.5;
    cr.save().ok();
    cr.set_line_width(1.0);
    for mark in state.clipped.iter().filter(|m| m.page == page) {
        // On the middle of a pixel, for lines with sharp edges.
        let down = if mark.below { 12.0 } else { 0.0 };
        let x = (rect.x + mark.at.0 * scale).floor() + 0.5;
        let y = (rect.y + mark.at.1 * scale + down).floor() + 0.5;
        cr.new_path();
        cr.rectangle(x - HALF, y - HALF, 2.0 * HALF, 2.0 * HALF);
        cr.set_source_rgb(1.0, 1.0, 1.0);
        cr.fill_preserve().ok();
        cr.set_source_rgb(0.18, 0.18, 0.18);
        cr.stroke().ok();
        cr.move_to(x - 3.0, y);
        cr.line_to(x + 3.0, y);
        cr.move_to(x, y - 3.0);
        cr.line_to(x, y + 3.0);
        cr.stroke().ok();
    }
    cr.restore().ok();
}

/// What a drag of objects tells, below and right of the pointer, as Pages
/// shows it (OBJ-23), in the rounded dark box of Adwaita tooltips.
fn draw_drag_label(
    cr: &gtk::cairo::Context,
    state: &State,
    page: usize,
    rect: &PageRect,
    scale: f64,
) {
    let Some(label) = state.drag_label.as_ref().filter(|l| l.page == page) else {
        return;
    };
    cr.save().ok();
    cr.select_font_face(
        "Sans",
        gtk::cairo::FontSlant::Normal,
        gtk::cairo::FontWeight::Normal,
    );
    cr.set_font_size(11.0);
    let (x, y) = (
        (rect.x + label.at.0 * scale + 14.0).round(),
        (rect.y + label.at.1 * scale + 18.0).round(),
    );
    const PAD_X: f64 = 10.0;
    const PAD_Y: f64 = 6.0;
    const RADIUS: f64 = 6.0;
    if let Ok(extents) = cr.text_extents(&label.text) {
        let (w, h) = (
            (extents.x_advance() + 2.0 * PAD_X).round(),
            (11.0 + 2.0 * PAD_Y).round(),
        );
        let quarter = std::f64::consts::FRAC_PI_2;
        cr.new_sub_path();
        cr.arc(x + w - RADIUS, y + RADIUS, RADIUS, -quarter, 0.0);
        cr.arc(x + w - RADIUS, y + h - RADIUS, RADIUS, 0.0, quarter);
        cr.arc(x + RADIUS, y + h - RADIUS, RADIUS, quarter, 2.0 * quarter);
        cr.arc(x + RADIUS, y + RADIUS, RADIUS, 2.0 * quarter, 3.0 * quarter);
        cr.close_path();
        cr.set_source_rgba(0.0, 0.0, 0.0, 0.8);
        cr.fill().ok();
        cr.set_source_rgb(1.0, 1.0, 1.0);
        cr.move_to(x + PAD_X, y + PAD_Y + 11.0 - 2.0);
        cr.show_text(&label.text).ok();
    }
    cr.restore().ok();
}

/// What an empty gallery shows on the page, as the mockup draws it: an
/// image, Drag images here and the button that adds them, which keeps its
/// size at every zoom.
fn draw_empty_galleries(
    cr: &gtk::cairo::Context,
    state: &State,
    area: &gtk::DrawingArea,
    page: usize,
    rect: &PageRect,
    scale: f64,
) {
    /// The image and the text, in points.
    const IMAGE: (f64, f64) = (34.0, 25.0);
    const TEXT: f64 = 9.0;
    const APART: f64 = 6.0;
    for empty in state.empty_galleries.iter().filter(|e| e.page == page) {
        cr.save().ok();
        cr.translate(
            rect.x + empty.center.0 * scale,
            rect.y + empty.center.1 * scale,
        );
        cr.rotate(-empty.angle);
        let (w, h) = (empty.size.0 * scale, empty.size.1 * scale);
        cr.rectangle(-w / 2.0, -h / 2.0, w, h);
        cr.clip();
        let layout = area.create_pango_layout(Some(&tr("Drag images here")));
        let font = area.pango_context().font_description();
        let mut font = font.unwrap_or_default();
        font.set_absolute_size(TEXT * scale * f64::from(gtk::pango::SCALE));
        layout.set_font_description(Some(&font));
        layout.set_alignment(gtk::pango::Alignment::Center);
        layout.set_width((w * f64::from(gtk::pango::SCALE)) as i32);
        layout.set_wrap(gtk::pango::WrapMode::WordChar);
        let text = f64::from(layout.pixel_size().1);
        let (iw, ih) = (IMAGE.0 * scale, IMAGE.1 * scale);
        let whole = ih + APART * scale + text;
        // A small frame has the button alone.
        if whole <= h && iw <= w {
            // A little above the middle, as in the mockup.
            let top = (h * 0.24).min((h - whole) / 2.0) - h / 2.0;
            cr.save().ok();
            cr.translate(-iw / 2.0, top);
            draw_landscape(cr, (iw, ih), 4.0 * scale);
            cr.restore().ok();
            let snapshot = gtk::Snapshot::new();
            snapshot.append_layout(&layout, &gdk::RGBA::new(0.35, 0.35, 0.35, 1.0));
            if let Some(node) = snapshot.to_node() {
                cr.save().ok();
                cr.translate(-w / 2.0, top + ih + APART * scale);
                node.draw(cr);
                cr.restore().ok();
            }
        }
        if empty.button {
            let r = crate::editing::GALLERY_BUTTON_RADIUS;
            let inset = crate::editing::GALLERY_BUTTON_INSET;
            let (x, y) = (w / 2.0 - inset.min(w / 2.0), h / 2.0 - inset.min(h / 2.0));
            cr.arc(x, y, r, 0.0, std::f64::consts::TAU);
            cr.set_source_rgb(0.21, 0.52, 0.89);
            cr.fill().ok();
            cr.set_source_rgb(1.0, 1.0, 1.0);
            cr.rectangle(x - 5.0, y - 1.0, 10.0, 2.0);
            cr.rectangle(x - 1.0, y - 5.0, 2.0, 10.0);
            cr.fill().ok();
        }
        cr.restore().ok();
    }
}

/// A small landscape with round corners, which stands for an image.
fn draw_landscape(cr: &gtk::cairo::Context, (w, h): (f64, f64), round: f64) {
    let quarter = std::f64::consts::FRAC_PI_2;
    for (x, y, from) in [
        (round, round, 2.0),
        (w - round, round, 3.0),
        (w - round, h - round, 0.0),
        (round, h - round, 1.0),
    ] {
        cr.arc(x, y, round, from * quarter, (from + 1.0) * quarter);
    }
    cr.close_path();
    cr.clip();
    cr.scale(w, h);
    cr.set_source_rgb(0.71, 0.84, 0.95);
    cr.paint().ok();
    cr.set_source_rgb(0.98, 0.88, 0.55);
    cr.save().ok();
    cr.translate(0.74, 0.3);
    cr.scale(0.1, 0.136);
    cr.arc(0.0, 0.0, 1.0, 0.0, std::f64::consts::TAU);
    cr.restore().ok();
    cr.fill().ok();
    for (y, (r, g, b)) in [(0.65, (0.45, 0.65, 0.5)), (0.85, (0.33, 0.55, 0.42))] {
        cr.move_to(0.0, y);
        cr.curve_to(0.3, y - 0.2, 0.55, y + 0.12, 1.0, y - 0.1);
        cr.line_to(1.0, 1.0);
        cr.line_to(0.0, 1.0);
        cr.close_path();
        cr.set_source_rgb(r, g, b);
        cr.fill().ok();
    }
}

/// An image whose mask is changed on the page: see `MaskMark`.
fn draw_masked(
    cr: &gtk::cairo::Context,
    state: &mut State,
    page: usize,
    rect: &PageRect,
    scale: f64,
) {
    let State { mask, painter, .. } = state;
    let (Some(mark), Some(painter)) = (mask.as_ref().filter(|m| m.page == page), painter) else {
        return;
    };
    let mask_path = |cr: &gtk::cairo::Context| trace(cr, &mark.outline, |p| p);
    cr.save().ok();
    cr.translate(rect.x, rect.y);
    cr.scale(scale, scale);
    // The picture, but where the mask shows it.
    cr.save().ok();
    cr.rectangle(0.0, 0.0, rect.width / scale, rect.height / scale);
    mask_path(cr);
    cr.set_fill_rule(gtk::cairo::FillRule::EvenOdd);
    cr.clip();
    cr.set_fill_rule(gtk::cairo::FillRule::Winding);
    cr.push_group();
    cr.translate(mark.at.0, mark.at.1);
    let painted = painter.paint(cr, &mark.picture);
    cr.pop_group_to_source().ok();
    cr.paint_with_alpha(mark.faint).ok();
    cr.restore().ok();
    if let Err(error) = painted {
        glib::g_warning!("desk", "cannot draw the picture under the mask: {error}");
    }
    let pixel = 1.0 / scale;
    cr.set_source_rgb(0.1, 0.1, 0.1);
    cr.set_line_width(1.2 * pixel);
    if mark.picture_held {
        for (x, y) in mark.corners {
            cr.line_to(x, y);
        }
        cr.close_path();
        cr.stroke().ok();
    }
    mask_path(cr);
    cr.set_dash(&[4.0 * pixel, 3.0 * pixel], 0.0);
    cr.stroke().ok();
    cr.set_dash(&[], 0.0);
    let half = 3.5 * pixel;
    for &(x, y) in &mark.handles {
        cr.rectangle(x - half, y - half, 2.0 * half, 2.0 * half);
    }
    cr.fill().ok();
    cr.restore().ok();
}

/// Adds an outline to the path of a context, with its points placed by
/// `at`.
fn trace(
    cr: &gtk::cairo::Context,
    outline: &[desk_model::PathSegment],
    at: impl Fn((f64, f64)) -> (f64, f64),
) {
    use desk_model::PathSegment;
    for segment in outline {
        match segment.moved(|x, y| at((x, y))) {
            PathSegment::Move(x, y) => cr.move_to(x, y),
            PathSegment::Line(x, y) => cr.line_to(x, y),
            PathSegment::Curve(ax, ay, bx, by, x, y) => cr.curve_to(ax, ay, bx, by, x, y),
            PathSegment::Close => cr.close_path(),
        }
    }
}

/// The selected objects, with their outline in the accent color and
/// white handles, or grey crosses when they are locked, as Pages draws
/// them; and the guides, in yellow unless the preferences say otherwise.
fn draw_objects(cr: &gtk::cairo::Context, state: &State, page: usize, rect: &PageRect, scale: f64) {
    let at = |(x, y): (f64, f64)| (rect.x + x * scale, rect.y + y * scale);
    cr.save().ok();
    cr.set_line_width(1.0);
    let rgba = |c: desk_model::Rgba| {
        let part = |v: u8| f64::from(v) / 255.0;
        (part(c.r), part(c.g), part(c.b), part(c.a))
    };
    let (r, g, b, a) = rgba(state.guide_color);
    cr.set_source_rgba(r, g, b, a);
    for guide in state.guides.iter().filter(|g| g.page == page) {
        let (x0, y0) = at(guide.from);
        let (x1, y1) = at(guide.to);
        let (x0, y0) = (x0.round() + 0.5, y0.round() + 0.5);
        let (x1, y1) = (x1.round() + 0.5, y1.round() + 0.5);
        cr.move_to(x0, y0);
        cr.line_to(x1, y1);
        match guide.look {
            GuideLook::Alignment => {}
            GuideLook::Measure => {
                let down = guide.from.0 == guide.to.0;
                // A point beside an end: `inside` along the line, `side`
                // across it.
                let beside = |(x, y): (f64, f64), inside: f64, side: f64| {
                    if down {
                        (x + side, y + inside)
                    } else {
                        (x + inside, y + side)
                    }
                };
                let (long, wide) = MEASURE_ARROW;
                for (end, inside) in [((x0, y0), long), ((x1, y1), -long)] {
                    let line = [
                        beside(end, 0.0, -MEASURE_END),
                        beside(end, 0.0, MEASURE_END),
                    ];
                    let arrow = [beside(end, inside, -wide), end, beside(end, inside, wide)];
                    for points in [&line[..], &arrow[..]] {
                        for (i, (x, y)) in points.iter().enumerate() {
                            if i == 0 {
                                cr.move_to(*x, *y);
                            } else {
                                cr.line_to(*x, *y);
                            }
                        }
                    }
                }
            }
            GuideLook::Diagonal => cr.set_dash(&[1.0, 3.0], 0.0),
        }
        cr.stroke().ok();
        cr.set_dash(&[], 0.0);
    }
    // The outlines of the layout view, in grey (INT-09).
    cr.set_source_rgb(0.7, 0.7, 0.7);
    for outline in state.outlines.iter().filter(|o| o.page == page) {
        let (x, y, w, h) = outline.rect;
        let (x0, y0) = at((x, y));
        let (x1, y1) = at((x + w, y + h));
        cr.rectangle(
            x0.round() + 0.5,
            y0.round() + 0.5,
            (x1 - x0).round(),
            (y1 - y0).round(),
        );
    }
    cr.stroke().ok();
    // The fixed guides of the page, across the whole of it (OBJ-28).
    let own = state.fixed_guides.iter().map(|g| (g, false));
    let template = state.template_guides.iter().map(|g| (g, true));
    let dragged = state.dragged_guide.iter().map(|(g, of)| (g, *of));
    let guides = template.chain(own).chain(dragged);
    for (guide, of_template) in guides.filter(|(g, _)| g.is_on(page)) {
        let (r, g, b, a) = rgba(if of_template {
            state.template_guide_color
        } else {
            state.guide_color
        });
        cr.set_source_rgba(r, g, b, a);
        let at = guide.at.to_pt() * scale;
        if guide.vertical {
            let x = (rect.x + at).round() + 0.5;
            cr.move_to(x, rect.y);
            cr.line_to(x, rect.y + rect.height);
        } else {
            let y = (rect.y + at).round() + 0.5;
            cr.move_to(rect.x, y);
            cr.line_to(rect.x + rect.width, y);
        }
        cr.stroke().ok();
    }
    if let Some(marquee) = state.marquee.filter(|m| m.page == page) {
        let (x0, y0) = at(marquee.from);
        let (x1, y1) = at(marquee.to);
        let (x, y) = (x0.min(x1).round() + 0.5, y0.min(y1).round() + 0.5);
        let (w, h) = ((x1 - x0).abs().round(), (y1 - y0).abs().round());
        cr.rectangle(x, y, w, h);
        cr.set_source_rgba(0.21, 0.52, 0.89, 0.15);
        cr.fill_preserve().ok();
        let (rows, columns) = marquee.cells;
        for row in 1..rows {
            let y = (y + h * f64::from(row) / f64::from(rows)).floor() + 0.5;
            cr.move_to(x, y);
            cr.line_to(x + w, y);
        }
        for column in 1..columns {
            let x = (x + w * f64::from(column) / f64::from(columns)).floor() + 0.5;
            cr.move_to(x, y);
            cr.line_to(x, y + h);
        }
        cr.set_source_rgb(0.21, 0.52, 0.89);
        cr.stroke().ok();
    }
    for mark in state.objects.iter().filter(|m| m.page == page && !m.points) {
        if mark.holder {
            cr.set_source_rgb(0.6, 0.6, 0.62);
        } else {
            cr.set_source_rgb(0.21, 0.52, 0.89);
        }
        for (i, &point) in mark.outline.iter().enumerate() {
            let (x, y) = at(point);
            if i == 0 {
                cr.move_to(x, y);
            } else {
                cr.line_to(x, y);
            }
        }
        if mark.closed {
            cr.close_path();
        }
        if mark.in_line {
            cr.set_source_rgba(0.21, 0.52, 0.89, 0.3);
            cr.fill().ok();
        }
        cr.stroke().ok();
        const HALF: f64 = 3.5;
        for &point in &mark.handles {
            let (x, y) = at(point);
            let (x, y) = (x.round() + 0.5, y.round() + 0.5);
            if mark.locked {
                cr.set_source_rgb(0.45, 0.45, 0.45);
                cr.move_to(x - HALF, y - HALF);
                cr.line_to(x + HALF, y + HALF);
                cr.move_to(x + HALF, y - HALF);
                cr.line_to(x - HALF, y + HALF);
                cr.stroke().ok();
            } else {
                if mark.round {
                    cr.new_sub_path();
                    cr.arc(x, y, HALF, 0.0, std::f64::consts::TAU);
                } else {
                    cr.rectangle(x - HALF, y - HALF, 2.0 * HALF, 2.0 * HALF);
                }
                if mark.master {
                    cr.set_source_rgb(0.21, 0.52, 0.89);
                } else {
                    cr.set_source_rgb(1.0, 1.0, 1.0);
                }
                cr.fill_preserve().ok();
                cr.set_source_rgb(0.21, 0.52, 0.89);
                cr.stroke().ok();
            }
        }
    }
    // The arrows of a selected gallery, a dark disc with a chevron each,
    // and its dots (W111).
    for mark in state.objects.iter().filter(|m| m.page == page) {
        for &(point, forward) in &mark.arrows {
            let (x, y) = at(point);
            let r = crate::editing::GALLERY_BUTTON_RADIUS;
            cr.new_sub_path();
            cr.arc(x, y, r, 0.0, std::f64::consts::TAU);
            cr.set_source_rgba(0.1, 0.1, 0.1, 0.8);
            cr.fill().ok();
            let d = if forward { 1.0 } else { -1.0 };
            cr.move_to(x - d * r * 0.2, y - r * 0.45);
            cr.line_to(x + d * r * 0.3, y);
            cr.line_to(x - d * r * 0.2, y + r * 0.45);
            cr.set_source_rgb(1.0, 1.0, 1.0);
            cr.set_line_width(2.0);
            cr.stroke().ok();
            cr.set_line_width(1.0);
        }
        for &(point, shown) in &mark.dots {
            let (x, y) = at(point);
            cr.new_sub_path();
            cr.arc(x, y, 2.4, 0.0, std::f64::consts::TAU);
            cr.set_source_rgba(0.2, 0.2, 0.2, if shown { 0.85 } else { 0.3 });
            cr.fill().ok();
        }
    }
    // The round button of a selected movie or sound.
    for mark in state.objects.iter().filter(|m| m.page == page) {
        if let Some(button) = &mark.button {
            draw_media_button(cr, button, at(button.at), scale);
        }
    }
    // The handle of a selected 3D object: a white disc with an orbit
    // around a dot, which turns the model as it is dragged (W116).
    for mark in state.objects.iter().filter(|m| m.page == page) {
        let Some(point) = mark.turn else { continue };
        let (x, y) = at(point);
        let r = crate::editing::MODEL_HANDLE_RADIUS;
        cr.new_sub_path();
        cr.arc(x, y, r, 0.0, std::f64::consts::TAU);
        cr.set_source_rgba(1.0, 1.0, 1.0, 0.9);
        cr.fill_preserve().ok();
        cr.set_source_rgba(0.0, 0.0, 0.0, 0.25);
        cr.set_line_width(1.0);
        cr.stroke().ok();
        cr.set_source_rgb(0.21, 0.52, 0.89);
        cr.set_line_width(1.5);
        for (sx, sy) in [(0.62, 0.28), (0.28, 0.62)] {
            cr.save().ok();
            cr.translate(x, y);
            cr.scale(r * sx, r * sy);
            cr.new_sub_path();
            cr.arc(0.0, 0.0, 1.0, 0.0, std::f64::consts::TAU);
            cr.restore().ok();
            cr.stroke().ok();
        }
        cr.new_sub_path();
        cr.arc(x, y, 1.8, 0.0, std::f64::consts::TAU);
        cr.fill().ok();
        cr.set_line_width(1.0);
    }
    // The controls of a selected shape: green discs ringed in white, as
    // Pages shows them (OBJ-11).
    for mark in state.objects.iter().filter(|m| m.page == page) {
        for &point in &mark.controls {
            let (x, y) = at(point);
            cr.new_sub_path();
            cr.arc(
                x,
                y,
                crate::editing::CONTROL_RADIUS,
                0.0,
                std::f64::consts::TAU,
            );
            cr.set_source_rgb(0.18, 0.76, 0.49);
            cr.fill_preserve().ok();
            cr.set_source_rgb(1.0, 1.0, 1.0);
            cr.stroke().ok();
        }
    }
    for mark in state.paths.iter().filter(|m| m.page == page) {
        cr.set_source_rgb(0.21, 0.52, 0.89);
        cr.set_line_width(1.4);
        if let Some((color, width)) = mark.ink {
            cr.set_source_rgba(
                f64::from(color.r) / 255.0,
                f64::from(color.g) / 255.0,
                f64::from(color.b) / 255.0,
                f64::from(color.a) / 255.0,
            );
            cr.set_line_width((width * scale).max(1.0));
            cr.set_line_cap(gtk::cairo::LineCap::Round);
            cr.set_line_join(gtk::cairo::LineJoin::Round);
        }
        trace(cr, &mark.outline, at);
        cr.stroke().ok();
        cr.set_line_width(1.0);
        cr.set_line_cap(gtk::cairo::LineCap::Butt);
        cr.set_line_join(gtk::cairo::LineJoin::Miter);
        cr.set_source_rgb(0.21, 0.52, 0.89);
        const TAU: f64 = std::f64::consts::TAU;
        const BLUE: (f64, f64, f64) = (0.21, 0.52, 0.89);
        let filled = |fill: (f64, f64, f64), border: (f64, f64, f64)| {
            cr.set_source_rgb(fill.0, fill.1, fill.2);
            cr.fill_preserve().ok();
            cr.set_source_rgb(border.0, border.1, border.2);
            cr.stroke().ok();
        };
        for &(from, to) in &mark.handles {
            let (x0, y0) = at(from);
            let (x1, y1) = at(to);
            cr.move_to(x0, y0);
            cr.line_to(x1, y1);
            cr.stroke().ok();
            cr.arc(x1, y1, 3.0, 0.0, TAU);
            filled((1.0, 1.0, 1.0), BLUE);
        }
        // The small points in the middle of the lines.
        for &middle in &mark.middles {
            let (x, y) = at(middle);
            cr.arc(x, y, 2.4, 0.0, TAU);
            cr.fill().ok();
        }
        // The points: squares, and circles on a curve; the selected ones
        // in red.
        for point in &mark.points {
            let (x, y) = at(point.at);
            if point.curve {
                cr.arc(x, y, 4.5, 0.0, TAU);
            } else {
                cr.rectangle(x - 4.0, y - 4.0, 8.0, 8.0);
            }
            if point.selected {
                filled((0.88, 0.11, 0.14), (0.65, 0.05, 0.1));
            } else {
                filled((1.0, 1.0, 1.0), BLUE);
            }
        }
    }
    cr.restore().ok();
}

/// The dashed lines under misspelled words, in red, and mistakes, in
/// green, as Pages draws them.
fn draw_squiggles(
    cr: &gtk::cairo::Context,
    state: &State,
    page: usize,
    rect: &PageRect,
    scale: f64,
) {
    for proofreading in [false, true] {
        let mut lines = state
            .squiggles
            .iter()
            .filter(|s| s.span.page == page && s.proofreading == proofreading)
            .peekable();
        if lines.peek().is_none() {
            continue;
        }
        if proofreading {
            cr.set_source_rgb(0.18, 0.62, 0.25);
        } else {
            cr.set_source_rgb(0.86, 0.12, 0.12);
        }
        cr.set_line_width(1.5);
        cr.set_dash(&[2.0, 2.0], 0.0);
        for line in lines {
            on_span(cr, rect, scale, &line.span, |at| {
                // A little above the bottom of the line, under the descenders.
                let y = (rect.y + at.y1 * scale - 1.5).round() + 0.25;
                cr.move_to(rect.x + at.x0 * scale, y);
                cr.line_to(rect.x + at.x1 * scale, y);
            });
        }
        cr.stroke().ok();
        cr.set_dash(&[], 0.0);
    }
}

/// The mark of a comment, in the colour of its author: a square beside
/// what it is on, or, on a cell, a triangle at its top right corner
/// (REV-08, NS-1188).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CommentFlag {
    /// Where it is.
    pub at: SpanRect,
    /// Whether it is the triangle of a cell.
    pub corner: bool,
    /// The colour of the author.
    pub color: desk_model::AuthorColor,
}

/// The text under comments on a page, in the colour of the author of
/// each, which multiplies with the page so that the text stays as dark as
/// it is, as a highlighter marks paper, and the mark of each comment in
/// the margin, in that colour (W149, W150).
fn draw_comments(
    cr: &gtk::cairo::Context,
    state: &State,
    page: usize,
    rect: &PageRect,
    scale: f64,
) {
    let rgb = |c: desk_model::Rgba| {
        (
            f64::from(c.r) / 255.0,
            f64::from(c.g) / 255.0,
            f64::from(c.b) / 255.0,
        )
    };
    cr.save().ok();
    cr.set_operator(gtk::cairo::Operator::Multiply);
    // One path for each colour, so that marks of an author that overlap
    // are tinted once; marks of two authors that overlap blend.
    for color in desk_model::AuthorColor::ALL {
        let mut any = false;
        for (span, _) in state
            .comment_marks
            .iter()
            .filter(|(s, c)| s.page == page && *c == color)
        {
            span_path(cr, rect, scale, span);
            any = true;
        }
        if any {
            let (r, g, b) = rgb(color.highlight());
            cr.set_source_rgb(r, g, b);
            cr.fill().ok();
        }
    }
    cr.restore().ok();
    // The squares and the triangles, with an edge that shows on white.
    cr.set_line_width(1.0);
    for CommentFlag { at, corner, color } in &state.comment_flags {
        if at.page != page {
            continue;
        }
        let (x, y) = (
            (rect.x + at.x0 * scale).round() + 0.5,
            (rect.y + at.y0 * scale).round() + 0.5,
        );
        let (w, h) = (
            ((at.x1 - at.x0) * scale).round(),
            ((at.y1 - at.y0) * scale).round(),
        );
        if *corner {
            cr.move_to(x, y);
            cr.line_to(x + w, y);
            cr.line_to(x + w, y + h);
            cr.close_path();
        } else {
            cr.rectangle(x, y, w, h);
        }
        let (r, g, b) = rgb(color.highlight());
        cr.set_source_rgb(r, g, b);
        cr.fill_preserve().ok();
        let (r, g, b) = rgb(color.ink());
        cr.set_source_rgb(r, g, b);
        cr.stroke().ok();
    }
}

/// A bar in the left margin of a page beside a line with tracked
/// changes (REV-04).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ChangeBar {
    /// The page.
    pub page: usize,
    /// Where it is across the page, in points from its left edge.
    pub x: f64,
    /// The top of the line, in points from the top of the page.
    pub y0: f64,
    /// The bottom of the line.
    pub y1: f64,
    /// Whether the changes of the line only change its formatting, which
    /// makes it lighter.
    pub format_only: bool,
}

/// The change bars of a page, in the grey of the marks of the margin.
fn draw_change_bars(
    cr: &gtk::cairo::Context,
    state: &State,
    page: usize,
    rect: &PageRect,
    scale: f64,
) {
    cr.set_line_width((2.0 * scale).max(1.0));
    for bar in state.change_bars.iter().filter(|b| b.page == page) {
        let alpha = if bar.format_only { 0.3 } else { 0.7 };
        cr.set_source_rgba(0.4, 0.4, 0.4, alpha);
        let x = rect.x + bar.x * scale;
        cr.move_to(x, rect.y + bar.y0 * scale);
        cr.line_to(x, rect.y + bar.y1 * scale);
        cr.stroke().ok();
    }
}

/// A mark of a tracked change: where it is, what the change did and the
/// colour of its author, none for a cell that several authors changed
/// (W148, REV-05).
pub type ChangeMark = (
    SpanRect,
    desk_model::ChangeKind,
    Option<desk_model::AuthorColor>,
);

/// The gray of the mark of a cell that several authors changed (REV-05).
const SEVERAL_AUTHORS: desk_model::Rgba = desk_model::Rgba::rgb(119, 118, 123);

/// The text of tracked changes on a page, in the colour of each author:
/// a line under text added, through text deleted, a dashed line under
/// text whose formatting changed (W148, REV-04), a dashed frame around
/// an object moved or resized (REV-01), and a triangle in the top right
/// corner of a cell changed, gray when several authors changed it
/// (REV-05).
fn draw_changes(cr: &gtk::cairo::Context, state: &State, page: usize, rect: &PageRect, scale: f64) {
    cr.set_line_width((1.5 * scale).max(1.0));
    for (span, kind, color) in state.change_marks.iter().filter(|(s, _, _)| s.page == page) {
        let ink = color.map_or(SEVERAL_AUTHORS, desk_model::AuthorColor::ink);
        cr.set_source_rgb(
            f64::from(ink.r) / 255.0,
            f64::from(ink.g) / 255.0,
            f64::from(ink.b) / 255.0,
        );
        on_span(cr, rect, scale, span, |at| {
            draw_change(cr, at, *kind, rect, scale)
        });
    }
}

/// The mark of a tracked change over what it changed.
fn draw_change(
    cr: &gtk::cairo::Context,
    span: &SpanRect,
    kind: desk_model::ChangeKind,
    rect: &PageRect,
    scale: f64,
) {
    if kind == desk_model::ChangeKind::Cell {
        // A cell changed: a triangle in its top right corner, as
        // Pages '09 marked it.
        let side = (span.x1 - span.x0).min(span.y1 - span.y0).min(8.0);
        let (x, y) = (rect.x + span.x1 * scale, rect.y + span.y0 * scale);
        cr.move_to(x - side * scale, y);
        cr.line_to(x, y);
        cr.line_to(x, y + side * scale);
        cr.close_path();
        cr.fill().ok();
        return;
    }
    if kind == desk_model::ChangeKind::Placement {
        // An object moved or resized: a dashed frame around it.
        let dash = (3.0 * scale).max(2.0);
        cr.set_dash(&[dash, dash], 0.0);
        let pad = 2.0;
        cr.rectangle(
            rect.x + (span.x0 - pad) * scale,
            rect.y + (span.y0 - pad) * scale,
            (span.x1 - span.x0 + 2.0 * pad) * scale,
            (span.y1 - span.y0 + 2.0 * pad) * scale,
        );
        cr.stroke().ok();
        cr.set_dash(&[], 0.0);
        return;
    }
    let y = match kind {
        desk_model::ChangeKind::Insertion | desk_model::ChangeKind::Format => {
            span.y1 - (span.y1 - span.y0) * 0.12
        }
        // Framed or marked in the corner of the cell above.
        desk_model::ChangeKind::Placement | desk_model::ChangeKind::Cell => return,
        desk_model::ChangeKind::Deletion => (span.y0 + span.y1) / 2.0,
    };
    let y = rect.y + y * scale;
    if kind == desk_model::ChangeKind::Format {
        let dash = (3.0 * scale).max(2.0);
        cr.set_dash(&[dash, dash], 0.0);
    }
    cr.move_to(rect.x + span.x0 * scale, y);
    cr.line_to(rect.x + span.x1 * scale, y);
    cr.stroke().ok();
    cr.set_dash(&[], 0.0);
}

/// The marks of the invisible characters of a page, in the blue of Pages.
fn draw_invisibles(
    cr: &gtk::cairo::Context,
    state: &State,
    page: usize,
    rect: &PageRect,
    scale: f64,
) {
    let mut marks = state
        .invisibles
        .iter()
        .filter(|m| m.page == page)
        .peekable();
    if marks.peek().is_none() {
        return;
    }
    let color = state.invisibles_color;
    cr.set_source_rgba(
        f64::from(color.r) / 255.0,
        f64::from(color.g) / 255.0,
        f64::from(color.b) / 255.0,
        f64::from(color.a) / 255.0,
    );
    cr.select_font_face(
        "Sans",
        gtk::cairo::FontSlant::Normal,
        gtk::cairo::FontWeight::Normal,
    );
    for mark in marks {
        cr.save().ok();
        turn_marks(cr, rect, scale, mark.turn);
        draw_invisible(cr, mark, rect, scale);
        cr.restore().ok();
    }
}

/// The mark of an invisible character.
fn draw_invisible(cr: &gtk::cairo::Context, mark: &InvisibleMark, rect: &PageRect, scale: f64) {
    let size = (mark.ascent * 0.7 * scale).max(4.0);
    let Some(text) = mark.kind.mark() else {
        draw_break(
            cr,
            mark.kind,
            rect.x + mark.x0 * scale + 1.0,
            rect.y + mark.baseline * scale,
            size,
        );
        return;
    };
    cr.set_font_size(size);
    let Ok(extents) = cr.text_extents(text) else {
        return;
    };
    let x = match mark.kind {
        Invisible::Paragraph | Invisible::LineBreak => mark.x0 * scale + 1.0,
        _ => (mark.x0 + mark.x1) / 2.0 * scale - extents.x_advance() / 2.0,
    };
    cr.move_to(rect.x + x, rect.y + mark.baseline * scale);
    cr.show_text(text).ok();
}

/// The mark of a break, as the table of invisibles of Pages draws it: a
/// sheet with a folded corner for a page, a frame split in two for a
/// column, a frame with a band above for a layout, and a sheet with a
/// bar and lines for a section. It stands on the baseline at `x`, `size`
/// high.
fn draw_break(cr: &gtk::cairo::Context, kind: Invisible, x: f64, baseline: f64, size: f64) {
    let (h, w) = (size, size * 0.75);
    let (left, top) = (x, baseline - h);
    cr.set_line_width((size / 10.0).max(1.0));
    let line = |x0: f64, y0: f64, x1: f64, y1: f64| {
        cr.move_to(left + x0, top + y0);
        cr.line_to(left + x1, top + y1);
    };
    match kind {
        Invisible::PageBreak => {
            let fold = w * 0.35;
            cr.move_to(left, top);
            cr.line_to(left + w - fold, top);
            cr.line_to(left + w, top + fold);
            cr.line_to(left + w, top + h);
            cr.line_to(left, top + h);
            cr.close_path();
            line(w - fold, 0.0, w - fold, fold);
            cr.line_to(left + w, top + fold);
        }
        Invisible::ColumnBreak => {
            cr.rectangle(left, top, w, h);
            line(w / 2.0, 0.0, w / 2.0, h);
        }
        Invisible::LayoutBreak => {
            cr.rectangle(left, top, w, h);
            line(0.0, h * 0.25, w, h * 0.25);
            line(w / 2.0, h * 0.25, w / 2.0, h);
        }
        Invisible::SectionBreak => {
            cr.rectangle(left, top, w, h);
            cr.stroke().ok();
            cr.rectangle(left, top, w * 0.3, h);
            cr.fill().ok();
            line(w * 0.5, h * 0.35, w * 0.8, h * 0.35);
            line(w * 0.5, h * 0.55, w * 0.8, h * 0.55);
        }
        _ => {}
    }
    cr.stroke().ok();
}

/// Where the pages shown go in an area with `room` to fill, by index: as
/// `geometry::place_pages` places them, the page shown alone in the
/// middle, or the one page of Screen View in its top left corner.
fn place(
    sizes: &[(f64, f64)],
    state: &State,
    room: (f64, f64),
) -> (Vec<(usize, PageRect)>, f64, f64) {
    if let Some(page) = state.alone {
        let Some(&size) = sizes.get(page) else {
            return (Vec::new(), 0.0, 0.0);
        };
        let (rect, width, height) = if state.edgeless {
            let room_of = state.comment_room.iter().find(|(on, _)| *on == page);
            let (w, h) = room_of.map_or((0.0, 0.0), |(_, room)| *room);
            geometry::place_sheet((size.0.max(w), size.1.max(h)), state.zoom, room)
        } else {
            geometry::place_alone(size, state.zoom, room)
        };
        return (vec![(page, rect)], width, height);
    }
    if state.screen {
        let scale = state.zoom * PIXELS_PER_POINT;
        let rects: Vec<PageRect> = sizes
            .iter()
            .map(|&(w, h)| PageRect {
                x: 0.0,
                y: 0.0,
                width: w * scale,
                height: h * scale,
            })
            .collect();
        let width = rects.iter().map(|r| r.width).fold(0.0, f64::max);
        let height = rects.iter().map(|r| r.height).fold(0.0, f64::max);
        return (rects.into_iter().enumerate().collect(), width, height);
    }
    let (rects, width, height) =
        geometry::place_pages(sizes, state.zoom, room.0, state.columns, state.book);
    (rects.into_iter().enumerate().collect(), width, height)
}

/// The shadow and white sheet of a page.
fn draw_page_frame(cr: &gtk::cairo::Context, rect: &PageRect, dark: bool) {
    let shadow = if dark { 0.5 } else { 0.18 };
    for (spread, alpha) in [(3.0, shadow * 0.35), (1.5, shadow * 0.6), (0.5, shadow)] {
        cr.set_source_rgba(0.0, 0.0, 0.0, alpha);
        cr.rectangle(
            rect.x - spread,
            rect.y - spread + 1.0,
            rect.width + 2.0 * spread,
            rect.height + 2.0 * spread,
        );
        cr.fill().ok();
    }
    cr.set_source_rgb(1.0, 1.0, 1.0);
    cr.rectangle(rect.x, rect.y, rect.width, rect.height);
    cr.fill().ok();
}

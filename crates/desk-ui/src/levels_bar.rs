// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The levels of Adjust Image (OBJ-07): the histogram of the three colors
//! of a picture, and under it the markers of the black, of the middle and
//! of the white, which the pointer drags and the arrow keys move.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use desk_model::{Adjustments, Histogram};
use gtk::gdk;
use gtk::prelude::*;

use crate::formatting::labelled;
use crate::i18n::tr;

/// The space at each side of the bar, so that a marker at an end shows
/// whole, and the size of a marker, in pixels.
const SIDE: f64 = 8.0;
const MARKER: i32 = 16;
/// How far from the bottom of the bar a press still takes a marker.
const REACH: i32 = 26;

/// The red, the green and the blue of the histogram.
const COLORS: [(f64, f64, f64); 3] = [(0.88, 0.11, 0.14), (0.20, 0.82, 0.48), (0.21, 0.52, 0.89)];

/// A marker of the levels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Marker {
    Black,
    Middle,
    White,
}

const MARKERS: [Marker; 3] = [Marker::Black, Marker::Middle, Marker::White];

impl Marker {
    /// Where it is, from 0 to 255.
    fn place(self, a: &Adjustments) -> f64 {
        let (black, white) = (f64::from(a.black), f64::from(a.white));
        match self {
            Self::Black => black,
            Self::White => white,
            Self::Middle => black + (white - black) * f64::from(a.middle) / 100.0,
        }
    }

    /// Moves it to a place from 0 to 255: the black stays under the white,
    /// and the middle between them, where it goes along with them.
    pub fn put(self, a: &mut Adjustments, at: f64) {
        let level = |v: f64| v.round().clamp(0.0, 255.0) as u8;
        match self {
            Self::Black => a.black = level(at).min(a.white.saturating_sub(1)),
            Self::White => a.white = level(at).max(a.black.saturating_add(1)),
            Self::Middle => {
                let (black, white) = (f64::from(a.black), f64::from(a.white));
                let part = (at - black) / (white - black).max(1.0) * 100.0;
                a.middle = part.round().clamp(1.0, 99.0) as u8;
            }
        }
    }

    /// Its value, what it goes from and to, for the keyboard and a screen
    /// reader.
    fn value(self, a: &Adjustments) -> (f64, f64, f64) {
        match self {
            Self::Black => (f64::from(a.black), 0.0, 254.0),
            Self::Middle => (f64::from(a.middle), 1.0, 99.0),
            Self::White => (f64::from(a.white), 1.0, 255.0),
        }
    }

    /// Moves it by steps of its value.
    fn step(self, a: &mut Adjustments, by: f64) {
        let (value, least, most) = self.value(a);
        let to = (value + by).clamp(least, most);
        match self {
            Self::Middle => a.middle = to as u8,
            Self::Black | Self::White => self.put(a, to),
        }
    }

    fn name(self) -> String {
        match self {
            Self::Black => tr("Black Point"),
            Self::Middle => tr("Middle Point"),
            Self::White => tr("White Point"),
        }
    }

    fn color(self) -> f64 {
        match self {
            Self::Black => 0.1,
            Self::Middle => 0.5,
            Self::White => 0.95,
        }
    }
}

/// Where a level from 0 to 255 is on a bar `width` wide.
fn x_of(level: f64, width: f64) -> f64 {
    SIDE + level / 255.0 * (width - 2.0 * SIDE).max(0.0)
}

/// The level at `x` of a bar `width` wide.
fn level_at(x: f64, width: f64) -> f64 {
    ((x - SIDE) / (width - 2.0 * SIDE).max(1.0)).clamp(0.0, 1.0) * 255.0
}

/// Draws how many pixels have each value of red, green and blue.
fn draw_histogram(cr: &gtk::cairo::Context, width: f64, height: f64, histogram: &Histogram) {
    // The mean of the values around, as the counts of a picture with few
    // colors are comb-like.
    let smooth = |counts: &[u32; 256]| -> Vec<f64> {
        (0..counts.len())
            .map(|v| {
                let around = &counts[v.saturating_sub(2)..(v + 3).min(counts.len())];
                let sum: f64 = around.iter().map(|&n| f64::from(n)).sum();
                // The square root, so that a peak does not flatten the
                // rest.
                (sum / around.len() as f64).sqrt()
            })
            .collect()
    };
    let curves = histogram.rgb.each_ref().map(smooth);
    let tall = curves.iter().flatten().copied().fold(1e-9, f64::max);
    for (curve, (r, g, b)) in curves.iter().zip(COLORS) {
        cr.set_source_rgba(r, g, b, 0.45);
        cr.move_to(x_of(0.0, width), height);
        for (v, n) in curve.iter().enumerate() {
            cr.line_to(x_of(v as f64, width), height - n / tall * (height - 10.0));
        }
        cr.line_to(x_of(255.0, width), height);
        cr.close_path();
        let _ = cr.fill();
    }
}

fn draw_marker(cr: &gtk::cairo::Context, color: f64) {
    let size = f64::from(MARKER);
    cr.move_to(size / 2.0, 1.0);
    cr.line_to(size - 1.5, size - 2.0);
    cr.line_to(1.5, size - 2.0);
    cr.close_path();
    cr.set_source_rgb(color, color, color);
    let _ = cr.fill_preserve();
    cr.set_source_rgb(0.4, 0.4, 0.42);
    cr.set_line_width(1.0);
    let _ = cr.stroke();
}

/// What a move of a marker calls, with the adjustments it makes.
type Moved = Box<dyn Fn(Marker, Adjustments)>;

/// The histogram and its markers.
pub struct LevelsBar {
    root: gtk::Overlay,
    markers: [gtk::DrawingArea; 3],
    shown: Cell<Adjustments>,
    dragged: Cell<Option<Marker>>,
    moved: RefCell<Option<Moved>>,
}

impl LevelsBar {
    pub fn new(histogram: Option<Histogram>) -> Rc<Self> {
        let graph = gtk::DrawingArea::builder()
            .content_height(110)
            .hexpand(true)
            .accessible_role(gtk::AccessibleRole::Img)
            .css_classes(["desk-histogram"])
            .build();
        labelled(&graph, &tr("Histogram of the colors of the picture"));
        graph.set_draw_func(move |_, cr, width, height| {
            if let Some(histogram) = &histogram {
                draw_histogram(cr, f64::from(width), f64::from(height), histogram);
            }
        });
        let line = gtk::Separator::builder()
            .valign(gtk::Align::Start)
            .margin_top(3)
            .build();
        let track = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .height_request(MARKER)
            .build();
        track.append(&line);
        let content = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .spacing(2)
            .build();
        content.append(&graph);
        content.append(&track);
        let root = gtk::Overlay::builder().child(&content).build();
        let markers = MARKERS.map(|marker| {
            let area = gtk::DrawingArea::builder()
                .content_width(MARKER)
                .content_height(MARKER)
                .focusable(true)
                .accessible_role(gtk::AccessibleRole::Slider)
                .tooltip_text(marker.name())
                .css_classes(["desk-level"])
                .build();
            labelled(&area, &marker.name());
            area.set_draw_func(move |_, cr, _, _| draw_marker(cr, marker.color()));
            root.add_overlay(&area);
            area
        });
        let this = Rc::new(Self {
            root,
            markers,
            shown: Cell::default(),
            dragged: Cell::new(None),
            moved: RefCell::new(None),
        });
        let weak = Rc::downgrade(&this);
        this.root.connect_get_child_position(move |root, child| {
            let this = weak.upgrade()?;
            let at = this.markers.iter().position(|m| m == child)?;
            let x = x_of(
                MARKERS[at].place(&this.shown.get()),
                f64::from(root.width()),
            );
            Some(gdk::Rectangle::new(
                x.round() as i32 - MARKER / 2,
                root.height() - MARKER,
                MARKER,
                MARKER,
            ))
        });
        this.connect_pointer();
        this.connect_keys();
        this.show(Adjustments::default());
        this
    }

    pub fn widget(&self) -> &gtk::Overlay {
        &self.root
    }

    /// Shows the levels of the adjustments.
    pub fn show(&self, a: Adjustments) {
        self.shown.set(a);
        for (marker, area) in MARKERS.iter().zip(&self.markers) {
            let (value, least, most) = marker.value(&a);
            area.update_property(&[
                gtk::accessible::Property::ValueMin(least),
                gtk::accessible::Property::ValueMax(most),
                gtk::accessible::Property::ValueNow(value),
            ]);
        }
        self.root.queue_allocate();
    }

    /// Calls `f` with the adjustments that each move of a marker makes.
    pub fn connect_moved(&self, f: impl Fn(Marker, Adjustments) + 'static) {
        self.moved.replace(Some(Box::new(f)));
    }

    fn change(&self, marker: Marker, change: impl FnOnce(&mut Adjustments)) {
        let mut a = self.shown.get();
        change(&mut a);
        if a != self.shown.get() {
            self.show(a);
            if let Some(moved) = self.moved.borrow().as_ref() {
                moved(marker, a);
            }
        }
    }

    /// The marker nearest a point of the bar. Of two in the same place, the
    /// one that can still go that way.
    fn nearest(&self, x: f64) -> usize {
        let (a, width) = (self.shown.get(), f64::from(self.root.width()));
        let far = |m: &Marker| (x_of(m.place(&a), width) - x).abs();
        let near = MARKERS.iter().map(far).fold(f64::MAX, f64::min);
        let mut same = (0..MARKERS.len()).filter(|&i| far(&MARKERS[i]) - near < 0.5);
        if x > x_of(Marker::Middle.place(&a), width) {
            same.next_back().unwrap_or(2)
        } else {
            same.next().unwrap_or(0)
        }
    }

    fn connect_pointer(self: &Rc<Self>) {
        let drag = gtk::GestureDrag::new();
        let weak = Rc::downgrade(self);
        drag.connect_drag_begin(move |gesture, x, y| {
            let Some(this) = weak.upgrade() else { return };
            if y < f64::from(this.root.height() - REACH) {
                gesture.set_state(gtk::EventSequenceState::Denied);
                return;
            }
            gesture.set_state(gtk::EventSequenceState::Claimed);
            let at = this.nearest(x);
            this.markers[at].grab_focus();
            this.dragged.set(Some(MARKERS[at]));
        });
        let weak = Rc::downgrade(self);
        drag.connect_drag_update(move |gesture, dx, _| {
            let Some(this) = weak.upgrade() else { return };
            if let (Some(marker), Some((x, _))) = (this.dragged.get(), gesture.start_point()) {
                let at = level_at(x + dx, f64::from(this.root.width()));
                this.change(marker, |a| marker.put(a, at));
            }
        });
        let weak = Rc::downgrade(self);
        drag.connect_drag_end(move |_, _, _| {
            if let Some(this) = weak.upgrade() {
                this.dragged.set(None);
            }
        });
        self.root.add_controller(drag);
    }

    fn connect_keys(self: &Rc<Self>) {
        for (marker, area) in MARKERS.into_iter().zip(&self.markers) {
            let keys = gtk::EventControllerKey::new();
            let weak = Rc::downgrade(self);
            keys.connect_key_pressed(move |_, key, _, _| {
                let by = match key {
                    gdk::Key::Left | gdk::Key::Down | gdk::Key::KP_Left | gdk::Key::KP_Down => -1.0,
                    gdk::Key::Right | gdk::Key::Up | gdk::Key::KP_Right | gdk::Key::KP_Up => 1.0,
                    gdk::Key::Page_Down => -10.0,
                    gdk::Key::Page_Up => 10.0,
                    gdk::Key::Home => -255.0,
                    gdk::Key::End => 255.0,
                    _ => return gtk::glib::Propagation::Proceed,
                };
                if let Some(this) = weak.upgrade() {
                    this.change(marker, |a| marker.step(a, by));
                }
                gtk::glib::Propagation::Stop
            });
            area.add_controller(keys);
        }
    }

    /// Moves a marker, as a drag does.
    #[cfg(test)]
    pub fn drag(&self, marker: Marker, at: f64) {
        self.change(marker, |a| marker.put(a, at));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn obj_07_the_markers_stay_in_their_order() {
        let mut a = Adjustments::default();
        Marker::Black.put(&mut a, 300.0);
        assert_eq!((a.black, a.white), (254, 255));
        Marker::Black.put(&mut a, 51.0);
        Marker::White.put(&mut a, 20.0);
        assert_eq!((a.black, a.white), (51, 52));
        Marker::White.put(&mut a, 251.0);
        // The middle goes along with the two others.
        assert_eq!((a.middle, Marker::Middle.place(&a)), (50, 151.0));
        Marker::Middle.put(&mut a, 101.0);
        assert_eq!(a.middle, 25);
        Marker::Middle.put(&mut a, 0.0);
        assert_eq!(a.middle, 1);
        Marker::Middle.step(&mut a, 10.0);
        Marker::White.step(&mut a, 255.0);
        Marker::Black.step(&mut a, -255.0);
        assert_eq!((a.black, a.middle, a.white), (0, 11, 255));
        for level in [0.0, 100.0, 255.0] {
            assert!((level_at(x_of(level, 380.0), 380.0) - level).abs() < 1e-9);
        }
    }

    #[test]
    fn w110_the_histogram_draws_the_three_colors() {
        let mut histogram = Histogram::default();
        for v in [[20u8, 128, 230], [20, 128, 230]] {
            histogram.add(v);
        }
        let mut surface =
            gtk::cairo::ImageSurface::create(gtk::cairo::Format::ARgb32, 271, 50).unwrap();
        {
            let cr = gtk::cairo::Context::new(&surface).unwrap();
            draw_histogram(&cr, 271.0, 50.0, &histogram);
        }
        let stride = surface.stride() as usize;
        let data = surface.data().unwrap();
        // The bytes of a pixel are its blue, its green, its red and its
        // opacity.
        let pixel = |level: usize| &data[30 * stride + (level + 8) * 4..][..4];
        let strongest = |p: &[u8]| (0..3).max_by_key(|&c| p[c]).unwrap();
        assert_eq!(strongest(pixel(20)), 2, "red");
        assert_eq!(strongest(pixel(128)), 1, "green");
        assert_eq!(strongest(pixel(230)), 0, "blue");
        assert_eq!(pixel(70)[3], 0, "a value with no pixels is bare");
    }
}

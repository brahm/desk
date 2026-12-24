// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The bar of Trim, in Edit Movie and Edit Sound (W118): the length of a
//! movie or a sound, with the part that plays between two handles to drag.
//! The Start and Stop rows under it set the same times with the keyboard.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use gtk::prelude::*;

/// How near a mark the pointer takes it, in pixels.
const REACH: f64 = 12.0;

/// The space at each side of the bar, so that a handle at an end shows
/// whole, in pixels.
const SIDE: f64 = 4.0;

/// What the bar shows, in milliseconds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Times {
    /// How long the movie or sound lasts.
    pub length: u32,
    /// Where it starts playing.
    pub start: u32,
    /// Where it stops.
    pub stop: u32,
}

/// A mark of the bar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mark {
    Start,
    Stop,
}

impl Times {
    /// The times with `mark` moved to `at`: the start stays before the
    /// stop.
    pub fn moved(self, mark: Mark, at: u32) -> Self {
        let mut times = self;
        let at = at.min(self.length);
        match mark {
            Mark::Start => times.start = at.min(self.stop.saturating_sub(1)),
            Mark::Stop => times.stop = at.max(self.start + 1).min(self.length.max(1)),
        }
        times
    }

    /// The mark nearest `x` of a bar `width` wide, if one is within
    /// reach.
    pub fn mark_at(self, x: f64, width: f64) -> Option<Mark> {
        let near = |ms: u32| (x_of(ms, self.length, width) - x).abs();
        [
            (Mark::Start, near(self.start)),
            (Mark::Stop, near(self.stop)),
        ]
        .into_iter()
        .filter(|(_, d)| *d <= REACH)
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(mark, _)| mark)
    }
}

/// Where a time is on a bar `width` wide.
pub fn x_of(ms: u32, length: u32, width: f64) -> f64 {
    let part = if length == 0 {
        0.0
    } else {
        f64::from(ms.min(length)) / f64::from(length)
    };
    SIDE + part * (width - 2.0 * SIDE).max(0.0)
}

/// The time at `x` of a bar `width` wide.
pub fn ms_at(x: f64, length: u32, width: f64) -> u32 {
    let room = (width - 2.0 * SIDE).max(1.0);
    let part = ((x - SIDE) / room).clamp(0.0, 1.0);
    (part * f64::from(length)).round() as u32
}

/// Adds a rectangle, as its left, its top, its width and its height, with
/// round corners of radius `r` to the path.
pub fn rounded(cr: &gtk::cairo::Context, (x, y, w, h): (f64, f64, f64, f64), r: f64) {
    cr.new_sub_path();
    for (cx, cy, quarter) in [
        (x + w - r, y + r, -1.0),
        (x + w - r, y + h - r, 0.0),
        (x + r, y + h - r, 1.0),
        (x + r, y + r, 2.0),
    ] {
        let from = quarter * std::f64::consts::FRAC_PI_2;
        cr.arc(cx, cy, r, from, from + std::f64::consts::FRAC_PI_2);
    }
    cr.close_path();
}

/// What a drag of a mark calls, with the mark and its time.
type Moved = Box<dyn Fn(Mark, u32)>;

/// The bar.
pub struct TrimBar {
    area: gtk::DrawingArea,
    times: Cell<Option<Times>>,
    dragged: Cell<Option<Mark>>,
    moved: RefCell<Option<Moved>>,
}

impl TrimBar {
    pub fn new() -> Rc<Self> {
        let area = gtk::DrawingArea::builder()
            .content_width(210)
            .content_height(32)
            .valign(gtk::Align::Center)
            .accessible_role(gtk::AccessibleRole::Presentation)
            .build();
        let this = Rc::new(Self {
            area,
            times: Cell::new(None),
            dragged: Cell::new(None),
            moved: RefCell::new(None),
        });
        {
            let weak = Rc::downgrade(&this);
            this.area.set_draw_func(move |area, cr, width, height| {
                if let Some(this) = weak.upgrade() {
                    this.draw(area, cr, f64::from(width), f64::from(height));
                }
            });
        }
        let drag = gtk::GestureDrag::new();
        {
            let weak = Rc::downgrade(&this);
            drag.connect_drag_begin(move |gesture, x, _| {
                let Some(this) = weak.upgrade() else { return };
                let width = f64::from(this.area.width());
                let mark = this.times.get().and_then(|t| t.mark_at(x, width));
                this.dragged.set(mark);
                if mark.is_none() {
                    gesture.set_state(gtk::EventSequenceState::Denied);
                }
            });
        }
        {
            let weak = Rc::downgrade(&this);
            drag.connect_drag_update(move |gesture, dx, _| {
                let Some(this) = weak.upgrade() else { return };
                let (Some(mark), Some(times), Some((x, _))) =
                    (this.dragged.get(), this.times.get(), gesture.start_point())
                else {
                    return;
                };
                let width = f64::from(this.area.width());
                this.times
                    .set(Some(times.moved(mark, ms_at(x + dx, times.length, width))));
                this.area.queue_draw();
            });
        }
        {
            let weak = Rc::downgrade(&this);
            drag.connect_drag_end(move |_, _, _| {
                let Some(this) = weak.upgrade() else { return };
                let (Some(mark), Some(times)) = (this.dragged.take(), this.times.get()) else {
                    return;
                };
                let at = match mark {
                    Mark::Start => times.start,
                    Mark::Stop => times.stop,
                };
                if let Some(moved) = &*this.moved.borrow() {
                    moved(mark, at);
                }
            });
        }
        this.area.add_controller(drag);
        let motion = gtk::EventControllerMotion::new();
        {
            let weak = Rc::downgrade(&this);
            motion.connect_motion(move |_, x, _| {
                let Some(this) = weak.upgrade() else { return };
                let width = f64::from(this.area.width());
                let over = this.times.get().and_then(|t| t.mark_at(x, width));
                this.area.set_cursor_from_name(over.map(|_| "ew-resize"));
            });
        }
        this.area.add_controller(motion);
        this
    }

    /// The bar, to put in a group.
    pub fn widget(&self) -> &gtk::DrawingArea {
        &self.area
    }

    /// Calls `f` with a mark and its time when a drag of it ends.
    pub fn connect_moved(&self, f: impl Fn(Mark, u32) + 'static) {
        self.moved.replace(Some(Box::new(f)));
    }

    /// Shows the times, unless a mark is being dragged.
    pub fn show(&self, times: Times) {
        if self.dragged.get().is_none() {
            self.times.set(Some(times));
            self.area.queue_draw();
        }
    }

    fn draw(&self, area: &gtk::DrawingArea, cr: &gtk::cairo::Context, width: f64, height: f64) {
        let Some(times) = self.times.get() else {
            return;
        };
        let x = |ms: u32| x_of(ms, times.length, width);
        let paint = |color: gtk::gdk::RGBA, alpha: f64| {
            let [r, g, b] = [color.red(), color.green(), color.blue()].map(f64::from);
            cr.set_source_rgba(r, g, b, alpha);
            let _ = cr.fill();
        };
        // The whole length, and the part that plays between its handles.
        let accent = adw::StyleManager::default().accent_color_rgba();
        let (start, stop) = (x(times.start), x(times.stop));
        rounded(cr, (0.0, 6.0, width, height - 12.0), 6.0);
        paint(area.color(), 0.12);
        cr.rectangle(start, 6.0, stop - start, height - 12.0);
        paint(accent, 0.3);
        for at in [start, stop] {
            rounded(cr, (at - 4.0, 2.0, 8.0, height - 4.0), 4.0);
            paint(accent, 1.0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn w118_the_handles_keep_the_start_before_the_stop() {
        let times = Times {
            length: 10_000,
            start: 1_000,
            stop: 8_000,
        };
        assert_eq!(times.moved(Mark::Start, 9_000).start, 7_999);
        assert_eq!(times.moved(Mark::Stop, 500).stop, 1_001);
        assert_eq!(times.moved(Mark::Stop, 20_000).stop, 10_000);
    }

    #[test]
    fn w118_the_pointer_takes_the_nearest_mark() {
        let times = Times {
            length: 10_000,
            start: 2_000,
            stop: 8_000,
        };
        let width = 1000.0 + 2.0 * SIDE;
        let x = |ms| x_of(ms, times.length, width);
        assert_eq!(times.mark_at(x(2_000) + 3.0, width), Some(Mark::Start));
        assert_eq!(times.mark_at(x(8_000) - 3.0, width), Some(Mark::Stop));
        assert_eq!(times.mark_at(x(5_000), width), None);
        // The time of a place on the bar is the one drawn there.
        assert_eq!(ms_at(x(3_500), times.length, width), 3_500);
        assert_eq!(ms_at(0.0, times.length, width), 0);
        assert_eq!(ms_at(width, times.length, width), times.length);
    }
}

// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The waveform of Record Audio and Edit Recording (B-124-media): how loud
//! a recording is along its length, a line where it plays or records, and
//! the two handles that choose a part of it. The pointer drags them, and
//! the arrow keys move them.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use gtk::gdk;
use gtk::prelude::*;

use crate::formatting::labelled;
use crate::grip::Grip;
use crate::i18n::tr;
use crate::recorder::LEVEL_TIME;
use crate::trim_bar::{self, Mark, Times};

const HEIGHT: i32 = 90;

/// From one bar of the waveform to the next, and how wide a bar is, in
/// pixels.
const STEP: f64 = 4.0;
const BAR: f64 = 2.0;

/// How many levels a bar stands for while it records, a tenth of a second:
/// the waveform then goes by at one pace, however long it gets.
const LEVELS_A_BAR: usize = 100 / LEVEL_TIME as usize;

/// How wide a handle and the line are, in pixels.
const HANDLE: i32 = 8;

/// By how much an arrow key moves a handle or the line, in milliseconds.
const KEY: f64 = 100.0;

/// The line, which is red as the button that records.
const LINE: (f64, f64, f64) = (0.88, 0.11, 0.14);

/// What the pointer or a key moves.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mover {
    Start,
    Line,
    Stop,
}

/// In the order of the Tab key.
const GRIPS: [Mover; 3] = [Mover::Start, Mover::Line, Mover::Stop];

impl Mover {
    fn name(self) -> String {
        match self {
            Self::Start => tr("Start"),
            Self::Line => tr("Position"),
            Self::Stop => tr("Stop"),
        }
    }
}

/// A time as the window shows it, as `01:05.2`: minutes, seconds and
/// tenths of a second.
pub fn clock(ms: u32) -> String {
    let tenths = ms / 100;
    format!(
        "{:02}:{:02}.{}",
        tenths / 600,
        tenths / 10 % 60,
        tenths % 10
    )
}

/// How loud each of the bars that fill `width` is: the levels spread over
/// all of them or, of one that records, the last ones at their pace, up to
/// the line in the middle.
fn bars(levels: &[f64], width: f64, records: bool) -> Vec<f64> {
    let count = (width / STEP) as usize;
    let loudest = |levels: &[f64]| levels.iter().copied().fold(0.0, f64::max);
    if records {
        let bars: Vec<f64> = levels.chunks(LEVELS_A_BAR).map(loudest).collect();
        return bars[bars.len().saturating_sub(count / 2)..].to_vec();
    }
    if levels.is_empty() {
        return Vec::new();
    }
    (0..count)
        .map(|bar| {
            let from = bar * levels.len() / count;
            let to = ((bar + 1) * levels.len() / count).max(from + 1);
            loudest(&levels[from..to])
        })
        .collect()
}

/// What a move of the line or of a handle calls.
type Moved = Box<dyn Fn(Mover)>;

/// The waveform.
pub struct Waveform {
    root: gtk::Overlay,
    grips: [Grip; 3],
    levels: RefCell<Vec<f64>>,
    times: Cell<Times>,
    line: Cell<u32>,
    records: Cell<bool>,
    dragged: Cell<Option<Mover>>,
    moved: RefCell<Option<Moved>>,
}

impl Waveform {
    pub fn new() -> Rc<Self> {
        let area = gtk::DrawingArea::builder()
            .content_height(HEIGHT)
            .hexpand(true)
            .accessible_role(gtk::AccessibleRole::Img)
            .build();
        labelled(&area, &tr("Loudness"));
        let root = gtk::Overlay::builder().child(&area).build();
        let grips = GRIPS.map(|grip| {
            let handle = Grip::new(&grip.name());
            handle.set_cursor_from_name(Some("ew-resize"));
            handle.set_draw_func(move |_, cr, width, height| {
                draw_grip(cr, grip, f64::from(width), f64::from(height));
            });
            root.add_overlay(&handle);
            handle
        });
        let this = Rc::new(Self {
            root,
            grips,
            levels: RefCell::default(),
            times: Cell::new(Times {
                length: 0,
                start: 0,
                stop: 0,
            }),
            line: Cell::new(0),
            records: Cell::new(false),
            dragged: Cell::new(None),
            moved: RefCell::new(None),
        });
        let weak = Rc::downgrade(&this);
        area.set_draw_func(move |area, cr, width, height| {
            if let Some(this) = weak.upgrade() {
                this.draw(area, cr, f64::from(width), f64::from(height));
            }
        });
        let weak = Rc::downgrade(&this);
        this.root.connect_get_child_position(move |root, child| {
            let this = weak.upgrade()?;
            let at = this.grips.iter().position(|g| g == child)?;
            let length = this.times.get().length;
            let x = trim_bar::x_of(this.at(GRIPS[at]), length, f64::from(root.width()));
            let left = x.round() as i32 - HANDLE / 2;
            Some(gdk::Rectangle::new(left, 0, HANDLE, root.height()))
        });
        this.connect_pointer();
        this.connect_keys();
        this.show(Vec::new(), 0);
        this
    }

    pub fn widget(&self) -> &gtk::Overlay {
        &self.root
    }

    /// Calls `f` when the user moves the line or a handle.
    pub fn connect_moved(&self, f: impl Fn(Mover) + 'static) {
        self.moved.replace(Some(Box::new(f)));
    }

    /// Shows a recording of `length` milliseconds, with its handles at its
    /// two ends and the line at its start.
    pub fn show(&self, levels: Vec<f64>, length: u32) {
        self.levels.replace(levels);
        self.records.set(false);
        self.line.set(0);
        self.times.set(Times {
            length,
            start: 0,
            stop: length,
        });
        self.refresh();
    }

    /// Shows a recording that goes on after the levels `before` it.
    pub fn record(&self, before: Vec<f64>) {
        self.levels.replace(before);
        self.records.set(true);
        self.refresh();
    }

    /// Adds what was just recorded.
    pub fn push(&self, level: f64) {
        self.levels.borrow_mut().push(level);
        self.root.child().inspect(gtk::Widget::queue_draw);
    }

    /// Where the line is, in milliseconds.
    pub fn line(&self) -> u32 {
        self.line.get()
    }

    /// Moves the line.
    pub fn set_line(&self, at: u32) {
        self.line.set(at.min(self.times.get().length));
        self.refresh();
    }

    /// The length of the recording and the part between the handles.
    pub fn times(&self) -> Times {
        self.times.get()
    }

    /// Whether the handles choose a part and not the whole.
    pub fn chooses(&self) -> bool {
        let times = self.times.get();
        times.start > 0 || times.stop < times.length
    }

    /// Where a handle or the line is.
    fn at(&self, grip: Mover) -> u32 {
        match grip {
            Mover::Start => self.times.get().start,
            Mover::Line => self.line.get(),
            Mover::Stop => self.times.get().stop,
        }
    }

    /// Moves a handle or the line, as the user does.
    fn put(&self, grip: Mover, at: u32) {
        let before = self.at(grip);
        match grip {
            Mover::Start => self.times.set(self.times.get().moved(Mark::Start, at)),
            Mover::Line => self.line.set(at.min(self.times.get().length)),
            Mover::Stop => self.times.set(self.times.get().moved(Mark::Stop, at)),
        }
        if self.at(grip) != before {
            self.refresh();
            if let Some(moved) = &*self.moved.borrow() {
                moved(grip);
            }
        }
    }

    fn refresh(&self) {
        let length = self.times.get().length;
        for (grip, handle) in GRIPS.into_iter().zip(&self.grips) {
            handle.set_visible(length > 0 && !self.records.get());
            let at = self.at(grip);
            let seconds = |ms: u32| f64::from(ms) / 1000.0;
            handle.say(seconds(at), (0.0, seconds(length)));
        }
        self.root.queue_allocate();
        self.root.child().inspect(gtk::Widget::queue_draw);
    }

    fn connect_pointer(self: &Rc<Self>) {
        let drag = gtk::GestureDrag::new();
        let weak = Rc::downgrade(self);
        drag.connect_drag_begin(move |gesture, x, _| {
            let Some(this) = weak.upgrade() else { return };
            let times = this.times.get();
            if times.length == 0 || this.records.get() {
                gesture.set_state(gtk::EventSequenceState::Denied);
                return;
            }
            let width = f64::from(this.root.width());
            let grip = match times.mark_at(x, width) {
                Some(Mark::Start) => Mover::Start,
                Some(Mark::Stop) => Mover::Stop,
                // A press away from the handles brings the line there.
                None => Mover::Line,
            };
            this.dragged.set(Some(grip));
            this.grips[grip as usize].grab_focus();
            if grip == Mover::Line {
                this.put(grip, trim_bar::ms_at(x, times.length, width));
            }
        });
        let weak = Rc::downgrade(self);
        drag.connect_drag_update(move |gesture, dx, _| {
            let Some(this) = weak.upgrade() else { return };
            if let (Some(grip), Some((x, _))) = (this.dragged.get(), gesture.start_point()) {
                let (length, width) = (this.times.get().length, f64::from(this.root.width()));
                this.put(grip, trim_bar::ms_at(x + dx, length, width));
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
        for (grip, handle) in GRIPS.into_iter().zip(&self.grips) {
            let weak = Rc::downgrade(self);
            handle.connect_stepped(move |steps| {
                if let Some(this) = weak.upgrade() {
                    this.put(grip, (f64::from(this.at(grip)) + steps * KEY) as u32);
                }
            });
            let weak = Rc::downgrade(self);
            handle.connect_set(move |seconds| {
                if let Some(this) = weak.upgrade() {
                    this.put(grip, (seconds * 1000.0) as u32);
                }
            });
        }
    }

    fn draw(&self, area: &gtk::DrawingArea, cr: &gtk::cairo::Context, width: f64, height: f64) {
        let color = |color: gdk::RGBA, alpha: f64| {
            let [r, g, b] = [color.red(), color.green(), color.blue()].map(f64::from);
            cr.set_source_rgba(r, g, b, alpha);
        };
        let accent = adw::StyleManager::default().accent_color_rgba();
        let (times, records) = (self.times.get(), self.records.get());
        trim_bar::rounded(cr, (0.0, 0.0, width, height), 8.0);
        color(area.color(), 0.1);
        let _ = cr.fill();
        let [start, stop] =
            [times.start, times.stop].map(|ms| trim_bar::x_of(ms, times.length, width));
        if times.length > 0 && !records {
            cr.rectangle(start, 0.0, stop - start, height);
            color(accent, 0.2);
            let _ = cr.fill();
        }
        let bars = bars(&self.levels.borrow(), width, records);
        // While it records, the line stays in the middle, and the waveform
        // starts at it and goes by to the left, as in Pages 16.0 (D-156).
        let middle = (width / 2.0 / STEP).floor() * STEP;
        let left = if records {
            middle - bars.len() as f64 * STEP
        } else {
            0.0
        };
        for (bar, level) in bars.iter().enumerate() {
            let x = left + bar as f64 * STEP + (STEP - BAR) / 2.0;
            let tall = (level * (height - 8.0)).max(BAR);
            cr.rectangle(x, (height - tall) / 2.0, BAR, tall);
            if records || (start..stop).contains(&x) {
                color(accent, 1.0);
            } else {
                color(area.color(), 0.45);
            }
            let _ = cr.fill();
        }
        if records {
            cr.rectangle(middle, 0.0, BAR, height);
            cr.set_source_rgb(LINE.0, LINE.1, LINE.2);
            let _ = cr.fill();
        }
    }
}

fn draw_grip(cr: &gtk::cairo::Context, grip: Mover, width: f64, height: f64) {
    if grip == Mover::Line {
        cr.rectangle((width - BAR) / 2.0, 0.0, BAR, height);
        cr.set_source_rgb(LINE.0, LINE.1, LINE.2);
    } else {
        trim_bar::rounded(cr, (0.0, 0.0, width, height), width / 2.0);
        let accent = adw::StyleManager::default().accent_color_rgba();
        let [r, g, b] = [accent.red(), accent.green(), accent.blue()].map(f64::from);
        cr.set_source_rgb(r, g, b);
    }
    let _ = cr.fill();
}

#[cfg(test)]
impl Waveform {
    /// Chooses the part from `start` to `stop`, as drags of the handles do.
    pub fn choose(&self, start: u32, stop: u32) {
        self.put(Mover::Stop, stop);
        self.put(Mover::Start, start);
    }

    /// Moves the line, as a press does.
    pub fn press(&self, at: u32) {
        self.put(Mover::Line, at);
    }

    /// How many levels it shows.
    pub fn count(&self) -> usize {
        self.levels.borrow().len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ac17_a_time_shows_its_tenths() {
        assert_eq!(clock(0), "00:00.0");
        assert_eq!(clock(14_299), "00:14.2");
        assert_eq!(clock(65_000), "01:05.0");
        assert_eq!(clock(3_600_000), "60:00.0");
    }

    #[test]
    fn ac21_the_keys_and_a_screen_reader_move_the_handles() {
        use gtk::subclass::prelude::*;
        crate::with_gtk(|| {
            let waveform = Waveform::new();
            waveform.show(vec![0.5; 500], 10_000);
            let times = || {
                (
                    waveform.times().start,
                    waveform.line(),
                    waveform.times().stop,
                )
            };
            let set = |at: usize, seconds: f64| {
                assert!(waveform.grips[at].imp().set_current_value(seconds));
            };
            set(0, 2.5);
            set(1, 99.0);
            set(2, 1.0);
            // The start stays before the stop, and the line inside.
            assert_eq!(times(), (2_500, 10_000, 2_501));
            assert!(waveform.chooses());
        });
    }

    #[test]
    fn ac16_the_waveform_fills_the_width_or_goes_by() {
        // Whole, every level is in a bar, and few levels spread out.
        let mut levels = vec![0.1; 1_000];
        levels[999] = 0.9;
        let whole = bars(&levels, 400.0, false);
        assert_eq!((whole.len(), whole[0], whole[99]), (100, 0.1, 0.9));
        assert_eq!(bars(&[0.2, 0.4], 40.0, false).len(), 10);
        assert!(bars(&[], 40.0, false).is_empty());
        // While it records, a bar is a tenth of a second, and the last
        // ones show, up to the middle.
        assert_eq!(bars(&levels[..12], 400.0, true), [0.1, 0.1, 0.1]);
        let going = bars(&levels, 400.0, true);
        assert_eq!((going.len(), going[49]), (50, 0.9));
    }
}

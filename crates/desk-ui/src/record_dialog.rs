// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Record Audio of Insert, and Edit Recording of the Sound tab (W118,
//! B-124-media), as the mockup `dialog-record-audio` draws them: the time,
//! the waveform with its line and its two handles, and the buttons that
//! play, record again, trim and delete.

use std::cell::{Cell, RefCell};
use std::ops::Range;
use std::rc::Rc;
use std::time::Duration;

use adw::prelude::*;
use desk_model::Media;
use gtk::glib;

use crate::formatting::labelled;
use crate::i18n::tr;
use crate::recorder::{self, Event, Recorder};
use crate::waveform::{Mover, Waveform, clock};

/// How often the time and the line go on while it records or plays.
const TICK: Duration = Duration::from_millis(50);

/// What a button of the window does.
type Act = fn(&Rc<Dialog>);

/// What is recorded now, and the samples whose place it takes.
type Recording = (Rc<Recorder>, Range<usize>);

/// Samples that a change took out, and where those it put in their place
/// are.
type Splice = (Range<usize>, Vec<i16>);

/// The window, while it is open.
struct Dialog {
    dialog: adw::Dialog,
    time: gtk::Label,
    waveform: Rc<Waveform>,
    /// The times of the two handles.
    ends: [gtk::Label; 2],
    status: gtk::Label,
    play: gtk::Button,
    record: gtk::Button,
    trim: gtk::Button,
    delete: gtk::Button,
    /// Insert, or Done.
    accept: gtk::Button,
    source: String,
    samples: RefCell<Vec<i16>>,
    /// What Undo and Redo put back, the last change last (D-156).
    undone: RefCell<Vec<Vec<Splice>>>,
    redone: RefCell<Vec<Vec<Splice>>>,
    recording: RefCell<Option<Recording>>,
    /// What plays, and where of the recording it started, in milliseconds.
    player: RefCell<Option<(gtk::MediaFile, u32)>>,
    closed: Cell<bool>,
}

impl Dialog {
    /// The window of Record Audio, or that of Edit Recording.
    fn new(source: &str, samples: Vec<i16>, edits: bool) -> Rc<Self> {
        let button = |label: String| {
            gtk::Button::builder()
                .label(label)
                .use_underline(true)
                .build()
        };
        let time = gtk::Label::builder()
            .css_classes(["title-1", "numeric"])
            .build();
        let waveform = Waveform::new();
        let ends = [gtk::Align::Start, gtk::Align::End].map(|side| {
            gtk::Label::builder()
                .halign(side)
                .hexpand(true)
                .css_classes(["numeric", "dimmed"])
                .build()
        });
        let times = gtk::Box::builder().build();
        for end in &ends {
            times.append(end);
        }
        let status = gtk::Label::builder()
            .wrap(true)
            .visible(false)
            .css_classes(["error"])
            .build();
        let (play, record) = (gtk::Button::new(), gtk::Button::new());
        record.add_css_class("destructive-action");
        let (trim, delete) = (button(tr("_Trim")), button(tr("_Delete")));
        let commands = gtk::Box::builder()
            .spacing(8)
            .halign(gtk::Align::Center)
            .build();
        for button in [&play, &record, &trim, &delete] {
            commands.append(button);
        }
        let content = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .spacing(14)
            .margin_top(12)
            .margin_bottom(20)
            .margin_start(20)
            .margin_end(20)
            .build();
        for widget in [
            time.upcast_ref::<gtk::Widget>(),
            waveform.widget().upcast_ref(),
            times.upcast_ref(),
            status.upcast_ref(),
            commands.upcast_ref(),
        ] {
            content.append(widget);
        }
        let cancel = button(tr("_Cancel"));
        let (title, accept) = if edits {
            (tr("Edit Recording"), button(tr("_Done")))
        } else {
            (tr("Record Audio"), button(tr("_Insert")))
        };
        accept.add_css_class("suggested-action");
        let bar = adw::HeaderBar::builder()
            .show_start_title_buttons(false)
            .show_end_title_buttons(false)
            .build();
        bar.pack_start(&cancel);
        bar.pack_end(&accept);
        let view = adw::ToolbarView::builder().content(&content).build();
        view.add_top_bar(&bar);
        let dialog = adw::Dialog::builder()
            .title(title)
            .content_width(460)
            .focus_widget(&record)
            .child(&view)
            .build();
        {
            let dialog = dialog.downgrade();
            cancel.connect_clicked(move |_| {
                if let Some(dialog) = dialog.upgrade() {
                    dialog.close();
                }
            });
        }
        let this = Rc::new(Self {
            dialog,
            time,
            waveform,
            ends,
            status,
            play,
            record,
            trim,
            delete,
            accept,
            source: source.to_owned(),
            samples: RefCell::new(samples),
            undone: RefCell::default(),
            redone: RefCell::default(),
            recording: RefCell::new(None),
            player: RefCell::new(None),
            closed: Cell::new(false),
        });
        this.show();
        this.connect();
        this
    }

    fn connect(self: &Rc<Self>) {
        let buttons: [(&gtk::Button, Act); 4] = [
            (&self.play, Self::toggle_playing),
            (&self.record, Self::toggle_recording),
            (&self.trim, |this| {
                let (part, count) = (this.part(), this.samples.borrow().len());
                let ends = vec![(part.end..count, Vec::new()), (0..part.start, Vec::new())];
                this.change(ends);
                this.show();
            }),
            (&self.delete, |this| {
                let part = this.part();
                // The line stands where the rest was joined.
                let from = recorder::length_of(part.start);
                this.change(vec![(part, Vec::new())]);
                this.show();
                this.waveform.set_line(from);
                this.refresh();
            }),
        ];
        let keys = gtk::ShortcutController::new();
        for (accelerator, back) in [("<Control>z", true), ("<Control><Shift>z", false)] {
            let weak = Rc::downgrade(self);
            let act = gtk::CallbackAction::new(move |_, _| {
                if let Some(this) = weak.upgrade() {
                    this.go_back(back);
                }
                glib::Propagation::Stop
            });
            keys.add_shortcut(gtk::Shortcut::new(
                gtk::ShortcutTrigger::parse_string(accelerator),
                Some(act),
            ));
        }
        self.dialog.add_controller(keys);
        for (button, act) in buttons {
            let weak = Rc::downgrade(self);
            button.connect_clicked(move |_| {
                if let Some(this) = weak.upgrade() {
                    act(&this);
                }
            });
        }
        let weak = Rc::downgrade(self);
        self.waveform.connect_moved(move |grip| {
            if let Some(this) = weak.upgrade() {
                // It played from where the line was.
                if grip == Mover::Line {
                    this.stop_playing();
                }
                this.refresh();
            }
        });
        let weak = Rc::downgrade(self);
        glib::timeout_add_local(TICK, move || {
            let Some(this) = weak.upgrade().filter(|this| !this.closed.get()) else {
                return glib::ControlFlow::Break;
            };
            this.go_on();
            glib::ControlFlow::Continue
        });
    }

    /// The samples between the handles.
    fn part(&self) -> Range<usize> {
        let (times, count) = (self.waveform.times(), self.samples.borrow().len());
        let stop = if times.stop < times.length {
            recorder::sample_at(times.stop)
        } else {
            count
        };
        recorder::sample_at(times.start).min(stop)..stop.min(count)
    }

    /// Puts samples in the place of others, and keeps what Undo needs.
    fn change(&self, splices: Vec<Splice>) {
        let before = self.splice(splices);
        self.undone.borrow_mut().push(before);
        self.redone.borrow_mut().clear();
    }

    /// Puts samples in the place of others, one part after another, and
    /// gives what puts them back.
    fn splice(&self, splices: Vec<Splice>) -> Vec<Splice> {
        let mut samples = self.samples.borrow_mut();
        let mut before: Vec<Splice> = (splices.into_iter())
            .map(|(part, new)| {
                let at = part.start..part.start + new.len();
                (at, samples.splice(part, new).collect())
            })
            .collect();
        before.reverse();
        before
    }

    /// Undo, or Redo, of what was recorded, trimmed and deleted here.
    fn go_back(&self, undo: bool) {
        if self.recording.borrow().is_some() {
            return;
        }
        let (from, to) = if undo {
            (&self.undone, &self.redone)
        } else {
            (&self.redone, &self.undone)
        };
        let Some(change) = from.borrow_mut().pop() else {
            return;
        };
        let back = self.splice(change);
        to.borrow_mut().push(back);
        self.show();
    }

    /// Shows what is recorded, whole, from its start.
    fn show(&self) {
        self.stop_playing();
        let samples = self.samples.borrow();
        self.waveform.show(
            recorder::levels(&samples),
            recorder::length_of(samples.len()),
        );
        drop(samples);
        self.refresh();
    }

    /// Shows the times, and what each button does now.
    fn refresh(&self) {
        let recording = self.recording.borrow();
        let times = self.waveform.times();
        let recorded = times.length > 0;
        let idle = recording.is_none();
        let time = match &*recording {
            Some((recorder, part)) => recorder::length_of(part.start)
                .saturating_add(recorder.elapsed().as_millis() as u32),
            None => self.waveform.line(),
        };
        self.time.set_label(&clock(time));
        for (label, at) in self.ends.iter().zip([times.start, times.stop]) {
            label.set_label(&if idle && recorded {
                clock(at)
            } else {
                String::new()
            });
        }
        let playing = self.player.borrow().is_some();
        for (button, icon, label) in [
            if playing {
                (&self.play, "media-playback-pause-symbolic", tr("Pause"))
            } else {
                (&self.play, "media-playback-start-symbolic", tr("Play"))
            },
            if !idle {
                (
                    &self.record,
                    "media-playback-stop-symbolic",
                    tr("Stop Recording"),
                )
            } else if recorded {
                (&self.record, "media-record-symbolic", tr("Record Again"))
            } else {
                (&self.record, "media-record-symbolic", tr("Start Recording"))
            },
        ] {
            // Set again and again while it records, a tip would stay in the
            // way of the pointer.
            if button.tooltip_text().as_deref() != Some(&label) {
                button.set_icon_name(icon);
                button.set_tooltip_text(Some(&label));
                labelled(button, &label);
            }
        }
        self.trim.set_sensitive(idle && self.waveform.chooses());
        for button in [&self.play, &self.delete, &self.accept] {
            button.set_sensitive(idle && recorded);
        }
    }

    /// The time and the line go on while it records or plays.
    fn go_on(&self) {
        let at = self
            .player
            .borrow()
            .as_ref()
            .map(|(player, from)| from + played(player));
        if let Some(at) = at {
            self.waveform.set_line(at);
        }
        if at.is_some() || self.recording.borrow().is_some() {
            self.refresh();
        }
    }

    /// Records in the place of the part between the handles or, when they
    /// choose none, of what follows the line; or stops recording.
    fn toggle_recording(self: &Rc<Self>) {
        self.stop_playing();
        if let Some((recorder, _)) = &*self.recording.borrow() {
            recorder.stop();
            return;
        }
        let part = if self.waveform.chooses() {
            self.part()
        } else {
            let (line, count) = (self.waveform.line(), self.samples.borrow().len());
            let end = line >= self.waveform.times().length;
            (if end {
                count
            } else {
                recorder::sample_at(line)
            })..count
        };
        let weak = Rc::downgrade(self);
        let started = Recorder::start(&self.source, move |event| {
            let Some(this) = weak.upgrade() else { return };
            match event {
                Event::Level(level) => this.hear(level),
                Event::Done(result) => this.done(result),
            }
        });
        match started {
            Ok(recorder) => {
                self.status.set_visible(false);
                let before = recorder::levels(&self.samples.borrow()[..part.start]);
                self.waveform.record(before);
                self.recording.replace(Some((recorder, part)));
            }
            Err(error) => self.fail(&error),
        }
        self.refresh();
    }

    /// Shows how loud what it records is; it stops when the recording is as
    /// long as one may be.
    fn hear(&self, level: f64) {
        self.waveform.push(level);
        if let Some((recorder, part)) = &*self.recording.borrow() {
            let kept = self.samples.borrow().len() - part.len();
            let kept = Duration::from_millis(recorder::length_of(kept).into());
            if kept + recorder.elapsed() >= recorder::LONGEST {
                recorder.stop();
            }
        }
    }

    /// Takes what was recorded. The line stands at its end, where the next
    /// one goes on, as in Pages 16.0 (D-156).
    fn done(&self, result: Result<Vec<i16>, String>) {
        let Some((_, part)) = self.recording.take() else {
            return;
        };
        let mut end = part.start;
        match result {
            Ok(new) if new.is_empty() => self.fail(&tr("Nothing was recorded")),
            Ok(new) => {
                end += new.len();
                self.change(vec![(part, new)]);
            }
            Err(error) => self.fail(&error),
        }
        self.show();
        let all = end == self.samples.borrow().len();
        // Past the last whole thousandth, so that nothing is after it.
        self.waveform.set_line(if all {
            u32::MAX
        } else {
            recorder::length_of(end)
        });
        self.refresh();
    }

    fn fail(&self, error: &str) {
        self.status
            .set_label(&tr("Desk cannot record: {error}").replace("{error}", error));
        self.status.set_visible(true);
    }

    /// Plays from the line, or from the start when the line is at the end;
    /// or pauses.
    fn toggle_playing(self: &Rc<Self>) {
        if !self.stop_playing() {
            let line = self.waveform.line();
            let from = if line < self.waveform.times().length {
                line
            } else {
                0
            };
            let rest = recorder::wave(&self.samples.borrow()[recorder::sample_at(from)..]);
            let player = Media::from_bytes(rest)
                .as_ref()
                .and_then(crate::media::stream_of);
            if let Some(player) = player {
                self.play_out(player, from);
            }
        }
        self.refresh();
    }

    fn play_out(self: &Rc<Self>, player: gtk::MediaFile, from: u32) {
        // A player stopped before no longer counts.
        let weak = Rc::downgrade(self);
        let done = move |player: &gtk::MediaFile| {
            let Some(this) = weak.upgrade() else { return };
            let current = this.player.borrow().as_ref().map(|(p, _)| p.clone());
            if current.as_ref() == Some(player) {
                this.stop_playing();
                if player.is_ended() {
                    this.waveform.set_line(u32::MAX);
                }
                this.refresh();
            }
        };
        let ended = done.clone();
        player.connect_ended_notify(move |player| {
            if player.is_ended() {
                ended(player);
            }
        });
        player.connect_error_notify(move |player| {
            if player.error().is_some() {
                done(player);
            }
        });
        player.play();
        self.player.replace(Some((player, from)));
    }

    /// Stops playing; whether it played.
    fn stop_playing(&self) -> bool {
        let player = self.player.take();
        if let Some((player, _)) = &player {
            crate::media::let_go(player);
        }
        player.is_some()
    }

    /// Calls `accepted` with the samples when Insert or Done is pressed.
    fn connect_accepted(self: &Rc<Self>, accepted: impl Fn(&[i16]) + 'static) {
        let weak = Rc::downgrade(self);
        self.accept.connect_clicked(move |_| {
            let Some(this) = weak.upgrade() else { return };
            accepted(&this.samples.take());
            this.dialog.close();
        });
    }

    /// Opens the window over `parent`. What is recorded and not inserted
    /// goes with it, and it keeps the rest until it closes.
    fn present(self: Rc<Self>, parent: &impl IsA<gtk::Widget>) {
        let keep = RefCell::new(Some(self.clone()));
        self.dialog.connect_closed(move |_| {
            let Some(this) = keep.take() else { return };
            this.closed.set(true);
            this.stop_playing();
            if let Some((recorder, _)) = this.recording.take() {
                recorder.cancel();
            }
        });
        self.dialog.present(Some(parent));
    }
}

/// How long a player has played, in milliseconds.
fn played(player: &gtk::MediaFile) -> u32 {
    u32::try_from(player.timestamp() / 1000).unwrap_or(0)
}

/// The sound of a recording. It has the name that iWork gives it.
pub(crate) fn recorded(samples: &[i16]) -> Option<Media> {
    let mut media = Media::from_bytes(recorder::wave(samples))?;
    media.duration = Some(recorder::length_of(samples.len()));
    media.name = Some(format!("{}.wav", tr("Audio Recording")).into());
    Some(media)
}

/// A sound with the samples of `new` in the place of its own. What was
/// trimmed in the pane was a part of the recording that it was.
fn changed(media: &Media, new: &[i16]) -> Option<Media> {
    let mut media = media.with_data(recorder::wave(new))?;
    media.duration = Some(recorder::length_of(new.len()));
    (media.start, media.stop) = (0, None);
    Some(media)
}

/// Opens Record Audio over `parent`, recording from `source`, as
/// [`crate::recorder::MICROPHONE`]; Insert calls `insert` with the sound.
pub fn open(parent: &impl IsA<gtk::Widget>, source: &str, insert: impl Fn(Media) + 'static) {
    let dialog = Dialog::new(source, Vec::new(), false);
    dialog.connect_accepted(move |samples| {
        if let Some(media) = recorded(samples) {
            insert(media);
        }
    });
    dialog.present(parent);
}

/// Opens Edit Recording over `parent` for a sound that Record Audio made,
/// recording from `source`; Done calls `change` with the changed sound,
/// when it did change.
pub fn edit(
    parent: &impl IsA<gtk::Widget>,
    source: &str,
    media: Media,
    change: impl Fn(Media) + 'static,
) {
    if let Some(dialog) = editing(source, media, change) {
        dialog.present(parent);
    }
}

/// The window of Edit Recording; none for a sound of another kind.
fn editing(source: &str, media: Media, change: impl Fn(Media) + 'static) -> Option<Rc<Dialog>> {
    let samples = recorder::samples_of(&media)?;
    let dialog = Dialog::new(source, samples, true);
    dialog.connect_accepted(move |samples| {
        let same = recorder::samples_of(&media).is_some_and(|old| old == samples);
        if let Some(media) = changed(&media, samples).filter(|_| !same) {
            change(media);
        }
    });
    Some(dialog)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A microphone that hears a tone of `tenths` tenths of a second.
    fn tone(tenths: u32) -> String {
        format!("audiotestsrc num-buffers={tenths} samplesperbuffer=4410")
    }

    fn wait(until: impl Fn() -> bool) {
        crate::optimize::tests::wait(until);
    }

    /// Samples that say where in the recording they were: a second of
    /// ones, a second of twos and so on.
    fn seconds(count: i16) -> Vec<i16> {
        (1..=count).flat_map(|s| vec![s; 44_100]).collect()
    }

    /// Which seconds of [`seconds`] are left, with a 0 for what is new.
    fn left(dialog: &Dialog) -> Vec<i16> {
        let mut out: Vec<i16> = dialog
            .samples
            .borrow()
            .iter()
            .map(|&s| if (1..=9).contains(&s) { s } else { 0 })
            .collect();
        out.dedup();
        out
    }

    #[test]
    fn ac15_to_ac17_a_recording_is_made_and_played() {
        crate::with_gtk(|| {
            let dialog = Dialog::new(&tone(5), Vec::new(), false);
            let able = |d: &Dialog| {
                [&d.play, &d.record, &d.trim, &d.delete, &d.accept].map(|b| b.is_sensitive())
            };
            // Nothing is recorded yet.
            assert_eq!(able(&dialog), [false, true, false, false, false]);
            assert_eq!(dialog.time.label(), "00:00.0");
            assert_eq!(dialog.ends[1].label(), "");
            dialog.record.emit_clicked();
            assert_eq!(dialog.record.tooltip_text().unwrap(), "Stop Recording");
            assert_eq!(able(&dialog), [false, true, false, false, false]);
            wait(|| dialog.recording.borrow().is_none());
            // The levels that came while it recorded are those of its samples.
            assert_eq!(dialog.waveform.count(), 25);
            assert_eq!(able(&dialog), [true, true, false, true, true]);
            assert_eq!(dialog.record.tooltip_text().unwrap(), "Record Again");
            // The line is at its end, where the next recording goes on.
            assert_eq!(dialog.time.label(), "00:00.5");
            assert_eq!(
                dialog.ends.each_ref().map(|e| e.label().to_string()),
                ["00:00.0", "00:00.5"]
            );
            // It plays from the line to its end, and then from its start.
            dialog.waveform.press(200);
            assert_eq!(dialog.time.label(), "00:00.2");
            dialog.play.emit_clicked();
            assert_eq!(dialog.play.tooltip_text().unwrap(), "Pause");
            wait(|| dialog.player.borrow().is_none());
            assert_eq!(dialog.time.label(), "00:00.5");
            assert_eq!(dialog.play.tooltip_text().unwrap(), "Play");
            dialog.play.emit_clicked();
            assert_eq!(dialog.player.borrow().as_ref().unwrap().1, 0);
            // A press elsewhere stops it there.
            dialog.waveform.press(100);
            assert!(dialog.player.borrow().is_none());
            assert_eq!(dialog.time.label(), "00:00.1");
        });
    }

    #[test]
    fn ac18_the_handles_choose_what_is_trimmed_deleted_and_recorded_again() {
        crate::with_gtk(|| {
            let of = |count| Dialog::new(&tone(3), seconds(count), false);
            let dialog = of(5);
            dialog.waveform.choose(1_000, 4_000);
            assert!(dialog.trim.is_sensitive());
            assert_eq!(dialog.ends[0].label(), "00:01.0");
            dialog.trim.emit_clicked();
            assert_eq!(left(&dialog), [2, 3, 4]);
            assert_eq!(dialog.ends[1].label(), "00:03.0");
            assert!(!dialog.trim.is_sensitive());
            dialog.waveform.choose(1_000, 2_000);
            dialog.delete.emit_clicked();
            assert_eq!(left(&dialog), [2, 4]);
            // With the handles at the ends, all of it goes.
            dialog.delete.emit_clicked();
            assert!(left(&dialog).is_empty() && !dialog.accept.is_sensitive());

            // What is recorded takes the place of the part, of any length.
            let dialog = of(4);
            dialog.waveform.choose(1_000, 3_000);
            dialog.record.emit_clicked();
            wait(|| dialog.recording.borrow().is_none());
            assert_eq!(left(&dialog), [1, 0, 4]);
            assert_eq!(dialog.samples.borrow().len(), 2 * 44_100 + 13_230);
            assert_eq!(dialog.time.label(), "00:01.3");
            // With none chosen, it takes the place of what follows the line.
            let dialog = of(4);
            dialog.waveform.press(2_000);
            dialog.record.emit_clicked();
            wait(|| dialog.recording.borrow().is_none());
            assert_eq!(left(&dialog), [1, 2, 0]);
            // At the end, where the line was left, it goes on.
            dialog.record.emit_clicked();
            wait(|| dialog.recording.borrow().is_none());
            assert_eq!(dialog.samples.borrow().len(), 2 * 44_100 + 2 * 13_230);
        });
    }

    #[test]
    fn ac18_undo_puts_back_what_was_trimmed_deleted_and_recorded() {
        crate::with_gtk(|| {
            let dialog = Dialog::new(&tone(3), seconds(4), false);
            dialog.waveform.choose(1_000, 3_000);
            dialog.trim.emit_clicked();
            dialog.waveform.choose(0, 1_000);
            dialog.delete.emit_clicked();
            dialog.record.emit_clicked();
            // Nothing is undone while it records.
            dialog.go_back(true);
            wait(|| dialog.recording.borrow().is_none());
            let states = [vec![0], vec![3], vec![2, 3], vec![1, 2, 3, 4]];
            assert_eq!(left(&dialog), states[0]);
            for state in &states[1..] {
                dialog.go_back(true);
                assert_eq!(&left(&dialog), state);
            }
            assert_eq!(*dialog.samples.borrow(), seconds(4));
            dialog.go_back(true);
            for state in states[..3].iter().rev() {
                dialog.go_back(false);
                assert_eq!(&left(&dialog), state);
            }
            // After another change there is nothing to do again.
            dialog.go_back(true);
            dialog.delete.emit_clicked();
            dialog.go_back(false);
            assert_eq!(left(&dialog), Vec::<i16>::new());
        });
    }

    #[test]
    fn ac18_a_microphone_that_fails_leaves_the_recording() {
        crate::with_gtk(|| {
            let dialog = Dialog::new("nosuchsource", seconds(2), false);
            dialog.record.emit_clicked();
            assert!(dialog.status.is_visible() && dialog.recording.borrow().is_none());
            assert_eq!(left(&dialog), [1, 2]);
        });
    }

    #[test]
    fn ac19_and_ac20_a_recording_has_its_name_and_a_changed_one_keeps_the_rest() {
        let mut media = recorded(&seconds(3)).unwrap();
        assert_eq!(media.name.as_deref(), Some("Audio Recording.wav"));
        assert_eq!(media.duration, Some(3_000));
        (media.volume, media.start, media.stop) = (40, 500, Some(2_500));
        media.description = Some("A greeting".into());
        let new = changed(&media, &seconds(1)).unwrap();
        assert_eq!(new.duration, Some(1_000));
        assert_eq!((new.start, new.stop, new.volume), (0, None, 40));
        assert_eq!(
            (&new.name, &new.description),
            (&media.name, &media.description)
        );
        assert!(recorder::is_recording(&new));
    }

    #[test]
    fn ac20_done_gives_the_changed_recording_and_nothing_when_it_is_as_it_was() {
        crate::with_gtk(|| {
            let media = recorded(&seconds(3)).unwrap();
            let given = Rc::new(RefCell::new(Vec::new()));
            let edit = |media: &Media| {
                let given = given.clone();
                editing("", media.clone(), move |new| given.borrow_mut().push(new))
            };
            let shown = |media: &Media| {
                let dialog = edit(media).unwrap();
                dialog.clone().present(&gtk::Box::default());
                dialog
            };
            shown(&media).accept.emit_clicked();
            assert!(given.borrow().is_empty());
            let dialog = shown(&media);
            dialog.waveform.choose(1_000, 2_000);
            dialog.delete.emit_clicked();
            dialog.accept.emit_clicked();
            assert_eq!(given.borrow()[0].duration, Some(2_000));
            let other = Media::from_bytes(b"ID3\x04\0\0\0\0\0\0sound".to_vec()).unwrap();
            assert!(edit(&other).is_none());
        });
    }
}

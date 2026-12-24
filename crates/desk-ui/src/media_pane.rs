// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The Movie tab and the Sound tab of the Inspector (OBJ-19, B-124), as the
//! mockups `format-movie-movie` and `format-sound-sound` draw them: the file
//! and how loud it plays, the part of it that plays with its poster frame
//! and how it repeats (W118), what it shows, and Reduce Media (OBJ-20) and
//! Optimize (W119), which make its file smaller.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use adw::prelude::*;
use desk_model::{Media, NodeId, ObjectKind, Repeat};
use gtk::glib;

use crate::editing::{ObjectInfo, TextEditor};
use crate::formatting::{EditorOf, labelled};
use crate::i18n::tr;
use crate::replace_file;
use crate::rows::{self, SliderRow};
use crate::trim_bar::{Mark, Times, TrimBar};

/// How long the slider of the poster frame rests before the frame is looked
/// for in the movie, which takes the player a moment.
const REST: Duration = Duration::from_millis(150);

/// By how much a key moves the poster frame, in milliseconds.
const STEP: f64 = 100.0;

/// The groups of the Movie tab and of the Sound tab.
pub struct MediaGroup {
    groups: [adw::PreferencesGroup; 4],
    /// The name of the file, and Replace.
    file: adw::ActionRow,
    /// Rewind, Play or Pause, and Fast Forward.
    transport: gtk::Box,
    play: gtk::Button,
    volume: Rc<SliderRow>,
    /// Edit Recording, of a sound that Record Audio made.
    recording: adw::ActionRow,
    /// Edit Movie or Edit Sound, closed at first.
    edit: adw::ExpanderRow,
    trim: Rc<TrimBar>,
    start: Rc<SliderRow>,
    stop: Rc<SliderRow>,
    poster: Rc<SliderRow>,
    /// The movie whose poster frame is looked for once its slider rests.
    looked_for: RefCell<Option<(NodeId, glib::SourceId)>>,
    /// The length that the player found of a file whose document does not
    /// say it, or that it found none.
    found: RefCell<Option<(Media, Option<u32>)>>,
    repeat: adw::ComboRow,
    description: adw::EntryRow,
    reduce: adw::ActionRow,
    optimize: adw::ActionRow,
    /// Whether the selected movie or sound is being optimized.
    optimizing: Cell<bool>,
    editor: EditorOf,
    updating: Cell<bool>,
}

/// What a row sets.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Setting {
    Start,
    Stop,
    Repeat,
}

/// The repeats in the order of the menu.
const REPEATS: [Repeat; 3] = [Repeat::None, Repeat::Loop, Repeat::BackAndForth];

/// A movie or a sound with a setting changed, a time in milliseconds: the
/// start stays before the stop, and a stop at the end is no stop.
fn changed(media: &Media, setting: Setting, value: u32) -> Media {
    let mut media = media.clone();
    match setting {
        Setting::Start => {
            let end = media.end().unwrap_or(u32::MAX);
            media.start = value.min(end.saturating_sub(1));
        }
        Setting::Stop => {
            let stop = value.max(media.start + 1);
            media.stop = media.duration.is_none_or(|d| stop < d).then_some(stop);
        }
        Setting::Repeat => {
            media.repeat = REPEATS.get(value as usize).copied().unwrap_or(Repeat::None);
        }
    }
    media
}

impl MediaGroup {
    pub fn new(editor: EditorOf) -> Rc<Self> {
        let group = |title: String, rows: &[&gtk::Widget]| {
            let group = adw::PreferencesGroup::builder().title(title).build();
            for row in rows {
                group.add(*row);
            }
            group
        };
        let button = |icon: &str, label: String| {
            let button = gtk::Button::builder()
                .icon_name(icon)
                .tooltip_text(&label)
                .valign(gtk::Align::Center)
                .build();
            labelled(&button, &label);
            button
        };
        let rewind = button("media-seek-backward-symbolic", tr("Rewind"));
        let play = button("media-playback-start-symbolic", tr("Play"));
        let forward = button("media-seek-forward-symbolic", tr("Fast Forward"));
        let transport = gtk::Box::builder().spacing(2).build();
        for button in [&rewind, &play, &forward] {
            transport.append(button);
        }
        let controls = adw::ActionRow::builder().title(tr("Controls")).build();
        controls.add_suffix(&transport);
        let trim = TrimBar::new();
        let trimmed = adw::ActionRow::builder().title(tr("Trim")).build();
        trimmed.add_suffix(trim.widget());
        let time = |title: String| SliderRow::written(&title, 0.0, 1.0, rows::TIME);
        let (start, stop) = (time(tr("Start")), time(tr("Stop")));
        for row in [&start, &stop] {
            row.without_slider();
        }
        let edit = adw::ExpanderRow::new();
        let poster = time(tr("Poster Frame"));
        for row in [&trimmed, start.row(), stop.row(), poster.row()] {
            edit.add_row(row);
        }
        let names = [tr("None"), tr("Loop"), tr("Loop Back and Forth")];
        let repeat = adw::ComboRow::builder()
            .title(tr("Repeat"))
            .model(&gtk::StringList::new(&names.each_ref().map(String::as_str)))
            .build();
        let description = adw::EntryRow::builder()
            .title(tr("Description"))
            .tooltip_text(tr(
                "Says what it shows or plays, for those who cannot see or hear it",
            ))
            .build();
        let volume = SliderRow::written(&tr("Volume"), 0.0, 100.0, rows::PERCENT);
        let recording = rows::command(&tr("Edit Recording"), &tr("Edit…"));
        let file = replace_file::row(editor.clone(), replace_file::Replaced::Media);
        let reduce = rows::command(&tr("Reduce Media"), &tr("Reduce"));
        let optimize = rows::command(&tr("Optimize for Phones and Tablets"), &tr("Optimize"));
        let this = Rc::new(Self {
            groups: [
                group(
                    String::new(),
                    &[
                        file.upcast_ref(),
                        controls.upcast_ref(),
                        volume.row().upcast_ref(),
                        recording.upcast_ref(),
                    ],
                ),
                group(tr("Playing"), &[edit.upcast_ref(), repeat.upcast_ref()]),
                group(tr("Description"), &[description.upcast_ref()]),
                group(
                    tr("File Size"),
                    &[reduce.upcast_ref(), optimize.upcast_ref()],
                ),
            ],
            file,
            transport,
            play,
            volume,
            recording,
            edit,
            trim,
            start,
            stop,
            poster,
            looked_for: RefCell::default(),
            found: RefCell::default(),
            repeat,
            description,
            reduce,
            optimize,
            optimizing: Cell::new(false),
            editor: editor.clone(),
            updating: Cell::new(false),
        });
        this.show(None);
        this.connect();
        let act = |button: &gtk::Button, act: fn(&TextEditor)| {
            let editor = editor.clone();
            button.connect_clicked(move |_| {
                if let Some(editor) = editor() {
                    act(&editor);
                }
            });
        };
        // The pointer holds Rewind and Fast Forward; the keyboard, which
        // presses them once, goes in steps.
        let hold = |button: &gtk::Button, forward: bool| {
            let gesture = gtk::GestureClick::builder()
                .propagation_phase(gtk::PropagationPhase::Capture)
                .build();
            let of = editor.clone();
            gesture.connect_pressed(move |gesture, _, _, _| {
                gesture.set_state(gtk::EventSequenceState::Claimed);
                if let (Some(button), Some(editor)) = (gesture.widget(), of()) {
                    button.set_state_flags(gtk::StateFlags::ACTIVE, false);
                    editor.hold_media(forward);
                }
            });
            let of = editor.clone();
            gesture.connect_end(move |gesture, _| {
                if let Some(button) = gesture.widget() {
                    button.unset_state_flags(gtk::StateFlags::ACTIVE);
                }
                if let Some(editor) = of() {
                    editor.let_media_go();
                }
            });
            button.add_controller(gesture);
        };
        hold(&rewind, false);
        act(&rewind, |editor| editor.skip_media(false));
        act(&this.play, TextEditor::toggle_media);
        hold(&forward, true);
        act(&forward, |editor| editor.skip_media(true));
        this
    }

    fn connect(self: &Rc<Self>) {
        let of = self.editor.clone();
        self.volume.connect_changed(move |value| {
            if let Some(editor) = of() {
                editor.slide_media("Volume", |media| media.volume = value as u8);
            }
        });
        for (row, setting) in [(&self.start, Setting::Start), (&self.stop, Setting::Stop)] {
            let weak = Rc::downgrade(self);
            row.connect_changed(move |value| {
                if let Some(this) = weak.upgrade() {
                    this.set(setting, value as u32);
                }
            });
        }
        let weak = Rc::downgrade(self);
        self.trim.connect_moved(move |mark, at| {
            if let Some(this) = weak.upgrade() {
                let setting = match mark {
                    Mark::Start => Setting::Start,
                    Mark::Stop => Setting::Stop,
                };
                this.set(setting, at);
            }
        });
        let weak = Rc::downgrade(self);
        self.repeat.connect_selected_notify(move |row| {
            if let Some(this) = weak.upgrade().filter(|this| !this.updating.get()) {
                this.set(Setting::Repeat, row.selected());
            }
        });
        let weak = Rc::downgrade(self);
        self.poster.connect_changed(move |value| {
            let Some(this) = weak.upgrade() else { return };
            let selected = (this.editor)().and_then(|editor| editor.selected_media());
            let Some((id, _)) = selected else { return };
            let later = weak.clone();
            let source = glib::timeout_add_local_once(REST, move || {
                let Some(this) = later.upgrade() else { return };
                this.looked_for.take();
                if let Some(editor) = (this.editor)() {
                    editor.set_poster_time(id, value as u32);
                }
            });
            if let Some((_, before)) = this.looked_for.replace(Some((id, source))) {
                before.remove();
            }
        });
        let weak = Rc::downgrade(self);
        rows::connect_text(&self.description, move |text| {
            let editor = weak
                .upgrade()
                .filter(|this| !this.updating.get())
                .and_then(|this| (this.editor)());
            let Some(editor) = editor else { return };
            let text = text.trim();
            let new = (!text.is_empty()).then(|| Arc::<str>::from(text));
            // The selection may have moved on before the row lost the focus.
            let old = editor.selected_media().map(|(_, media)| media.description);
            if old.is_some_and(|old| old != new) {
                editor.change_media("Description", |media| media.description = new);
            }
        });
        let of = self.editor.clone();
        self.recording.connect_activated(move |row| {
            let selected = of().and_then(|editor| editor.selected_media());
            let Some((_, media)) = selected else { return };
            let of = of.clone();
            crate::record_dialog::edit(row, crate::recorder::MICROPHONE, media, move |new| {
                if let Some(editor) = of() {
                    editor.change_media("Edit Recording", |media| *media = new);
                }
            });
        });
        let weak = Rc::downgrade(self);
        self.reduce.connect_activated(move |row| {
            let Some(editor) = weak.upgrade().and_then(|this| (this.editor)()) else {
                return;
            };
            let reduced = editor
                .selected_media()
                .and_then(|(_, media)| media.reduced());
            match reduced {
                Some(reduced) => editor.change_media("Reduce Media", |media| *media = reduced),
                None => row.set_subtitle(&tr("This file cannot be reduced")),
            }
        });
        let weak = Rc::downgrade(self);
        self.optimize.connect_activated(move |row| {
            let Some(this) = weak.upgrade() else { return };
            let Some(editor) = (this.editor)() else {
                return;
            };
            this.optimizing.set(true);
            row.set_sensitive(false);
            row.set_subtitle(&tr("Optimizing…"));
            let weak = weak.clone();
            editor.optimize_selected_media(move |optimized| {
                let Some(this) = weak.upgrade() else { return };
                this.optimizing.set(false);
                // Optimized, it is not optimized again.
                this.optimize.set_sensitive(!optimized);
                this.optimize.set_subtitle(&if optimized {
                    tr("Optimized")
                } else {
                    tr("It cannot be made smaller")
                });
            });
        });
    }

    /// Changes how the selected movie or sound plays. It learns its length
    /// too, when the player found it.
    fn set(&self, setting: Setting, value: u32) {
        let Some(editor) = (self.editor)() else {
            return;
        };
        editor.change_media("Media", |media| {
            media.duration = self.length(media);
            *media = changed(media, setting, value);
        });
    }

    /// How long a movie or a sound lasts, as its document or the player
    /// says.
    fn length(&self, media: &Media) -> Option<u32> {
        media.duration.or_else(|| match &*self.found.borrow() {
            Some((found, length)) if found.same_file(media) => *length,
            _ => None,
        })
    }

    /// Asks the player for the length of a file, once.
    fn find_length(self: &Rc<Self>, media: &Media) {
        let asked = |(asked, _): &(Media, Option<u32>)| asked.same_file(media);
        if self.found.borrow().as_ref().is_some_and(asked) {
            return;
        }
        self.found.replace(Some((media.clone(), None)));
        let (weak, asked) = (Rc::downgrade(self), media.clone());
        crate::media::probe(media, 0, move |found| {
            let Some(this) = weak.upgrade() else { return };
            // Kept for the next time that the file is selected, when another
            // object is selected now.
            match &mut *this.found.borrow_mut() {
                Some((file, length)) if file.same_file(&asked) => *length = found.duration,
                _ => return,
            }
            let now = (this.editor)().and_then(|editor| editor.selected_media());
            let still = |(_, media): &(_, Media)| media.same_file(&asked);
            if let Some((_, media)) = now.filter(still) {
                this.show_times(&media);
            }
        });
    }

    /// The groups, to put in the Inspector.
    pub fn groups(&self) -> Vec<gtk::Widget> {
        self.groups.iter().map(|g| g.clone().upcast()).collect()
    }

    /// Shows how the selected movie or sound plays, or hides the groups when
    /// none is selected.
    pub fn show(self: &Rc<Self>, info: Option<&ObjectInfo>) {
        let shown = info.and_then(|info| match &info.object.kind {
            ObjectKind::Media(media) => Some((info, media)),
            _ => None,
        });
        for group in &self.groups {
            group.set_visible(shown.is_some());
        }
        let Some((info, media)) = shown else { return };
        let editable = info.count == 1 && !info.object.locked;
        for group in &self.groups {
            group.set_sensitive(editable);
        }
        self.updating.set(true);
        let sound = media.is_sound();
        self.groups[0].set_title(&if sound { tr("Sound") } else { tr("Movie") });
        self.edit.set_title(&if sound {
            tr("Edit Sound")
        } else {
            tr("Edit Movie")
        });
        // A sound has no frame to show.
        self.poster.row().set_visible(!sound);
        let name = media.name.as_deref();
        self.file
            .set_subtitle(&replace_file::said(name, media.format().extension()));
        self.file.set_tooltip_text(name);
        let playing = (self.editor)().and_then(|editor| editor.media_playing());
        self.transport.set_sensitive(playing.is_some());
        let (icon, label) = if playing == Some(true) {
            ("media-playback-pause-symbolic", tr("Pause"))
        } else {
            ("media-playback-start-symbolic", tr("Play"))
        };
        self.play.set_icon_name(icon);
        self.play.set_tooltip_text(Some(&label));
        labelled(&self.play, &label);
        self.volume.show(f64::from(media.volume));
        self.recording
            .set_visible(crate::recorder::is_recording(media));
        if self.length(media).is_none() {
            self.find_length(media);
        }
        // A slider of another movie, which moved just before, is let go.
        let other = self
            .looked_for
            .borrow_mut()
            .take_if(|(id, _)| *id != info.object.id);
        if let Some((_, source)) = other {
            source.remove();
        }
        self.show_times(media);
        let repeat = REPEATS.iter().position(|r| *r == media.repeat).unwrap_or(0);
        self.repeat.set_selected(repeat as u32);
        let description = media.description.as_deref().unwrap_or_default();
        if self.description.text() != description {
            self.description.set_text(description);
        }
        self.reduce.set_sensitive(media.reducible());
        self.reduce
            .set_subtitle(&tr("Removes the parts outside the start and stop"));
        if !self.optimizing.get() {
            self.optimize
                .set_sensitive(crate::optimize::optimizable(media));
            self.optimize
                .set_subtitle(&tr("Makes the file smaller, in a format they play"));
        }
        self.updating.set(false);
    }

    /// Shows the part that plays and the poster frame. A file that the
    /// player cannot read has no length, and nothing to trim.
    fn show_times(&self, media: &Media) {
        let length = self.length(media);
        self.edit.set_sensitive(length.is_some());
        let Some(length) = length else {
            self.edit.set_expanded(false);
            return;
        };
        let stop = media.stop.unwrap_or(length);
        for (row, value) in [
            (&self.start, media.start),
            (&self.stop, stop),
            (&self.poster, media.poster_time),
        ] {
            row.set_reach(f64::from(length), STEP);
            // The poster frame of a slider that still moves comes later.
            if !Rc::ptr_eq(row, &self.poster) || self.looked_for.borrow().is_none() {
                row.show(f64::from(value));
            }
        }
        self.trim.show(Times {
            length,
            start: media.start,
            stop,
        });
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::optimize::tests::wait;
    use crate::view::DocumentView;
    use desk_model::Document;

    #[test]
    fn obj_19_the_start_stays_before_the_stop() {
        let mut media = Media::from_bytes(b"ID3\x04\0\0\0\0\0\0".to_vec()).unwrap();
        media.duration = Some(10_000);
        let started = changed(&media, Setting::Start, 2_500);
        assert_eq!(started.start, 2_500);
        let stopped = changed(&started, Setting::Stop, 1_000);
        assert_eq!(stopped.stop, Some(2_501));
        // A stop at the end is the end.
        assert_eq!(changed(&started, Setting::Stop, 10_000).stop, None);
        let late = changed(&stopped, Setting::Start, 9_000);
        assert_eq!(late.start, 2_500);
        assert_eq!(
            changed(&media, Setting::Repeat, 2).repeat,
            Repeat::BackAndForth
        );
    }

    /// A movie of two seconds, 64 by 48 pixels.
    pub(crate) fn movie() -> Media {
        let bytes = crate::optimize::tests::made(
            "videotestsrc num-buffers=30 ! video/x-raw,width=64,height=48,framerate=15/1 \
             ! jpegenc ! qtmux",
            "mov",
        );
        let mut media = Media::from_bytes(bytes).unwrap();
        media.name = Some("sun & sea.mov".into());
        media
    }

    #[test]
    fn b124_media_ac2_to_ac8_and_ac20_t165_s114_s118_the_movie_and_sound_tabs() {
        crate::with_gtk(|| {
            // On a page, on a sheet and on a slide (T165, S114, S118).
            for document in [
                Document::new_word_processing(),
                Document::new_spreadsheet("Sheet", "Table"),
                Document::new_presentation(),
            ] {
                sets_a_movie_and_a_sound(document);
            }
        });
    }

    fn sets_a_movie_and_a_sound(document: Document) {
        let editor = TextEditor::new(&DocumentView::new(), document);
        let of = editor.clone();
        let pane = MediaGroup::new(Rc::new(move || Some(of.clone())));
        let show = || pane.show(editor.object_info().as_ref());
        let media = || editor.selected_media().unwrap().1;
        editor.insert_media(movie(), None);
        show();
        assert_eq!(pane.groups[0].title(), "Movie");
        assert_eq!(pane.edit.title(), "Edit Movie");
        assert_eq!(pane.file.subtitle().unwrap(), "sun &amp; sea.mov");
        assert_eq!(pane.volume.text(), "100 %");
        // The player says how long it lasts, as the document does not.
        assert!(!pane.edit.is_sensitive() && !pane.edit.is_expanded());
        // It may answer when nothing is selected any more.
        let ids = editor.selected_objects();
        editor.select_objects(Vec::new());
        show();
        let answered = || matches!(&*pane.found.borrow(), Some((_, Some(2_000))));
        wait(answered);
        editor.select_objects(ids);
        show();
        wait(|| pane.edit.is_sensitive());
        assert_eq!(pane.start.text(), "00:00:00.000");
        assert_eq!(pane.stop.text(), "00:00:02.000");
        assert_eq!(media().duration, None, "looking changes nothing");

        pane.stop.type_text("0:01.5");
        show();
        assert_eq!((media().stop, media().duration), (Some(1_500), Some(2_000)));
        assert_eq!(pane.stop.text(), "00:00:01.500");
        pane.start.type_text("9");
        show();
        assert_eq!(pane.start.text(), "00:00:01.499");
        pane.stop.type_text("2");
        assert_eq!(media().stop, None);

        // What a slider goes through is one step to undo.
        for volume in [90.0, 70.0, 40.0] {
            pane.volume.slide(volume);
            show();
        }
        assert_eq!(media().volume, 40);
        editor.undo();
        show();
        assert_eq!(
            (media().volume, pane.volume.text().as_str()),
            (100, "100 %")
        );

        // The frame is looked for once the slider rests.
        pane.poster.slide(500.0);
        pane.poster.slide(1_000.0);
        show();
        assert_eq!(pane.poster.text(), "00:00:01.000");
        wait(|| media().poster_time == 1_000);
        assert!(media().poster.is_some());

        pane.repeat.set_selected(2);
        assert_eq!(media().repeat, Repeat::BackAndForth);
        editor.set_movie_original_size();
        let size = || {
            let frame = editor.object_info().unwrap().object.frame;
            (frame.width.to_pt().round(), frame.height.to_pt().round())
        };
        wait(|| size() == (64.0, 48.0));
        assert_eq!(size(), (64.0, 48.0));

        let sound = Media::from_bytes(b"ID3\x04\0\0\0\0\0\0sound".to_vec()).unwrap();
        editor.insert_media(sound, None);
        show();
        assert_eq!(pane.groups[0].title(), "Sound");
        assert_eq!(pane.edit.title(), "Edit Sound");
        assert!(!pane.poster.row().get_visible());
        assert_eq!(pane.file.subtitle().unwrap(), "MP3");
        // Edit Recording is of a sound that Record Audio made (AC-20).
        assert!(!pane.recording.get_visible());
        let recording = crate::record_dialog::recorded(&[1_000; 44_100]).unwrap();
        editor.insert_media(recording, None);
        show();
        assert!(pane.recording.get_visible());
        assert_eq!(pane.file.subtitle().unwrap(), "Audio Recording.wav");

        // A frame looked for in one movie never goes to the next.
        editor.insert_media(movie(), None);
        let first = editor.selected_objects();
        editor.insert_media(movie(), None);
        let second = editor.selected_objects();
        for of in [first, second.clone()] {
            editor.select_objects(of.clone());
            show();
            wait(|| pane.edit.is_sensitive());
            if of != second {
                pane.poster.slide(1_500.0);
            }
        }
        let rested = Rc::new(Cell::new(false));
        let done = rested.clone();
        glib::timeout_add_local_once(REST * 2, move || done.set(true));
        wait(|| rested.get());
        show();
        assert_eq!((media().poster_time, pane.poster.value()), (0, 0.0));
    }
}

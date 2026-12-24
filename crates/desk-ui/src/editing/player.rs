// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! A selected movie or sound plays in its place on the page (OBJ-19,
//! B-124-media): a movie with the round button in its middle, and a sound
//! by a click on it, since it is a round button itself. The Movie tab and
//! the Sound tab play the same one.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

use desk_layout::PlacedObject;
use desk_model::{Anchor, Media, NodeId, Object, ObjectKind, Repeat};
use desk_render::DisplayList;
use gtk::glib;
use gtk::prelude::*;

use super::TextEditor;
use super::handles::handles;
use super::objects::{REACH, find};
use crate::view::{MOVIE_BUTTON, MediaButton, PlayerMark, Playing};

/// How far Rewind and Fast Forward go with the keyboard, which does not hold
/// them, in milliseconds (D-138, D-153).
const SKIP: i64 = 5_000;

/// How many times as fast as it plays it goes while the pointer holds Rewind
/// or Fast Forward, as in iWork 16.0 (D-153).
const HELD_SPEED: i64 = 2;

/// How long the pointer holds one of them before it goes: a click does
/// nothing.
const HELD_AFTER: i64 = 250_000;

/// How often it goes while one is held.
const HELD_STEP: Duration = Duration::from_millis(50);

/// Rewind or Fast Forward, held with the pointer.
#[derive(Clone, Copy, PartialEq)]
struct Held {
    forward: bool,
    /// When it was pressed, and where the player was, in microseconds.
    since: i64,
    from: i64,
    /// Whether it played, and goes on playing after.
    playing: bool,
}

/// The player of the movie or the sound that is selected alone. It goes
/// when another object is selected.
pub(super) struct Player {
    id: NodeId,
    /// How it plays now.
    media: RefCell<Media>,
    stream: gtk::MediaFile,
    /// Whether it was asked to play before the player had read the file.
    wanted: Cell<bool>,
    /// Whether it has played since it was selected.
    played: Cell<bool>,
    /// Whether a movie shows its poster frame, which was just changed, and
    /// not where it plays.
    poster: Cell<bool>,
    held: Cell<Option<Held>>,
}

/// Where a movie or a sound starts, and where it ends, in microseconds, as
/// the player counts.
fn span(media: &Media, stream: &gtk::MediaFile) -> (i64, i64) {
    let end = media.stop.map_or(i64::MAX, |stop| i64::from(stop) * 1000);
    (i64::from(media.start) * 1000, end.min(stream.duration()))
}

/// How loud it plays, from 0 to 1.
fn volume(media: &Media) -> f64 {
    f64::from(media.volume.min(100)) / 100.0
}

/// Whether an object is a sound, which is a round button.
pub(super) fn is_sound(object: &Object) -> bool {
    matches!(&object.kind, ObjectKind::Media(media) if media.is_sound())
}

/// Whether an object is a movie in the text, which moves with it and has
/// handles only at the right and at the bottom.
pub(super) fn is_movie_in_text(object: &Object) -> bool {
    matches!(&object.kind, ObjectKind::Media(media) if !media.is_sound())
        && object.anchor == Anchor::InText
}

/// The button of a sound, which it is, with the ring of a selected one.
pub(super) fn sound_button(placed: &PlacedObject) -> Option<MediaButton> {
    is_sound(&placed.object).then(|| MediaButton {
        at: middle(placed),
        sound: Some(f64::from(
            placed.width.min(placed.height) / 2.0 * desk_render::SOUND_BUTTON,
        )),
        shows: None,
        progress: None,
    })
}

fn middle(placed: &PlacedObject) -> (f64, f64) {
    let (x, y) = placed.center();
    (f64::from(x), f64::from(y))
}

impl Player {
    /// The button of the movie or the sound as it plays: none for a movie
    /// that plays, or for a file that the player cannot read.
    pub(super) fn button(&self, placed: &PlacedObject) -> Option<MediaButton> {
        if placed.object.id != self.id {
            return sound_button(placed);
        }
        let playing = self.playing();
        if let Some(sound) = sound_button(placed) {
            let shows = match (playing, self.played.get()) {
                (true, _) => Some(Playing::Pause),
                (false, true) => Some(Playing::Play),
                (false, false) => None,
            };
            let (start, end) = span(&self.media.borrow(), &self.stream);
            let gone = (self.stream.timestamp() - start) as f64 / (end - start).max(1) as f64;
            return Some(MediaButton {
                shows,
                progress: shows.map(|_| gone.clamp(0.0, 1.0)),
                ..sound
            });
        }
        (!playing && self.stream.error().is_none()).then(|| MediaButton {
            at: middle(placed),
            sound: None,
            shows: Some(Playing::Play),
            progress: None,
        })
    }

    /// Whether it plays, or goes on playing once Rewind or Fast Forward is
    /// let go.
    fn playing(&self) -> bool {
        (self.held.get()).map_or(self.stream.is_playing(), |held| held.playing)
    }

    /// Plays it, once the player has read the file.
    fn play(&self) {
        self.poster.set(false);
        if !self.stream.is_prepared() {
            self.wanted.set(true);
            return;
        }
        self.played.set(true);
        let (start, end) = span(&self.media.borrow(), &self.stream);
        let at = self.stream.timestamp();
        if at < start || at >= end {
            self.stream.seek(start);
        }
        self.stream.play();
    }

    /// Goes back to its start, at its stop or at the end of the file, and
    /// plays again as it repeats.
    fn end(&self) {
        let (repeat, start) = {
            let media = self.media.borrow();
            (media.repeat, i64::from(media.start) * 1000)
        };
        if repeat == Repeat::None {
            self.stream.pause();
            self.stream.seek(start);
        } else {
            // Back and forth plays forward again, as GTK cannot play back.
            self.stream.seek(start);
            self.stream.play();
        }
    }
}

impl Drop for Player {
    fn drop(&mut self) {
        crate::media::let_go(&self.stream);
    }
}

impl TextEditor {
    /// The selected movie or sound, when one is selected alone.
    pub fn selected_media(&self) -> Option<(NodeId, Media)> {
        let state = self.state.borrow();
        let [id] = state.objects[..] else {
            return None;
        };
        match state.editor.document().objects().shown(id)?.kind {
            ObjectKind::Media(media) => Some((id, media)),
            _ => None,
        }
    }

    /// Has a player for the movie or the sound that is selected alone, set
    /// as it is now, and for no other.
    pub(super) fn follow_media(&self) {
        let selected = self.selected_media();
        let player = self.state.borrow().player.clone();
        let Some((id, media)) = selected else {
            self.stop_media();
            return;
        };
        let same = player.filter(|p| p.id == id && p.media.borrow().same_file(&media));
        let Some(player) = same else {
            self.stop_media();
            self.load_media(id, media);
            return;
        };
        let old = player.media.replace(media.clone());
        if old == media {
            return;
        }
        let stream = &player.stream;
        stream.set_volume(volume(&media));
        if !stream.is_playing() {
            if old.start != media.start && stream.is_prepared() {
                stream.seek(i64::from(media.start) * 1000);
            }
            if old.poster != media.poster {
                player.poster.set(true);
            }
        }
        self.show_player();
    }

    /// Stops the movie or the sound, which shows as its page draws it.
    fn stop_media(&self) {
        let player = self.state.borrow_mut().player.take();
        if player.is_some() {
            drop(player);
            self.show_player();
        }
    }

    /// Makes the player of a movie or a sound, which stands at its start.
    fn load_media(&self, id: NodeId, media: Media) {
        let Some(stream) = crate::media::stream_of(&media) else {
            return;
        };
        stream.set_volume(volume(&media));
        // The player of a stream, while it is of what is selected.
        let weak = Rc::new(self.downgrade());
        let of = move |stream: &gtk::MediaFile| {
            let this = weak.upgrade()?;
            let player = this.state.borrow().player.clone()?;
            (player.stream == *stream).then_some((this, player))
        };
        let own = of.clone();
        stream.connect_prepared_notify(move |stream| {
            if let Some((_, player)) = own(stream).filter(|_| stream.is_prepared()) {
                stream.seek(i64::from(player.media.borrow().start) * 1000);
                if player.wanted.get() {
                    player.play();
                }
            }
        });
        let own = of.clone();
        stream.connect_timestamp_notify(move |stream| {
            let Some((this, player)) = own(stream) else {
                return;
            };
            let (sound, stop) = {
                let media = player.media.borrow();
                (media.is_sound(), media.stop)
            };
            if stream.is_playing()
                && stop.is_some_and(|stop| stream.timestamp() >= i64::from(stop) * 1000)
            {
                player.end();
            }
            // How much of a sound has played shows on its button.
            if sound {
                this.show_objects();
            }
        });
        let own = of.clone();
        stream.connect_ended_notify(move |stream| {
            if let Some((_, player)) = own(stream).filter(|_| stream.is_ended()) {
                player.end();
            }
        });
        // Its button and those of the Inspector show whether it plays.
        let told = move |stream: &gtk::MediaFile| {
            if let Some((this, _)) = of(stream) {
                this.show_objects();
                this.selection_changed();
            }
        };
        stream.connect_playing_notify(told.clone());
        stream.connect_error_notify(told);
        self.state.borrow_mut().player = Some(Rc::new(Player {
            id,
            media: RefCell::new(media),
            stream,
            wanted: Cell::new(false),
            played: Cell::new(false),
            poster: Cell::new(false),
            held: Cell::new(None),
        }));
        self.show_player();
    }

    /// Shows the frames of the selected movie in its place, under what its
    /// page draws over it.
    pub(super) fn show_player(&self) {
        let shown = {
            let state = self.state.borrow();
            state.player.as_ref().and_then(|player| {
                if player.media.borrow().is_sound() || player.poster.get() {
                    return None;
                }
                let layout = Self::main_layout(&state);
                let (page, placed) = find(layout, player.id)?;
                let (w, h) = (placed.width, placed.height);
                let corner = |x: f32, y: f32| {
                    let x = if placed.object.flip_horizontal {
                        w - x
                    } else {
                        x
                    };
                    let y = if placed.object.flip_vertical {
                        h - y
                    } else {
                        y
                    };
                    let (x, y) = placed.to_page(x, y);
                    (f64::from(x), f64::from(y))
                };
                let mark = PlayerMark {
                    page,
                    corners: [corner(0.0, 0.0), corner(w, 0.0), corner(0.0, h)],
                    // shortcut: the poster shows through a pale movie, when that is noticed
                    opacity: f64::from(placed.object.style.opacity.min(100)) / 100.0,
                    over: DisplayList::over(layout, layout.pages.get(page)?, player.id)?,
                };
                Some((player.stream.clone(), mark))
            })
        };
        self.view
            .set_player(shown.as_ref().map(|(stream, mark)| (stream, mark.clone())));
        self.show_objects();
    }

    /// Whether the selected movie or sound plays; none when the player
    /// cannot read it.
    pub fn media_playing(&self) -> Option<bool> {
        let state = self.state.borrow();
        let player = state.player.as_ref()?;
        (player.stream.error().is_none()).then(|| player.playing())
    }

    /// Plays the movie or the sound `id` in its place, and selects it.
    /// Returns whether the object is one.
    pub(super) fn play_media(&self, id: NodeId) -> bool {
        if !matches!(self.object_by_id(id).kind, ObjectKind::Media(_)) {
            return false;
        }
        if self.selected_objects() != [id] {
            self.select_objects(vec![id]);
        }
        let player = self.state.borrow().player.clone();
        if let Some(player) = player {
            player.play();
            self.show_player();
        }
        true
    }

    /// Plays the selected movie or sound, or pauses it, as the button of the
    /// Inspector does.
    pub fn toggle_media(&self) {
        let player = self.state.borrow().player.clone();
        let Some(player) = player else { return };
        if player.stream.is_playing() {
            player.stream.pause();
        } else {
            self.play_media(player.id);
        }
    }

    /// The pointer holds Rewind, or Fast Forward: it goes back, or on, until
    /// it is let go, and then plays if it played. A click, which is let go
    /// at once, goes nowhere, as in iWork 16.0 (D-153).
    pub fn hold_media(&self, forward: bool) {
        self.let_media_go();
        let player = self.state.borrow().player.clone();
        let Some(player) = player.filter(|p| p.stream.is_prepared()) else {
            return;
        };
        let held = Held {
            forward,
            since: glib::monotonic_time(),
            from: player.stream.timestamp(),
            playing: player.stream.is_playing(),
        };
        player.held.set(Some(held));
        let (editor, player) = (self.downgrade(), Rc::downgrade(&player));
        glib::timeout_add_local(HELD_STEP, move || {
            let (Some(this), Some(player)) = (editor.upgrade(), player.upgrade()) else {
                return glib::ControlFlow::Break;
            };
            if player.held.get() != Some(held) {
                return glib::ControlFlow::Break;
            }
            let gone = glib::monotonic_time() - held.since;
            if gone < HELD_AFTER || player.stream.is_seeking() {
                return glib::ControlFlow::Continue;
            }
            if player.stream.is_playing() {
                player.stream.pause();
            }
            let by = gone * HELD_SPEED;
            this.seek_media(&player, held.from + if held.forward { by } else { -by });
            glib::ControlFlow::Continue
        });
    }

    /// Lets Rewind, or Fast Forward, go.
    pub fn let_media_go(&self) {
        let player = self.state.borrow().player.clone();
        let Some(player) = player else { return };
        if player.held.take().is_some_and(|held| held.playing) && !player.stream.is_playing() {
            player.play();
        }
    }

    /// Goes to a time of a movie or a sound, no farther than its start or
    /// its stop, in microseconds.
    fn seek_media(&self, player: &Player, to: i64) {
        let (start, end) = span(&player.media.borrow(), &player.stream);
        player.stream.seek(to.clamp(start, end.max(start)));
        player.poster.set(false);
        self.show_player();
    }

    /// Rewind and Fast Forward with the keyboard: goes five seconds back, or
    /// on, and no farther than its start or its stop (D-138).
    pub fn skip_media(&self, forward: bool) {
        let player = self.state.borrow().player.clone();
        let Some(player) = player.filter(|p| p.stream.is_prepared()) else {
            return;
        };
        let by = if forward { SKIP } else { -SKIP } * 1000;
        self.seek_media(&player, player.stream.timestamp() + by);
    }

    /// Answers a press on the round button of the selected movie by playing
    /// it; returns whether the press was on it.
    pub(super) fn press_media_button(&self, page: usize, x: f32, y: f32) -> bool {
        if !self.on_media_button(page, x, y) {
            return false;
        }
        self.toggle_media();
        true
    }

    /// Whether a point of a page is on the round button of the selected
    /// movie, and not on one of its handles.
    pub(super) fn on_media_button(&self, page: usize, x: f32, y: f32) -> bool {
        let scale = self.view.scale();
        let state = self.state.borrow();
        let Some(player) = &state.player else {
            return false;
        };
        let Some((on, placed)) = find(&state.layout, player.id).filter(|(on, _)| *on == page)
        else {
            return false;
        };
        let button = player.button(&placed).filter(|b| b.sound.is_none());
        let near = |(ax, ay): (f32, f32), reach: f64| {
            f64::from((ax - x).abs().max((ay - y).abs())) <= reach / scale
        };
        on == page
            && button.is_some_and(|button| {
                let (dx, dy) = (button.at.0 - f64::from(x), button.at.1 - f64::from(y));
                dx.hypot(dy) <= MOVIE_BUTTON / scale
            })
            && !handles(&placed).iter().any(|(_, at)| near(*at, REACH))
    }

    /// Whether a press on a selected movie or sound has moved so little that
    /// it is a click still, and drags nothing.
    pub(super) fn holds_media_click(&self, (dx, dy): (f64, f64)) -> bool {
        if self.state.borrow().media_click.is_none() {
            return false;
        }
        let dragged = (self.view.area()).drag_check_threshold(0, 0, dx as i32, dy as i32);
        if dragged {
            self.state.borrow_mut().media_click = None;
        }
        !dragged
    }

    /// Ends a click on a movie or a sound that was selected: a sound plays
    /// or pauses, and a movie that plays pauses.
    pub(super) fn end_media_click(&self) {
        let Some(id) = self.state.borrow_mut().media_click.take() else {
            return;
        };
        let sound = is_sound(&self.object_by_id(id));
        if self.selected_objects() == [id] && (sound || self.media_playing() == Some(true)) {
            self.toggle_media();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::optimize::tests::{made, wait};
    use crate::view::DocumentView;
    use desk_model::{Document, Frame};
    use gtk::gdk::ModifierType;

    /// A movie of two seconds, which starts after half a second.
    fn movie() -> Media {
        let bytes = made(
            "videotestsrc num-buffers=30 ! video/x-raw,width=64,height=48,framerate=15/1 \
             ! jpegenc ! qtmux",
            "mov",
        );
        let mut media = Media::from_bytes(bytes).unwrap();
        media.start = 500;
        media
    }

    /// A sound of two seconds.
    fn sound() -> Media {
        let bytes = made(
            "audiotestsrc num-buffers=88 samplesperbuffer=1000 ! audio/x-raw,rate=44100 ! wavenc",
            "wav",
        );
        Media::from_bytes(bytes).unwrap()
    }

    fn each_kind(test: fn(&TextEditor)) {
        crate::with_gtk(move || {
            // On a page, on a sheet and on a slide.
            for document in [
                Document::new_word_processing(),
                Document::new_spreadsheet("Sheet", "Table"),
                Document::new_presentation(),
            ] {
                test(&TextEditor::new(&DocumentView::new(), document));
            }
        });
    }

    /// Puts a movie or a sound on the page, 200 by 150 points.
    fn put(editor: &TextEditor, media: Media) -> NodeId {
        editor.insert_media(media, None);
        let id = editor.selected_objects()[0];
        editor.change_objects("Size", &[id], |object, _| {
            object.frame = Frame::from_pt(100.0, 100.0, 200.0, 150.0);
        });
        id
    }

    fn button(editor: &TextEditor) -> Option<MediaButton> {
        editor.view.object_marks().last()?.button
    }

    /// A press and a release at a point of the frame, from 0 to 1.
    fn click(editor: &TextEditor, id: NodeId, (x, y): (f32, f32), moved: (f64, f64)) {
        let (page, at) = {
            let state = editor.state.borrow();
            let (page, placed) = find(&state.layout, id).unwrap();
            (page, placed.to_page(placed.width * x, placed.height * y))
        };
        let (x, y) = (editor.view)
            .to_area(page, f64::from(at.0), f64::from(at.1))
            .unwrap();
        assert!(editor.press_object(1, x, y, ModifierType::empty()));
        editor.holds_media_click(moved);
        editor.end_object_drag();
        editor.end_media_click();
    }

    fn at(editor: &TextEditor) -> i64 {
        let state = editor.state.borrow();
        state.player.as_ref().unwrap().stream.timestamp() / 1000
    }

    /// T165, S114.
    #[test]
    fn b124_media_ac9_to_ac12_t165_s114_a_movie_plays_in_its_place() {
        each_kind(|editor| {
            let id = put(editor, movie());
            wait(|| editor.media_playing().is_some() && at(editor) == 500);
            let steps = editor.state.borrow().editor.recorded();
            let shown = button(editor).unwrap();
            assert_eq!((shown.sound, shown.shows), (None, Some(Playing::Play)));
            assert_eq!(shown.at, (200.0, 175.0));
            // Its frames are over the page, where it is.
            let corners = [(100.0, 100.0), (300.0, 100.0), (100.0, 250.0)];
            assert_eq!(editor.view.player().unwrap().corners, corners);

            // Off the button a click only selects it; on it, it plays, and a
            // click anywhere on it pauses it.
            click(editor, id, (0.2, 0.2), (0.0, 0.0));
            assert_eq!(editor.media_playing(), Some(false));
            click(editor, id, (0.5, 0.5), (0.0, 0.0));
            assert_eq!(editor.media_playing(), Some(true));
            assert_eq!(button(editor), None);
            wait(|| at(editor) > 700);
            click(editor, id, (0.2, 0.2), (0.0, 0.0));
            assert_eq!(editor.media_playing(), Some(false));
            assert!(button(editor).is_some() && at(editor) > 700);

            // A click on Rewind goes nowhere. Held, it goes back twice as
            // fast as it plays, and plays on after when it played.
            let from = at(editor);
            editor.hold_media(false);
            editor.let_media_go();
            assert_eq!(at(editor), from);
            editor.hold_media(true);
            wait(|| at(editor) > from + 550);
            assert_eq!(editor.media_playing(), Some(false));
            editor.let_media_go();
            assert_eq!(editor.media_playing(), Some(false));
            editor.toggle_media();
            editor.hold_media(false);
            wait(|| at(editor) == 500);
            assert_eq!(editor.media_playing(), Some(true));
            assert_eq!(button(editor), None);
            editor.let_media_go();
            wait(|| at(editor) > 600);
            assert_eq!(editor.media_playing(), Some(true));
            editor.toggle_media();

            // Rewind and Fast Forward stay between the start and the end.
            editor.skip_media(false);
            wait(|| at(editor) == 500);
            editor.skip_media(true);
            wait(|| at(editor) > 1_800);
            // At its end it goes back to its start, without repeating.
            editor.toggle_media();
            wait(|| editor.media_playing() == Some(false) && at(editor) == 500);
            assert_eq!(editor.state.borrow().editor.recorded(), steps);

            // Another poster frame shows until it plays.
            editor.change_media("Poster Frame", |media| {
                media.poster = Some(desk_model::Picture::from_png(tiny()).unwrap());
            });
            assert!(editor.view.player().is_none() && button(editor).is_some());
            editor.toggle_media();
            assert!(editor.view.player().is_some());
            // It stops when it is not selected any more.
            editor.select_objects(Vec::new());
            assert_eq!(editor.media_playing(), None);
            assert!(editor.view.player().is_none());
        });
    }

    /// An image of one pixel, by its start.
    fn tiny() -> Vec<u8> {
        let mut png = b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR".to_vec();
        png.extend([0, 0, 0, 1, 0, 0, 0, 1]);
        png
    }

    #[test]
    fn b124_media_ac10_a_movie_plays_turned_and_under_what_is_over_it() {
        each_kind(|editor| {
            let id = put(editor, movie());
            let over = || editor.view.player().unwrap().over.items.len();
            let alone = over();
            editor.insert_shape(crate::editing::NewShape::Ellipse);
            editor.select_objects(vec![id]);
            assert_eq!(over(), alone + 1, "the shape is drawn over the movie");
            editor.change_objects("Turn", &[id], |object, _| {
                object.rotation = 9_000;
                object.flip_horizontal = true;
                object.style.opacity = 40;
            });
            let player = editor.view.player().unwrap();
            let near = |(x, y): (f64, f64)| (x.round(), y.round());
            // Turned a quarter to the left, and its left side at the right.
            assert_eq!(
                player.corners.map(near),
                [(125.0, 75.0), (125.0, 275.0), (275.0, 75.0)]
            );
            assert_eq!(player.opacity, 0.4);
            // In a group, what is over it there is drawn over it too.
            let all: Vec<NodeId> = {
                let state = editor.state.borrow();
                let laid = &state.layout.pages[0].objects;
                laid.iter().map(|o| o.object.id).collect()
            };
            editor.select_objects(all[all.len() - 2..].to_vec());
            editor.group_objects();
            editor.select_objects(vec![id]);
            assert_eq!(
                over(),
                alone + 1,
                "the shape of the group is over the movie"
            );
        });
    }

    /// T165, S115.
    #[test]
    fn b124_media_ac13_t165_s115_a_sound_is_a_button_that_plays_it() {
        each_kind(|editor| {
            let id = put(editor, sound());
            let marks = editor.view.object_marks();
            assert!(marks[0].handles.is_empty() && marks[0].outline.is_empty());
            let shows = || button(editor).unwrap().shows;
            assert_eq!((button(editor).unwrap().sound, shows()), (Some(60.0), None));
            wait(|| editor.media_playing().is_some());

            assert_eq!(button(editor).unwrap().progress, None);
            click(editor, id, (0.5, 0.5), (0.0, 0.0));
            wait(|| shows() == Some(Playing::Pause) && at(editor) > 100);
            click(editor, id, (0.5, 0.5), (1.0, 1.0));
            assert_eq!(shows(), Some(Playing::Play));
            // Its edge shows how much has played.
            let progress = button(editor).unwrap().progress.unwrap();
            assert!(progress > 0.04 && progress < 1.0, "{progress}");
            // A drag moves it, and it does not play.
            click(editor, id, (0.5, 0.5), (90.0, 0.0));
            assert_eq!(shows(), Some(Playing::Play));
            // The first click on one that is not selected selects it.
            editor.select_objects(Vec::new());
            click(editor, id, (0.5, 0.5), (0.0, 0.0));
            assert_eq!((editor.selected_objects(), shows()), (vec![id], None));
        });
    }

    #[test]
    fn b124_media_ac14_a_movie_in_the_text_has_three_handles() {
        crate::with_gtk(|| {
            let editor = TextEditor::new(&DocumentView::new(), Document::new_word_processing());
            put(&editor, movie());
            let handles = || editor.view.object_marks()[0].handles.len();
            assert_eq!(handles(), 8);
            editor.set_objects_inline(true);
            assert_eq!(handles(), 3);
        });
    }
}

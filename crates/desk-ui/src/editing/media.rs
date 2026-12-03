// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Movies and sounds on the page (OBJ-18, OBJ-19): put there from a
//! file, played with a double click or the QuickTime inspector, and
//! given another poster frame.

use desk_model::{Anchor, Media, NodeId, Object, ObjectKind};
use gtk::prelude::*;
use gtk::{gdk, gio};

use super::TextEditor;
use super::objects::find;

/// What Reduce File Size does to the document (W029, OBJ-05, OBJ-20).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Reduction {
    /// Pictures made no larger than their frames show them.
    pub images: bool,
    /// The parts of movies and sounds before their start and after their
    /// stop taken out.
    pub trimmed: bool,
    /// Movies coded again in this quality, or kept as they are.
    pub movies: Option<crate::optimize::Quality>,
}

/// The object with its pictures made smaller and its movies and sounds
/// trimmed, as `reduction` asks, inside groups too; whether it changed.
fn reduce_object(object: &mut Object, reduction: Reduction) -> bool {
    match &object.kind {
        ObjectKind::Image(picture) if reduction.images => {
            let size = (object.frame.width.to_pt(), object.frame.height.to_pt());
            let Some(reduced) = desk_render::reduced_picture(picture, object.picture.mask, size)
            else {
                return false;
            };
            object.kind = ObjectKind::Image(reduced);
            // All of the picture shows now, still in the shape of its mask.
            object.picture.mask = object
                .picture
                .mask_shape
                .is_some()
                .then(|| crate::picture_pane::whole_mask(object.frame));
            true
        }
        ObjectKind::Media(media) if reduction.trimmed => match media.reduced() {
            Some(reduced) => {
                object.kind = ObjectKind::Media(reduced);
                true
            }
            None => false,
        },
        ObjectKind::Group(objects) => {
            let mut objects = objects.to_vec();
            let mut changed = false;
            for inner in &mut objects {
                changed |= reduce_object(inner, reduction);
            }
            if changed {
                object.kind = ObjectKind::Group(objects.into());
            }
            changed
        }
        _ => false,
    }
}

/// Whether the object is or holds a picture, a movie or a sound.
fn holds_media(object: &Object) -> bool {
    match &object.kind {
        ObjectKind::Image(_) | ObjectKind::Media(_) => true,
        ObjectKind::Group(objects) => objects.iter().any(holds_media),
        _ => false,
    }
}

/// How large a sound stands on the page, as a speaker, in points.
const SPEAKER: f64 = 48.0;

/// How large a movie without a poster frame stands on the page.
const MOVIE: (f64, f64) = (320.0, 240.0);

/// The size of a movie or a sound on the page, within `room`.
pub(super) fn media_size(media: &Media, room: (f64, f64)) -> (f64, f64) {
    if media.is_sound() {
        return (SPEAKER, SPEAKER);
    }
    let (w, h) = media
        .poster
        .as_ref()
        .map_or(MOVIE, |p| (f64::from(p.width()), f64::from(p.height())));
    let fit = (room.0 / w).min(room.1 / h).min(1.0);
    (w * fit, h * fit)
}

impl TextEditor {
    /// Puts a movie or a sound on a page, centered on `at` or in the
    /// middle of the page shown, and selects it (OBJ-18).
    pub fn insert_media(&self, media: Media, at: Option<(usize, f64, f64)>) {
        let (page, frame) = self.placed_frame(|room| media_size(&media, room), at);
        self.leave_story(None);
        let selection = self.selection();
        let name = if media.is_sound() {
            "Insert Sound"
        } else {
            "Insert Movie"
        };
        let result = self.state.borrow_mut().editor.edit(name, |edit| {
            let id = edit.new_id();
            let mut object = Object::new(id, ObjectKind::Media(media), frame);
            object.anchor = Anchor::Page(page as u32);
            edit.add_object(object)?;
            Ok(id)
        });
        match result {
            Ok(id) => {
                self.select_new_object(selection, id);
                // Made smaller once it is in, as the preference asks (W119).
                if crate::preferences::get().optimize_media {
                    self.optimize_media(id, |_| {});
                }
            }
            Err(error) => gtk::glib::g_warning!("desk", "cannot insert: {error}"),
        }
    }

    /// Optimizes the movie or sound `id`, as Optimize for iPhone and iPad
    /// of Pages 15.4 (W119): its file is replaced by a smaller one once
    /// that is made, unless it was changed meanwhile. `done` is told
    /// whether it was.
    fn optimize_media(&self, id: NodeId, done: impl FnOnce(bool) + 'static) {
        self.optimize_media_as(id, crate::optimize::Quality::PHONE, "Optimize Media", done);
    }

    /// Codes the movie or sound `id` again in `quality`, as
    /// [`Self::optimize_media`] does, naming the change `name`.
    fn optimize_media_as(
        &self,
        id: NodeId,
        quality: crate::optimize::Quality,
        name: &'static str,
        done: impl FnOnce(bool) + 'static,
    ) {
        let Some(Object {
            kind: ObjectKind::Media(media),
            ..
        }) = self
            .state
            .borrow()
            .editor
            .document()
            .objects()
            .get(id)
            .cloned()
        else {
            done(false);
            return;
        };
        let weak = self.downgrade();
        crate::optimize::optimize_with(&media.clone(), quality, move |optimized| {
            let (Some(this), Some(optimized)) = (weak.upgrade(), optimized) else {
                done(false);
                return;
            };
            // Not when the file was changed or the object went meanwhile.
            let unchanged = matches!(
                this.state.borrow().editor.document().objects().get(id),
                Some(Object { kind: ObjectKind::Media(now), .. }) if now.same_file(&media)
            );
            if !unchanged {
                done(false);
                return;
            }
            let data = optimized.shared_data();
            let kept = this.reduce_objects(name, &[id], |object| {
                if let ObjectKind::Media(now) = &mut object.kind
                    && let Some(new) = now.with_data(data.clone())
                {
                    *now = new;
                    return true;
                }
                false
            });
            let replaced = !kept.is_empty();
            done(replaced);
        });
    }

    /// Changes the objects `ids`, selected or not, as one change named
    /// `name`, keeping the selection: `change` says whether it changed
    /// one. Returns those it changed; a locked object is left as it is.
    fn reduce_objects(
        &self,
        name: &str,
        ids: &[NodeId],
        mut change: impl FnMut(&mut Object) -> bool,
    ) -> Vec<NodeId> {
        if ids.is_empty() {
            return Vec::new();
        }
        let selection = self.selection();
        let depth = self.state.borrow().editor.recorded();
        let mut changed = Vec::new();
        let result = self.state.borrow_mut().editor.edit(name, |edit| {
            for &id in ids {
                let Some(before) = edit.document().objects().get(id).cloned() else {
                    continue;
                };
                if before.locked {
                    continue;
                }
                let mut object = before.clone();
                if change(&mut object) {
                    super::objects::refresh_contour(&mut object, &before);
                    edit.replace_object(object)?;
                    changed.push(id);
                }
            }
            Ok(())
        });
        self.state.borrow_mut().typing = false;
        match result {
            Ok(()) if self.state.borrow().editor.recorded() > depth => {
                {
                    let mut state = self.state.borrow_mut();
                    let action = state.next_action;
                    state.next_action += 1;
                    state.undo.push((selection, selection, action));
                    state.redo.clear();
                }
                self.after_change(selection);
                changed
            }
            Ok(()) => Vec::new(),
            Err(error) => {
                gtk::glib::g_warning!("desk", "cannot reduce: {error}");
                Vec::new()
            }
        }
    }

    /// Optimizes the selected movie or sound, as the Movie tab does
    /// (W119).
    pub fn optimize_selected_media(&self, done: impl FnOnce(bool) + 'static) {
        match self.selected_objects()[..] {
            [id] => self.optimize_media(id, done),
            _ => done(false),
        }
    }

    /// Whether the document has a picture, a movie or a sound, which
    /// Reduce File Size could make smaller (W029).
    pub fn has_media(&self) -> bool {
        self.state
            .borrow()
            .editor
            .document()
            .objects()
            .iter()
            .any(holds_media)
    }

    /// Makes the pictures, movies and sounds of the document smaller, as
    /// File > Reduce File Size of Pages 15.4 does (W029): pictures and
    /// trimmed parts at once, as one change, and then each movie coded
    /// again as its file is made. `done` is told how many objects were
    /// made smaller, once the last movie is.
    pub fn reduce_file_size(&self, reduction: Reduction, done: impl FnOnce(usize) + 'static) {
        let (changing, movies): (Vec<NodeId>, Vec<NodeId>) = {
            let state = self.state.borrow();
            let objects = state.editor.document().objects();
            let changing = objects
                .iter()
                .filter(|object| reduce_object(&mut (*object).clone(), reduction))
                .map(|object| object.id)
                .collect();
            let movies = objects
                .iter()
                .filter(|object| {
                    reduction.movies.is_some()
                        && matches!(&object.kind, ObjectKind::Media(media)
                            if !media.is_sound() && crate::optimize::optimizable(media))
                })
                .map(|object| object.id)
                .collect();
            (changing, movies)
        };
        // Each object counts once, trimmed and coded again too.
        let reduced: std::rc::Rc<std::cell::RefCell<std::collections::HashSet<NodeId>>> =
            std::rc::Rc::new(std::cell::RefCell::new(
                self.reduce_objects("Reduce File Size", &changing, |object| {
                    reduce_object(object, reduction)
                })
                .into_iter()
                .collect(),
            ));
        let Some(quality) = reduction.movies.filter(|_| !movies.is_empty()) else {
            done(reduced.borrow().len());
            return;
        };
        // Told once every movie is made, or is left as it was.
        let left = std::rc::Rc::new(std::cell::Cell::new(movies.len()));
        let done = std::rc::Rc::new(std::cell::RefCell::new(Some(done)));
        for id in movies {
            let (reduced, left, done) = (reduced.clone(), left.clone(), done.clone());
            self.optimize_media_as(id, quality, "Reduce File Size", move |replaced| {
                if replaced {
                    reduced.borrow_mut().insert(id);
                }
                left.set(left.get() - 1);
                if left.get() == 0
                    && let Some(done) = done.borrow_mut().take()
                {
                    done(reduced.borrow().len());
                }
            });
        }
    }

    /// Puts the picture, movie or sound of a file on a page, centered on
    /// `at` or in the middle of the page shown (OBJ-01, OBJ-18). Returns
    /// false when the file is none that Desk reads.
    pub fn insert_file(&self, file: &gio::File, at: Option<(usize, f64, f64)>) -> bool {
        // A 3D model is a zip, which no movie or picture is (W116).
        if let Some(model) = crate::bullet_pictures::model_from_file(file) {
            self.insert_model(model, at);
            return true;
        }
        if let Some(media) = crate::bullet_pictures::media_from_file(file) {
            // A movie stands for itself with its first frame.
            let weak = self.downgrade();
            crate::media::probe(&media.clone(), 0, move |poster, duration| {
                let mut media = media;
                media.poster = poster;
                media.duration = duration;
                if let Some(this) = weak.upgrade() {
                    this.insert_media(media, at);
                }
            });
            return true;
        }
        match crate::bullet_pictures::document_picture_from_file(file) {
            Some(picture) => {
                self.insert_picture_at(picture, at);
                true
            }
            None => false,
        }
    }

    /// Takes files dropped on the pages, from the file manager or the
    /// Media Browser, where they are dropped (OBJ-02, INT-14).
    pub(super) fn connect_drop(&self) {
        let drop = gtk::DropTarget::new(gdk::FileList::static_type(), gdk::DragAction::COPY);
        let weak = self.downgrade();
        drop.connect_drop(move |_, value, x, y| {
            let (Some(this), Ok(files)) = (weak.upgrade(), value.get::<gdk::FileList>()) else {
                return false;
            };
            // A card dropped on a merge field fills the fields (MAL-02,
            // MAL-03).
            if let [file] = &files.files()[..]
                && this.drop_card(file, x, y)
            {
                return true;
            }
            // Pictures dropped on an image gallery go into it (W111).
            if this.drop_on_gallery(&files.files(), x, y) {
                return true;
            }
            let at = this.view.page_at(x, y);
            let mut used = false;
            for (i, file) in files.files().iter().enumerate() {
                // Each a little lower and to the right of the one before.
                let at = at.map(|(page, x, y)| (page, x + 18.0 * i as f64, y + 18.0 * i as f64));
                used |= this.insert_file(file, at);
            }
            used
        });
        self.attach(drop);
    }

    /// Plays a movie or a sound where it is on the page (OBJ-19).
    /// Returns whether the object is one.
    pub(super) fn play_media(&self, id: NodeId) -> bool {
        let (media, size) = {
            let state = self.state.borrow();
            let Some((page, placed)) = find(&state.layout, id) else {
                return false;
            };
            let ObjectKind::Media(media) = &placed.object.kind else {
                return false;
            };
            let (x, y, w, h) = (
                f64::from(placed.x),
                f64::from(placed.y),
                f64::from(placed.width),
                f64::from(placed.height),
            );
            let Some((_, _, width, height)) = self.view.to_area_rect(page, (x, y), (x + w, y + h))
            else {
                return true;
            };
            // As large as it shows on the page.
            let size = (width.round() as i32, height.round() as i32);
            (media.clone(), size)
        };
        crate::media::play(self.view.area(), size, &media);
        true
    }

    /// Plays the selected movie or sound, as the QuickTime inspector
    /// does.
    pub fn play_selected_media(&self) {
        if let [id] = self.selected_objects()[..] {
            self.play_media(id);
        }
    }

    /// Takes the poster frame of the selected movie at `at` milliseconds,
    /// once the player has found it.
    pub fn set_poster_time(&self, at: u32) {
        let [id] = self.selected_objects()[..] else {
            return;
        };
        let Some(Object {
            kind: ObjectKind::Media(media),
            ..
        }) = self
            .state
            .borrow()
            .editor
            .document()
            .objects()
            .get(id)
            .cloned()
        else {
            return;
        };
        let weak = self.downgrade();
        crate::media::probe(&media, at, move |poster, _| {
            let Some(this) = weak.upgrade() else { return };
            if this.selected_objects() != [id] {
                return;
            }
            this.set_object("Poster Frame", move |object| {
                if let ObjectKind::Media(media) = &mut object.kind {
                    media.poster_time = at;
                    if poster.is_some() {
                        media.poster = poster;
                    }
                }
            });
        });
    }
}

/// The frame of an object whose file is replaced by one of `size`: as
/// wide as it was, from the same corner, and as high as the new file
/// shows at that width (B-089).
fn replaced_frame(frame: desk_model::Frame, size: (f64, f64)) -> desk_model::Frame {
    let (w, h) = size;
    if w <= 0.0 || h <= 0.0 || !w.is_finite() || !h.is_finite() {
        return frame;
    }
    desk_model::Frame {
        height: desk_model::Length::from_pt(frame.width.to_pt() * h / w),
        ..frame
    }
}

/// Where a picture of `size` lies to cover a frame, centered, from the
/// top left corner of the frame: none when it fills the frame as it is
/// (B-097).
fn covering_mask(frame: desk_model::Frame, size: (f64, f64)) -> Option<desk_model::Frame> {
    let (w, h) = size;
    let (fw, fh) = (frame.width.to_pt(), frame.height.to_pt());
    if w <= 0.0 || h <= 0.0 || !w.is_finite() || !h.is_finite() || fw <= 0.0 || fh <= 0.0 {
        return None;
    }
    let scale = (fw / w).max(fh / h);
    let (width, height) = (w * scale, h * scale);
    // Within a hundredth of a point, it fills the frame.
    if (width - fw).abs() < 0.01 && (height - fh).abs() < 0.01 {
        return None;
    }
    Some(desk_model::Frame {
        x: desk_model::Length::from_pt((fw - width) / 2.0),
        y: desk_model::Length::from_pt((fh - height) / 2.0),
        width: desk_model::Length::from_pt(width),
        height: desk_model::Length::from_pt(height),
    })
}

impl TextEditor {
    /// Changes the object `id` to take another file, as one change named
    /// Replace File: in the frame of the document, without the frame of
    /// the layout, which would bring back the old file (B-089).
    fn replace_file_of(&self, id: NodeId, change: impl FnOnce(&mut Object)) {
        let Some(before) = self.document().objects().get(id).cloned() else {
            return;
        };
        if before.locked {
            return;
        }
        let mut object = before.clone();
        change(&mut object);
        // A masked shape keeps its shape on the whole of the new picture.
        if object.picture.mask_shape.is_some() && object.picture.mask.is_none() {
            object.picture.mask = Some(crate::picture_pane::whole_mask(object.frame));
        }
        super::objects::refresh_contour(&mut object, &before);
        if object == before {
            return;
        }
        self.arrange_objects("Replace File", move |edit, _| {
            edit.replace_object(object)?;
            Ok(None)
        });
    }

    /// Replace of the Image tab of Pages 15.4 (B-089, B-097): the selected
    /// picture shows another in the same frame, with its wrap, style,
    /// adjustments and the shape of its mask; the new picture covers the
    /// frame, centered, and the frame masks what goes past it, as Pages
    /// 15.4 does. Instant Alpha and the part of the old picture that the
    /// mask showed go, and a tight wrap is traced again. One change to
    /// undo.
    pub fn replace_picture(&self, picture: desk_model::Picture) {
        let Some(info) = self.object_info() else {
            return;
        };
        if !matches!(info.object.kind, ObjectKind::Image(_)) {
            return;
        }
        let size = (f64::from(picture.width()), f64::from(picture.height()));
        self.replace_file_of(info.object.id, move |object| {
            object.kind = ObjectKind::Image(picture);
            object.picture.mask = covering_mask(object.frame, size);
            object.picture.alpha = Default::default();
            object.picture.alpha_kept = None;
        });
    }

    /// Replace of the Movie tab of Pages 15.4 (B-089): the selected movie
    /// or sound plays another file, in the same place, keeping how it
    /// repeats, its volume and its description; a movie is as wide as the
    /// movie it replaces and as high as the new one shows, a movie that
    /// replaces a sound takes the size it would be inserted with, and a
    /// sound is the size of a speaker. Its start, stop and poster frame
    /// are those of the new file. One change to undo, and the new file
    /// is optimized as an inserted one is.
    pub fn replace_media(&self, media: Media) {
        let Some(info) = self.object_info() else {
            return;
        };
        if !matches!(info.object.kind, ObjectKind::Media(_)) {
            return;
        }
        let id = info.object.id;
        let weak = self.downgrade();
        crate::media::probe(&media.clone(), 0, move |poster, duration| {
            let Some(this) = weak.upgrade() else {
                return;
            };
            let mut media = media;
            media.poster = poster;
            media.duration = duration;
            this.replace_file_of(id, move |object| {
                let ObjectKind::Media(old) = &object.kind else {
                    return;
                };
                let mut new = media;
                new.repeat = old.repeat;
                new.volume = old.volume;
                new.description = old.description.clone();
                let (width, height) = if new.is_sound() {
                    (SPEAKER, SPEAKER)
                } else if old.is_sound() {
                    media_size(&new, (MOVIE.0 * 1.5, MOVIE.1 * 1.5))
                } else {
                    let size = media_size(&new, (f64::MAX, f64::MAX));
                    let frame = replaced_frame(object.frame, size);
                    (frame.width.to_pt(), frame.height.to_pt())
                };
                object.frame = desk_model::Frame {
                    width: desk_model::Length::from_pt(width),
                    height: desk_model::Length::from_pt(height),
                    ..object.frame
                };
                object.kind = ObjectKind::Media(new);
            });
            if crate::preferences::get().optimize_media {
                this.optimize_media(id, |_| {});
            }
        });
    }

    /// Replace of the 3D Object tab of Pages 15.4 (B-089): the selected
    /// 3D object shows another model in the same frame, turned as it
    /// was and with its description. One change to undo.
    pub fn replace_model(&self, model: desk_model::Model3d) {
        let Some(info) = self.object_info() else {
            return;
        };
        if !matches!(info.object.kind, ObjectKind::Model(_)) {
            return;
        }
        self.replace_file_of(info.object.id, move |object| {
            let ObjectKind::Model(old) = &object.kind else {
                return;
            };
            let mut new = model;
            new.yaw = old.yaw;
            new.pitch = old.pitch;
            new.roll = old.roll;
            new.description = old.description.clone();
            new.moment = None;
            object.kind = ObjectKind::Model(new);
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn obj_18_sounds_stand_as_a_speaker_and_movies_as_their_poster() {
        let sound = Media::from_bytes(b"ID3\x04\0\0\0\0\0\0".to_vec()).unwrap();
        assert_eq!(media_size(&sound, (500.0, 500.0)), (SPEAKER, SPEAKER));
        let mut mov = vec![0, 0, 0, 20];
        mov.extend(b"ftypqt  ");
        let movie = Media::from_bytes(mov).unwrap();
        assert_eq!(media_size(&movie, (500.0, 500.0)), MOVIE);
        // Narrower room shrinks it, keeping its proportions.
        assert_eq!(media_size(&movie, (160.0, 500.0)), (160.0, 120.0));
    }

    /// A wave sound of `rate` samples a second for ten seconds.
    fn wave(rate: u32) -> Vec<u8> {
        let mut out = b"RIFF\0\0\0\0WAVEfmt ".to_vec();
        out.extend(16u32.to_le_bytes());
        out.extend(1u16.to_le_bytes());
        out.extend(1u16.to_le_bytes());
        out.extend(rate.to_le_bytes());
        out.extend((rate * 2).to_le_bytes());
        out.extend(2u16.to_le_bytes());
        out.extend(16u16.to_le_bytes());
        let samples: Vec<u8> = (0..rate * 10)
            .flat_map(|i| (i as u16).to_le_bytes())
            .collect();
        out.extend(b"data");
        out.extend((samples.len() as u32).to_le_bytes());
        out.extend(samples);
        let size = (out.len() - 8) as u32;
        out[4..8].copy_from_slice(&size.to_le_bytes());
        out
    }

    #[test]
    fn w029_reduce_file_size_takes_out_the_trimmed_parts() {
        crate::with_gtk(|| {
            let mut document = desk_model::Document::new_word_processing();
            let view = crate::view::DocumentView::new();
            let empty = TextEditor::new(&view, document.clone());
            assert!(!empty.has_media());
            let mut sound = Media::from_bytes(wave(1000)).unwrap();
            sound.start = 2_000;
            sound.stop = Some(5_000);
            let before = sound.data().len();
            let mut object = Object::new(
                document.new_id(),
                ObjectKind::Media(sound),
                desk_model::Frame::from_pt(10.0, 20.0, SPEAKER, SPEAKER),
            );
            object.anchor = Anchor::Page(0);
            let id = object.id;
            document
                .apply(desk_model::Op::InsertObject { index: 0, object })
                .unwrap();
            let view = crate::view::DocumentView::new();
            let editor = TextEditor::new(&view, document);
            assert!(editor.has_media());
            let reduced = std::rc::Rc::new(std::cell::Cell::new(None));
            let told = reduced.clone();
            editor.reduce_file_size(
                Reduction {
                    images: true,
                    trimmed: true,
                    movies: None,
                },
                move |n| told.set(Some(n)),
            );
            assert_eq!(reduced.get(), Some(1));
            let size =
                |editor: &TextEditor| match &editor.document().objects().get(id).unwrap().kind {
                    ObjectKind::Media(media) => media.data().len(),
                    _ => 0,
                };
            assert!(size(&editor) < before / 2);
            editor.undo();
            assert_eq!(size(&editor), before);
        });
    }

    #[test]
    fn b_089_replace_keeps_the_place_of_a_picture() {
        crate::with_gtk(|| {
            let png = |w: u32, h: u32| {
                let mut bytes = b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR".to_vec();
                bytes.extend_from_slice(&w.to_be_bytes());
                bytes.extend_from_slice(&h.to_be_bytes());
                desk_model::Picture::from_png(bytes).unwrap()
            };
            let mut document = desk_model::Document::new_word_processing();
            let mut object = Object::new(
                document.new_id(),
                ObjectKind::Image(png(100, 100)),
                desk_model::Frame::from_pt(10.0, 20.0, 200.0, 200.0),
            );
            object.anchor = Anchor::Page(0);
            object.wrap = desk_model::Wrap::AboveAndBelow;
            object.picture.mask = Some(desk_model::Frame::from_pt(-10.0, -10.0, 220.0, 220.0));
            object.picture.alpha = vec![desk_model::AlphaSeed {
                x: 1,
                y: 1,
                tolerance: 10,
            }]
            .into();
            let id = object.id;
            document
                .apply(desk_model::Op::InsertObject { index: 0, object })
                .unwrap();
            let view = crate::view::DocumentView::new();
            let editor = TextEditor::new(&view, document);
            editor.select_objects(vec![id]);
            editor.replace_picture(png(400, 100));
            let object = editor.document().objects().get(id).unwrap().clone();
            assert!(matches!(&object.kind, ObjectKind::Image(p) if p.width() == 400));
            // The same frame, which the new picture covers, centered and
            // masked, as in Pages 15.4 (B-097).
            assert_eq!(
                object.frame,
                desk_model::Frame::from_pt(10.0, 20.0, 200.0, 200.0)
            );
            assert_eq!(object.wrap, desk_model::Wrap::AboveAndBelow);
            assert_eq!(
                object.picture.mask,
                Some(desk_model::Frame::from_pt(-300.0, 0.0, 800.0, 200.0))
            );
            assert!(object.picture.alpha.is_empty());
            // A shape of a mask stays, the new picture under it.
            editor.mask_picture(crate::editing::NewShape::Ellipse);
            editor.replace_picture(png(100, 200));
            let object = editor.document().objects().get(id).unwrap().clone();
            assert!(object.picture.mask_shape.is_some());
            assert_eq!(
                object.picture.mask,
                Some(desk_model::Frame::from_pt(0.0, -100.0, 200.0, 400.0))
            );
            // A picture of the shape of the frame fills it, unmasked.
            assert_eq!(
                covering_mask(
                    desk_model::Frame::from_pt(0.0, 0.0, 200.0, 100.0),
                    (40.0, 20.0)
                ),
                None
            );
            editor.undo();
            editor.undo();
            // One change to undo.
            editor.undo();
            let object = editor.document().objects().get(id).unwrap().clone();
            assert!(matches!(&object.kind, ObjectKind::Image(p) if p.width() == 100));
            assert_eq!(object.frame.height, desk_model::Length::from_pt(200.0));
        });
    }
}

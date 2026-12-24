// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Reduce File Size, the same in the three apps (W029, T031, S031): the
//! pictures, movies and sounds of a document made smaller, with the size
//! that its file has and the one it would have.

use std::cell::{Cell, RefCell};
use std::collections::HashSet;
use std::rc::Rc;
use std::sync::Arc;
use std::task::{Poll, Waker};

use adw::prelude::*;
use desk_model::{Document, Edit, Media, ModelError, Object, ObjectKind, Picture};
use gtk::{gio, glib};

use crate::i18n::tr;
use crate::optimize::Quality;
use crate::preferences;

/// What Reduce File Size does to a document (OBJ-05, OBJ-20).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Reduction {
    /// Pictures made no larger than their frames show them.
    pub images: bool,
    /// The parts of movies and sounds before their start and after their
    /// stop taken out.
    pub trimmed: bool,
    /// Movies coded again in this quality, or kept as they are.
    pub movies: Option<Quality>,
}

/// The format that movies are made smaller in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MovieFormat {
    /// H.264, the most compatible.
    Compatible,
    /// HEVC, where the computer has its encoder.
    Efficient,
    /// The one that each movie has.
    Original,
}

/// The choices of the window, which are kept when a file is reduced and
/// not when the window is cancelled, as Pages 16.0 does (B-268).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Kept {
    pub images: bool,
    pub trimmed: bool,
    pub format: MovieFormat,
    /// Which of [`QUALITIES`].
    pub quality: u32,
}

impl Default for Kept {
    fn default() -> Self {
        Self {
            images: true,
            trimmed: true,
            format: MovieFormat::Compatible,
            quality: 1,
        }
    }
}

/// An object as it was, and made smaller.
pub struct Change {
    before: Object,
    after: Object,
}

/// The file of a movie or a sound, for the estimate of the size.
struct Clip {
    bytes: usize,
    /// How long it lasts, in milliseconds.
    length: u32,
    /// How large a movie shows, in pixels; none for a sound, and for a
    /// movie that cannot be coded again.
    size: Option<(i32, i32)>,
}

/// What the parts of a file weigh, in bytes: each pair is as they are, and
/// made smaller.
struct Weights {
    file: usize,
    images: [usize; 2],
    clips: [Vec<Clip>; 2],
}

/// Calls `visit` with the object and those of its groups.
fn visit_objects(object: &Object, visit: &mut impl FnMut(&Object)) {
    visit(object);
    if let ObjectKind::Group(objects) = &object.kind {
        for inner in objects.iter() {
            visit_objects(inner, visit);
        }
    }
}

/// Changes the object and those of its groups with `change`, which says
/// whether it changed one; returns whether any was.
fn change_objects(object: &mut Object, change: &mut impl FnMut(&mut Object) -> bool) -> bool {
    let ObjectKind::Group(objects) = &object.kind else {
        return change(object);
    };
    let mut objects = objects.to_vec();
    let mut changed = false;
    for inner in &mut objects {
        changed |= change_objects(inner, change);
    }
    if changed {
        object.kind = ObjectKind::Group(objects.into());
    }
    changed
}

/// Makes the picture, or the pictures of the gallery, no larger than the
/// frame shows them.
fn scale_down(object: &mut Object) -> bool {
    let size = (object.frame.width.to_pt(), object.frame.height.to_pt());
    match &object.kind {
        ObjectKind::Image(picture) => {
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
        ObjectKind::Gallery(gallery) => {
            let mut changed = false;
            let images = gallery
                .images
                .iter()
                .map(|image| {
                    let mut image = image.clone();
                    // Whole, as large as it shows: its place may change.
                    let (_, _, w, h) = image.place.area(&image.picture, size);
                    if let Some(reduced) =
                        desk_render::reduced_picture(&image.picture, None, (w, h))
                    {
                        image.picture = reduced;
                        changed = true;
                    }
                    image
                })
                .collect();
            if changed {
                object.kind = ObjectKind::Gallery(Arc::new(desk_model::Gallery {
                    images,
                    ..(**gallery).clone()
                }));
            }
            changed
        }
        _ => false,
    }
}

/// Takes out of a movie or a sound what comes before its start and after
/// its stop.
fn trim(object: &mut Object) -> bool {
    let ObjectKind::Media(media) = &object.kind else {
        return false;
    };
    let Some(reduced) = media.reduced() else {
        return false;
    };
    object.kind = ObjectKind::Media(reduced);
    true
}

/// Whether the document has a picture, a movie or a sound, which could be
/// made smaller.
pub fn has_media(document: &Document) -> bool {
    let mut found = false;
    for object in document.objects().iter() {
        visit_objects(object, &mut |object| {
            found |= match &object.kind {
                ObjectKind::Image(_) | ObjectKind::Media(_) => true,
                ObjectKind::Gallery(gallery) => !gallery.images.is_empty(),
                _ => false,
            };
        });
    }
    found
}

/// The objects of the document that can change: a locked one is left as
/// it is.
fn unlocked(document: &Document) -> Vec<Object> {
    document
        .objects()
        .iter()
        .filter(|object| !object.locked)
        .cloned()
        .collect()
}

impl Clip {
    fn new(media: &Media) -> Self {
        // A poster frame is as large as its movie, up to its own limit:
        // past it, the movie is taken as larger than any quality.
        let size = media.poster.as_ref().map_or((1920.0, 1080.0), |p| {
            (f64::from(p.width()), f64::from(p.height()))
        });
        let scale = if size.0.max(size.1) >= crate::media::POSTER_SIDE {
            3.0
        } else {
            1.0
        };
        Self {
            bytes: media.data().len(),
            length: media.duration.unwrap_or(0),
            size: (!media.is_sound() && crate::optimize::optimizable(media))
                .then_some(((size.0 * scale) as i32, (size.1 * scale) as i32)),
        }
    }

    /// The bytes it would have in `quality`, which are those it has when
    /// it would not come out smaller.
    fn coded(&self, quality: Option<Quality>) -> usize {
        quality
            .zip(self.size)
            .filter(|_| self.length > 0)
            .and_then(|(quality, size)| quality.smaller(size, self.length, self.bytes))
            .unwrap_or(self.bytes)
    }
}

impl Weights {
    /// Weighs the media of a document whose file has `file` bytes. It
    /// makes every picture smaller to know, so it is slow.
    fn of(objects: Vec<Object>, file: usize) -> Self {
        let mut reduced = objects.clone();
        for object in &mut reduced {
            change_objects(object, &mut |object| scale_down(object) || trim(object));
        }
        let weigh = |objects: &[Object]| {
            // The file has the same bytes once.
            let mut seen: HashSet<Arc<[u8]>> = HashSet::new();
            let (mut images, mut clips) = (0, Vec::new());
            let mut picture = |picture: &Picture| {
                if seen.insert(picture.shared_data()) {
                    images += picture.data().len();
                }
            };
            let mut heard: HashSet<Arc<[u8]>> = HashSet::new();
            for object in objects {
                visit_objects(object, &mut |object| match &object.kind {
                    ObjectKind::Image(image) => picture(image),
                    ObjectKind::Gallery(gallery) => {
                        gallery.images.iter().for_each(|i| picture(&i.picture));
                    }
                    ObjectKind::Media(media) if heard.insert(media.shared_data()) => {
                        clips.push(Clip::new(media));
                    }
                    _ => {}
                });
            }
            (images, clips)
        };
        let ((images, clips), (small, cut)) = (weigh(&objects), weigh(&reduced));
        Self {
            file,
            images: [images, small],
            clips: [clips, cut],
        }
    }

    /// The bytes that the file would have.
    fn estimate(&self, reduction: Reduction) -> usize {
        let clips = |cut: bool, quality| -> usize {
            self.clips[usize::from(cut)]
                .iter()
                .map(|clip| clip.coded(quality))
                .sum()
        };
        let images = self.images[usize::from(reduction.images)];
        (self.file + images + clips(reduction.trimmed, reduction.movies))
            .saturating_sub(self.images[0] + clips(false, None))
    }
}

/// Stops the coding of a movie that is no longer waited for.
struct Stop(crate::optimize::Coding);

impl Drop for Stop {
    fn drop(&mut self) {
        self.0.stop();
    }
}

/// The movie coded again in `quality`, or none when it would not come out
/// smaller.
async fn coded(media: &Media, quality: Quality) -> Option<Media> {
    let made: Rc<Cell<Option<Option<Media>>>> = Rc::default();
    let waker: Rc<Cell<Option<Waker>>> = Rc::default();
    let stop = {
        let (made, waker) = (made.clone(), waker.clone());
        crate::optimize::optimize_with(media, quality, move |movie| {
            made.set(Some(movie));
            if let Some(waker) = waker.take() {
                waker.wake();
            }
        })
    };
    let _stop = Stop(stop);
    std::future::poll_fn(move |context| match made.take() {
        Some(movie) => Poll::Ready(movie),
        None => {
            waker.set(Some(context.waker().clone()));
            Poll::Pending
        }
    })
    .await
}

/// The objects of the document that `reduction` makes smaller. The
/// pictures are made on another thread, and the movies one after another,
/// so that a document of many does not take all of the memory (B-224).
pub async fn reduced(document: &Document, reduction: Reduction) -> Vec<Change> {
    let objects = unlocked(document);
    let made = gio::spawn_blocking(move || {
        let reduce = |before: Object| {
            let mut after = before.clone();
            let changed = change_objects(&mut after, &mut |object| {
                (reduction.images && scale_down(object)) || (reduction.trimmed && trim(object))
            });
            (Change { before, after }, changed)
        };
        objects.into_iter().map(reduce).collect::<Vec<_>>()
    });
    let Ok(mut made) = made.await else {
        glib::g_warning!("desk", "cannot make the pictures smaller");
        return Vec::new();
    };
    if let Some(quality) = reduction.movies {
        let mut movies: Vec<Media> = Vec::new();
        for (change, _) in &made {
            visit_objects(&change.after, &mut |object| {
                if let ObjectKind::Media(media) = &object.kind
                    && !media.is_sound()
                    && !movies.iter().any(|movie| movie.same_file(media))
                {
                    movies.push(media.clone());
                }
            });
        }
        for movie in movies {
            let Some(data) = coded(&movie, quality).await.map(|new| new.shared_data()) else {
                continue;
            };
            for (change, changed) in &mut made {
                *changed |= change_objects(&mut change.after, &mut |object| {
                    if let ObjectKind::Media(media) = &object.kind
                        && media.same_file(&movie)
                        && let Some(new) = media.with_data(data.clone())
                    {
                        object.kind = ObjectKind::Media(new);
                        return true;
                    }
                    false
                });
            }
        }
    }
    made.into_iter()
        .filter_map(|(change, changed)| changed.then_some(change))
        .collect()
}

/// The changes to objects that are still in the document as they were
/// when they were read.
pub fn unchanged(mut changes: Vec<Change>, document: &Document) -> Vec<Change> {
    changes.retain(|change| document.objects().get(change.before.id) == Some(&change.before));
    changes
}

/// Puts the smaller objects in the document.
pub fn apply(changes: Vec<Change>, edit: &mut Edit) -> Result<(), ModelError> {
    for Change { before, mut after } in changes {
        crate::editing::refresh_contour(&mut after, &before);
        edit.replace_object(after)?;
    }
    Ok(())
}

/// What is chosen in the dialog.
pub struct Choice {
    /// What is made smaller.
    pub reduction: Reduction,
    /// Whether a copy is, and the document stays as it is.
    pub copy: bool,
}

/// The rows of the dialog.
struct Rows {
    images: adw::SwitchRow,
    trimmed: adw::SwitchRow,
    format: adw::ComboRow,
    quality: adw::ComboRow,
    /// Whether the formats have HEVC, second.
    hevc: bool,
}

/// The movie qualities, as Pages 16.0 lists them, with the size that they
/// allow. The last, Low Quality, is of H.264 alone (D-110).
pub const QUALITIES: [(f64, f64); 3] = [(3840.0, 2160.0), (1920.0, 1080.0), (568.0, 320.0)];

impl Rows {
    fn new(kept: Kept) -> Self {
        let switch = |title: &str, active: bool| {
            adw::SwitchRow::builder()
                .title(title)
                .use_underline(true)
                .active(active)
                .build()
        };
        let combo = |title: &str, choices: &[String]| {
            let choices: Vec<&str> = choices.iter().map(String::as_str).collect();
            adw::ComboRow::builder()
                .title(title)
                .use_underline(true)
                // The names are long, and show whole under the title.
                .use_subtitle(true)
                .model(&gtk::StringList::new(&choices))
                .build()
        };
        let hevc = crate::optimize::codes_hevc();
        let mut formats = vec![tr("Most Compatible (H.264)")];
        if hevc {
            formats.push(tr("High Efficiency (HEVC)"));
        }
        formats.push(tr("Preserve Original Format"));
        let images = switch(&tr("Reduce Large _Images"), kept.images);
        images.set_subtitle(&tr("No larger than they show on the page"));
        let qualities = [
            "4K".to_owned(),
            tr("HD 1080p"),
            tr("Low Quality, Smaller File"),
        ];
        let quality = combo(&tr("_Movie Quality"), &qualities);
        quality.set_selected(kept.quality);
        let format = combo(&tr("Movie _Format"), &formats);
        format.set_selected(match kept.format {
            MovieFormat::Compatible => 0,
            MovieFormat::Efficient => u32::from(hevc),
            MovieFormat::Original => 1 + u32::from(hevc),
        });
        Self {
            images,
            trimmed: switch(
                &tr("Remove _Trimmed Portions of Movies and Audio"),
                kept.trimmed,
            ),
            format,
            quality,
            hevc,
        }
    }

    /// Lists the qualities of the format chosen: HEVC has no Low Quality,
    /// and the 1080p of the first time takes its place.
    fn show_qualities(&self) {
        let Some(names) = self.quality.model().and_downcast::<gtk::StringList>() else {
            return;
        };
        let low = QUALITIES.len() as u32 - 1;
        let listed = names.n_items() > low;
        if self.hevc_chosen() && listed {
            if self.quality.selected() == low {
                self.quality.set_selected(1);
            }
            names.remove(low);
        } else if !self.hevc_chosen() && !listed {
            names.append(&tr("Low Quality, Smaller File"));
        }
    }

    fn hevc_chosen(&self) -> bool {
        self.hevc && self.format.selected() == 1
    }

    /// What is chosen, for the next time.
    fn kept(&self) -> Kept {
        Kept {
            images: self.images.is_active(),
            trimmed: self.trimmed.is_active(),
            format: if self.hevc_chosen() {
                MovieFormat::Efficient
            } else if self.keeps_format() {
                MovieFormat::Original
            } else {
                MovieFormat::Compatible
            },
            quality: self.quality.selected(),
        }
    }

    fn keeps_format(&self) -> bool {
        self.format.selected() == 1 + u32::from(self.hevc)
    }

    fn reduction(&self) -> Reduction {
        Reduction {
            images: self.images.is_active(),
            trimmed: self.trimmed.is_active(),
            movies: (!self.keeps_format()).then(|| Quality {
                largest: QUALITIES.get(self.quality.selected() as usize).copied(),
                hevc: self.hevc_chosen(),
            }),
        }
    }
}

/// A row that shows a size, once it is known.
fn size_row(title: &str) -> adw::ActionRow {
    adw::ActionRow::builder()
        .title(title)
        .subtitle(tr("Calculating…"))
        .css_classes(["property"])
        .build()
}

/// Asks what to make smaller in `document`, or says that it has nothing
/// to, and calls `chosen` with the answer. `file` makes the bytes of its
/// file, whose size shows.
pub fn ask(
    parent: &impl IsA<gtk::Widget>,
    document: Document,
    file: impl FnOnce(&Document) -> Option<Vec<u8>> + Send + 'static,
    chosen: impl FnOnce(Choice) + 'static,
) {
    if !has_media(&document) {
        let dialog = adw::AlertDialog::new(
            Some(&tr("Nothing to Reduce")),
            Some(&tr(
                "The document has no images, movies or audio whose file size can be reduced.",
            )),
        );
        dialog.add_response("close", &tr("_OK"));
        dialog.present(Some(parent));
        return;
    }
    let dialog = adw::AlertDialog::new(
        Some(&tr("Reduce File Size")),
        Some(&tr(
            "Images, movies and audio are made smaller; Undo brings them back.",
        )),
    );
    let list = || {
        gtk::ListBox::builder()
            .selection_mode(gtk::SelectionMode::None)
            .css_classes(["boxed-list"])
            .build()
    };
    let rows = Rc::new(Rows::new(preferences::get().reduction));
    let (sizes, choices) = (list(), list());
    let (current, estimated) = (
        size_row(&tr("Current Size")),
        size_row(&tr("Estimated Size")),
    );
    sizes.append(&current);
    sizes.append(&estimated);
    choices.append(&rows.images);
    choices.append(&rows.trimmed);
    choices.append(&rows.format);
    choices.append(&rows.quality);
    let content = gtk::Box::new(gtk::Orientation::Vertical, 12);
    content.append(&sizes);
    content.append(&choices);
    let notice = gtk::Label::builder()
        .label(tr("Smaller movies, which older devices may not play"))
        .wrap(true)
        .css_classes(["dim-label", "caption"])
        .build();
    content.append(&notice);
    dialog.set_extra_child(Some(&content));
    dialog.set_prefer_wide_layout(true);

    let weights: Rc<RefCell<Option<Weights>>> = Rc::default();
    let shown = [current.clone(), estimated.clone()];
    let show = {
        let (rows, weights) = (Rc::downgrade(&rows), weights.clone());
        Rc::new(move || {
            let Some(rows) = rows.upgrade() else { return };
            rows.show_qualities();
            let reduction = rows.reduction();
            rows.quality.set_sensitive(reduction.movies.is_some());
            notice.set_visible(rows.hevc_chosen());
            if let Some(weights) = &*weights.borrow() {
                current.set_subtitle(&glib::format_size(weights.file as u64));
                let size = weights.estimate(reduction);
                estimated.set_subtitle(&glib::format_size(size as u64));
            }
        })
    };
    for row in [&rows.images, &rows.trimmed] {
        let show = show.clone();
        row.connect_active_notify(move |_| show());
    }
    for row in [&rows.format, &rows.quality] {
        let show = show.clone();
        row.connect_selected_notify(move |_| show());
    }
    show();
    glib::spawn_future_local(async move {
        let weighed = gio::spawn_blocking(move || {
            let file = file(&document)?.len();
            Some(Weights::of(unlocked(&document), file))
        });
        let weighed = weighed.await.ok().flatten();
        if weighed.is_none() {
            for row in shown {
                row.set_subtitle(&tr("Unknown"));
            }
        }
        weights.replace(weighed);
        show();
    });

    dialog.add_response("cancel", &tr("_Cancel"));
    dialog.add_response("file", &tr("_Reduce This File"));
    dialog.add_response("copy", &tr("Reduce a Cop_y"));
    dialog.set_response_appearance("copy", adw::ResponseAppearance::Suggested);
    dialog.set_default_response(Some("copy"));
    dialog.set_close_response("cancel");
    let chosen = Cell::new(Some(chosen));
    dialog.connect_response(None, move |_, response| {
        if response != "cancel"
            && let Some(chosen) = chosen.take()
        {
            preferences::change(|p| p.reduction = rows.kept());
            chosen(Choice {
                reduction: rows.reduction(),
                copy: response == "copy",
            });
        }
    });
    dialog.present(Some(parent));
}

/// Makes the media of `document` smaller, over a dialog that waits and
/// can stop it, and calls `done` with what changed.
pub fn run(
    parent: &impl IsA<gtk::Widget>,
    document: Document,
    reduction: Reduction,
    done: impl FnOnce(Vec<Change>) + 'static,
) {
    let dialog = adw::AlertDialog::new(Some(&tr("Reducing File Size…")), None);
    dialog.set_extra_child(Some(
        &adw::Spinner::builder()
            .width_request(32)
            .height_request(32)
            .build(),
    ));
    dialog.add_response("cancel", &tr("_Cancel"));
    dialog.set_close_response("cancel");
    let working = glib::spawn_future_local({
        let dialog = dialog.clone();
        async move {
            let changes = reduced(&document, reduction).await;
            dialog.force_close();
            done(changes);
        }
    });
    dialog.connect_response(None, move |_, _| working.abort());
    dialog.present(Some(parent));
}

#[cfg(test)]
mod tests {
    use super::*;
    use desk_model::{Anchor, Editor, Frame, Gallery, GalleryImage, Op};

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

    /// The documents of the three apps, with where an object goes in them.
    fn documents() -> [(Document, Anchor); 3] {
        let spreadsheet = Document::new_spreadsheet("Sheet", "Table");
        let sheet = spreadsheet.sheets().unwrap()[0].id;
        [
            (Document::new_word_processing(), Anchor::Page(0)),
            (Document::new_presentation(), Anchor::Page(0)),
            (spreadsheet, Anchor::Sheet(sheet)),
        ]
    }

    fn put(document: &mut Document, anchor: Anchor, kind: ObjectKind, side: f64) -> Object {
        let frame = Frame::from_pt(10.0, 20.0, side, side);
        let mut object = Object::new(document.new_id(), kind, frame);
        object.anchor = anchor;
        let index = document.objects().len();
        document
            .apply(Op::InsertObject {
                index,
                object: object.clone(),
            })
            .unwrap();
        object
    }

    /// A picture of `side` pixels a side that PNG does not pack.
    fn picture(side: i32) -> Picture {
        let mut surface =
            gtk::cairo::ImageSurface::create(gtk::cairo::Format::Rgb24, side, side).unwrap();
        let mut value = 1u32;
        for byte in surface.data().unwrap().iter_mut() {
            value = value.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            *byte = (value >> 16) as u8;
        }
        let mut png = Vec::new();
        surface.write_to_png(&mut png).unwrap();
        Picture::from_png(png).unwrap()
    }

    fn run_reduced(document: &Document, reduction: Reduction) -> Vec<Change> {
        glib::MainContext::default().block_on(reduced(document, reduction))
    }

    const ALL: Reduction = Reduction {
        images: true,
        trimmed: true,
        movies: None,
    };

    #[test]
    fn w029_t031_s031_the_trimmed_parts_go_in_the_three_kinds_of_document() {
        crate::with_gtk(|| {
            for (mut document, anchor) in documents() {
                assert!(!has_media(&document));
                let mut sound = Media::from_bytes(wave(1000)).unwrap();
                sound.start = 2_000;
                sound.stop = Some(5_000);
                let before = sound.data().len();
                let id = put(&mut document, anchor, ObjectKind::Media(sound), 48.0).id;
                assert!(has_media(&document));
                let weights = Weights::of(unlocked(&document), before + 700);
                let mut editor = Editor::new(document);
                let changes = run_reduced(editor.document(), ALL);
                assert_eq!(changes.len(), 1);
                editor.edit("Reduce", |edit| apply(changes, edit)).unwrap();
                let size =
                    |editor: &Editor| match &editor.document().objects().get(id).unwrap().kind {
                        ObjectKind::Media(media) => media.data().len(),
                        _ => 0,
                    };
                assert!(size(&editor) < before / 2);
                // The estimate is what the file comes to have.
                assert_eq!(weights.estimate(ALL), size(&editor) + 700);
                let nothing = Reduction {
                    images: false,
                    trimmed: false,
                    movies: None,
                };
                assert_eq!(weights.estimate(nothing), before + 700);
                assert!(run_reduced(editor.document(), nothing).is_empty());
                editor.undo().unwrap();
                assert_eq!(size(&editor), before);
            }
        });
    }

    #[test]
    fn w029_the_sizes_say_when_they_cannot_be_known() {
        crate::with_gtk(|| {
            let (mut document, anchor) = documents().into_iter().next().unwrap();
            let sound = Media::from_bytes(wave(1000)).unwrap();
            put(&mut document, anchor, ObjectKind::Media(sound), 48.0);
            let window = adw::Window::new();
            window.present();
            ask(&window, document, |_| None, |_| {});
            let dialog = window.visible_dialog().and_downcast::<adw::AlertDialog>();
            let content = dialog.unwrap().extra_child().unwrap();
            let sizes = content.first_child().and_downcast::<gtk::ListBox>();
            let sizes = sizes.unwrap();
            let shown = |index| {
                let row = sizes.row_at_index(index).and_downcast::<adw::ActionRow>();
                row.unwrap().subtitle().unwrap().to_string()
            };
            let context = glib::MainContext::default();
            let start = std::time::Instant::now();
            while shown(0) == tr("Calculating…") && start.elapsed().as_secs() < 10 {
                context.iteration(false);
            }
            assert_eq!([shown(0), shown(1)], [tr("Unknown"), tr("Unknown")]);
            window.destroy();
        });
    }

    #[test]
    fn obj_05_pictures_of_groups_and_galleries_are_scaled_down_too() {
        crate::with_gtk(|| {
            for (mut document, anchor) in documents() {
                let large = picture(300);
                let image = || ObjectKind::Image(large.clone());
                let gallery = Gallery {
                    images: vec![GalleryImage::new(large.clone()); 2].into(),
                    ..Gallery::default()
                };
                // One that shows at three times the size of its frame is
                // left as sharp (B-124-images AC-31).
                let mut close = GalleryImage::new(large.clone());
                close.place.scale = 300;
                let close = Gallery {
                    images: vec![close].into(),
                    ..Gallery::default()
                };
                put(
                    &mut document,
                    anchor,
                    ObjectKind::Gallery(Arc::new(close)),
                    50.0,
                );
                put(&mut document, anchor, image(), 50.0);
                let mut inner = Object::new(
                    document.new_id(),
                    image(),
                    Frame::from_pt(10.0, 20.0, 50.0, 50.0),
                );
                inner.anchor = anchor;
                put(
                    &mut document,
                    anchor,
                    ObjectKind::Group(vec![inner].into()),
                    50.0,
                );
                put(
                    &mut document,
                    anchor,
                    ObjectKind::Gallery(Arc::new(gallery)),
                    50.0,
                );
                // As sharp as it needs to be already.
                put(&mut document, anchor, image(), 150.0);
                let changes = run_reduced(&document, ALL);
                assert_eq!(changes.len(), 3);
                for change in &changes {
                    let mut widths = Vec::new();
                    visit_objects(&change.after, &mut |object| match &object.kind {
                        ObjectKind::Image(picture) => widths.push(picture.width()),
                        ObjectKind::Gallery(gallery) => {
                            widths.extend(gallery.images.iter().map(|i| i.picture.width()));
                        }
                        _ => {}
                    });
                    assert!(!widths.is_empty() && widths.iter().all(|w| *w == 100));
                }
                // An object that changed meanwhile is left as it is.
                let mut editor = Editor::new(document);
                let id = changes[0].before.id;
                editor
                    .edit("Move", |edit| {
                        let mut moved = edit.document().objects().get(id).unwrap().clone();
                        moved.frame = Frame::from_pt(90.0, 20.0, 50.0, 50.0);
                        edit.replace_object(moved)
                    })
                    .unwrap();
                let changes = unchanged(changes, editor.document());
                assert_eq!(changes.len(), 2);
                editor.edit("Reduce", |edit| apply(changes, edit)).unwrap();
                let kept = &editor.document().objects().get(id).unwrap().kind;
                assert!(matches!(kept, ObjectKind::Image(p) if p.width() == 300));
            }
        });
    }

    #[test]
    fn s031_a_movie_is_coded_again_once_wherever_it_is() {
        crate::with_gtk(|| {
            let mut document = Document::new_presentation();
            let bytes = crate::optimize::tests::made(
                "videotestsrc num-buffers=15 pattern=ball \
                 ! video/x-raw,width=1920,height=1080,framerate=15/1 \
                 ! jpegenc quality=95 ! qtmux",
                "mov",
            );
            let mut movie = Media::from_bytes(bytes).unwrap();
            movie.duration = Some(1_000);
            for _ in 0..2 {
                let kind = ObjectKind::Media(movie.clone());
                put(&mut document, Anchor::Page(0), kind, 100.0);
            }
            let quality = Quality {
                largest: Some(QUALITIES[2]),
                hevc: false,
            };
            let reduction = Reduction {
                movies: Some(quality),
                ..ALL
            };
            let changes = run_reduced(&document, reduction);
            assert_eq!(changes.len(), 2);
            let files: Vec<_> = changes
                .iter()
                .map(|change| match &change.after.kind {
                    ObjectKind::Media(media) => media.shared_data(),
                    _ => unreachable!(),
                })
                .collect();
            assert!(files[0].len() < movie.data().len());
            assert!(Arc::ptr_eq(&files[0], &files[1]));
        });
    }

    #[test]
    fn ps_1993_hevc_has_no_low_quality() {
        crate::with_gtk(|| {
            let _ = adw::init();
            let rows = Rows {
                hevc: true,
                ..Rows::new(Kept::default())
            };
            let formats = ["H.264", "HEVC", "Original"];
            rows.format.set_model(Some(&gtk::StringList::new(&formats)));
            let listed = || rows.quality.model().unwrap().n_items();
            rows.show_qualities();
            assert_eq!((listed(), rows.quality.selected()), (3, 1));
            rows.quality.set_selected(2);
            assert_eq!(
                rows.reduction().movies.unwrap().largest,
                Some((568.0, 320.0))
            );
            rows.format.set_selected(1);
            rows.show_qualities();
            assert_eq!((listed(), rows.quality.selected()), (2, 1));
            assert!(rows.reduction().movies.unwrap().hevc);
            rows.format.set_selected(0);
            rows.show_qualities();
            assert_eq!((listed(), rows.quality.selected()), (3, 1));
        });
    }

    #[test]
    fn b268_w029_t031_s031_the_choices_of_the_last_time_are_kept() {
        crate::with_gtk(|| {
            let _ = adw::init();
            for format in [MovieFormat::Original, MovieFormat::Compatible] {
                let kept = Kept {
                    images: false,
                    trimmed: true,
                    format,
                    quality: 2,
                };
                let rows = Rows::new(kept);
                rows.show_qualities();
                assert_eq!(rows.kept(), kept);
                assert_eq!(
                    rows.reduction().movies.is_none(),
                    format == MovieFormat::Original
                );
            }
            // HEVC is chosen only where the computer has its encoder.
            let kept = Kept {
                format: MovieFormat::Efficient,
                ..Kept::default()
            };
            let hevc = crate::optimize::codes_hevc();
            assert_eq!(Rows::new(kept).hevc_chosen(), hevc);
        });
    }

    #[test]
    fn ks_0840_the_estimate_follows_the_quality_of_the_movies() {
        let clip = Clip {
            bytes: 12_000_000,
            length: 8_000,
            size: Some((3840, 2160)),
        };
        let [uhd, hd, low] = QUALITIES.map(|largest| {
            clip.coded(Some(Quality {
                largest: Some(largest),
                hevc: false,
            }))
        });
        // 8,000 and 5,000 and 1,200 kilobits a second, and the sound.
        assert_eq!([uhd, hd, low], [8_128_000, 5_128_000, 1_328_000]);
        assert_eq!(clip.coded(None), 12_000_000);
        // One that would not be a quarter smaller stays, as a sound does.
        let small = Clip {
            bytes: 3_000_000,
            ..clip
        };
        assert_eq!(small.coded(Some(Quality::PHONE)), 3_000_000);
        let sound = Clip {
            size: None,
            ..small
        };
        assert_eq!(sound.coded(Some(Quality::PHONE)), 3_000_000);
    }
}

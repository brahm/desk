//! The image gallery of Pages 15.4 (W111, PXV-23): several pictures in
//! one frame, shown one at a time and stepped through with arrows, each
//! with its description and, when the gallery asks for it, a caption of
//! its own.

use std::collections::BTreeSet;
use std::sync::Arc;

use crate::{Edit, ModelError, NodeId, Object, ObjectKind, Paragraph, Picture};

/// A picture of a gallery.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GalleryImage {
    /// The picture.
    pub picture: Picture,
    /// Its description, for those who cannot see it (Image Description).
    pub description: String,
    /// Its own caption, when the gallery gives each picture one; that of
    /// the picture shown is in the captions of the object instead.
    pub caption: Arc<[Paragraph]>,
    /// Its size and its place in the frame.
    pub place: ImagePlace,
}

/// The size and the place of a picture in the frame of its gallery, which
/// hides what is outside it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ImagePlace {
    /// The size, in percent of the one that covers the frame, as a new image
    /// does. One under [`ImagePlace::least`] shows the whole picture.
    pub scale: u16,
    /// How far the middle of the picture is to the right of that of the
    /// frame, in ten-thousandths of the width of the frame.
    pub x: i32,
    /// How far down it is, in ten-thousandths of the height.
    pub y: i32,
}

impl Default for ImagePlace {
    fn default() -> Self {
        Self {
            scale: 100,
            x: 0,
            y: 0,
        }
    }
}

impl ImagePlace {
    /// The largest scale, as in Pages 16.0.
    pub const MOST: u16 = 300;

    /// What `x` and `y` count: this many are the side of the frame.
    pub const SIDE: f64 = 10_000.0;

    /// The sizes of a picture that shows whole in a frame and that covers it,
    /// in points for each of its pixels.
    fn fits(picture: &Picture, (w, h): (f64, f64)) -> (f64, f64) {
        let across = w / f64::from(picture.width().max(1));
        let down = h / f64::from(picture.height().max(1));
        (across.min(down), across.max(down))
    }

    /// The smallest scale in a frame, in percent, which shows the whole
    /// picture.
    pub fn least(picture: &Picture, frame: (f64, f64)) -> f64 {
        let (whole, covers) = Self::fits(picture, frame);
        whole / covers.max(f64::MIN_POSITIVE) * 100.0
    }

    /// Where the picture is, from the top left corner of a frame of `w` by
    /// `h`: its left, its top, its width and its height. It stays inside
    /// the frame where it is smaller, and covers it where it is larger.
    pub fn area(self, picture: &Picture, (w, h): (f64, f64)) -> (f64, f64, f64, f64) {
        let (pw, ph) = (
            f64::from(picture.width().max(1)),
            f64::from(picture.height().max(1)),
        );
        let (whole, covers) = Self::fits(picture, (w, h));
        let fit = (covers * f64::from(self.scale.min(Self::MOST)) / 100.0).max(whole);
        let along = |side: f64, frame: f64, moved: i32| {
            let slack = (side - frame).abs() / 2.0;
            let moved = f64::from(moved) / Self::SIDE * frame;
            (frame - side) / 2.0 + moved.clamp(-slack, slack)
        };
        let (iw, ih) = (pw * fit, ph * fit);
        (along(iw, w, self.x), along(ih, h, self.y), iw, ih)
    }

    /// The same size with the top left corner of the picture at a point of
    /// the frame, or as near as it goes.
    pub fn moved_to(self, picture: &Picture, (w, h): (f64, f64), (x, y): (f64, f64)) -> Self {
        let (_, _, iw, ih) = self.area(picture, (w, h));
        let part = |at: f64, side: f64, frame: f64| {
            let slack = (side - frame).abs() / 2.0;
            let moved = (at - (frame - side) / 2.0).clamp(-slack, slack);
            (moved / frame.max(f64::MIN_POSITIVE) * Self::SIDE).round() as i32
        };
        Self {
            x: part(x, iw, w),
            y: part(y, ih, h),
            ..self
        }
    }

    /// The picture at another scale, in percent, with the same point of it in
    /// the middle of the frame where it can be.
    pub fn scaled(self, picture: &Picture, (w, h): (f64, f64), percent: f64) -> Self {
        // The least is seldom a whole number: the one under it is the same.
        let scale = if percent <= Self::least(picture, (w, h)) {
            percent.floor()
        } else {
            percent.round()
        };
        let scale = scale.clamp(0.0, f64::from(Self::MOST)) as u16;
        let (x, y, iw, _) = self.area(picture, (w, h));
        let to = Self { scale, ..self };
        let k = to.area(picture, (w, h)).2 / iw.max(f64::MIN_POSITIVE);
        let (cx, cy) = (w / 2.0, h / 2.0);
        to.moved_to(picture, (w, h), (cx + (x - cx) * k, cy + (y - cy) * k))
    }
}

impl GalleryImage {
    /// A picture with no description or caption yet.
    pub fn new(picture: Picture) -> Self {
        Self {
            picture,
            description: String::new(),
            caption: Arc::from([]),
            place: ImagePlace::default(),
        }
    }
}

/// An image gallery.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Gallery {
    /// The pictures, in the order the arrows step through them. A new
    /// gallery has none, and asks for them.
    pub images: Arc<[GalleryImage]>,
    /// The index of the picture shown.
    pub shown: usize,
    /// Whether each picture has a caption of its own, rather than one
    /// for all of them.
    pub each_caption: bool,
}

impl Gallery {
    /// The narrowest and the lowest that a gallery is made, in points, as
    /// in iWork 16.0.
    pub const LEAST: (f64, f64) = (220.0, 100.0);

    /// The picture shown, if there is any.
    pub fn shown_image(&self) -> Option<&GalleryImage> {
        self.images
            .get(self.shown.min(self.images.len().saturating_sub(1)))
    }

    /// The index of the picture shown, within the pictures.
    pub fn shown_index(&self) -> usize {
        self.shown.min(self.images.len().saturating_sub(1))
    }
}

impl Object {
    /// The gallery of the object, if it is one.
    pub fn gallery(&self) -> Option<&Gallery> {
        match &self.kind {
            ObjectKind::Gallery(gallery) => Some(gallery),
            _ => None,
        }
    }
}

impl Edit {
    /// Changes the gallery `id` as `change` does, keeping the caption of
    /// the picture shown in the captions of the object when each picture
    /// has its own.
    fn change_gallery(
        &mut self,
        id: NodeId,
        change: impl FnOnce(&mut Gallery) -> Result<(), ModelError>,
    ) -> Result<(), ModelError> {
        let mut object = self
            .document()
            .objects()
            .get(id)
            .cloned()
            .ok_or(ModelError::UnknownObject(id))?;
        let ObjectKind::Gallery(gallery) = &object.kind else {
            return Err(ModelError::UnknownObject(id));
        };
        let mut gallery = (**gallery).clone();
        let before = gallery.each_caption;
        // The caption shown goes back to its picture first.
        let shown_caption = object
            .captions
            .as_deref()
            .map(|c| c.caption.paragraphs.clone());
        if before && let Some(paragraphs) = shown_caption {
            let at = gallery.shown_index();
            let mut images = gallery.images.to_vec();
            if let Some(image) = images.get_mut(at) {
                image.caption = paragraphs;
            }
            gallery.images = images.into();
        }
        change(&mut gallery)?;
        gallery.shown = gallery.shown_index();
        // Then the caption of the picture shown now comes out, when each
        // has its own and it has one.
        // A picture with no caption yet shows an empty one, never that of
        // the picture before.
        if gallery.each_caption
            && let Some(image) = gallery.shown_image()
            && (!image.caption.is_empty() || object.captions.is_some())
        {
            let paragraphs = if image.caption.is_empty() {
                let style = self.document().styles().default_paragraph();
                Arc::from([Paragraph::new(self.new_id(), style)])
            } else {
                image.caption.clone()
            };
            let mut captions = object.captions.as_deref().cloned().unwrap_or_default();
            captions.caption.paragraphs = paragraphs;
            object.captions = Some(Arc::new(captions));
        }
        object.kind = ObjectKind::Gallery(Arc::new(gallery));
        self.replace_object(object)
    }

    /// Adds pictures to a gallery after the ones there, and shows the
    /// first of them. When each has a caption of its own, the first
    /// picture of a gallery takes the caption that is there, and any other
    /// starts with a new one.
    pub fn add_gallery_images(
        &mut self,
        id: NodeId,
        pictures: Vec<Picture>,
    ) -> Result<(), ModelError> {
        if pictures.is_empty() {
            return Ok(());
        }
        let mut images: Vec<GalleryImage> = pictures.into_iter().map(GalleryImage::new).collect();
        let object = self.document().objects().get(id);
        // As large in the frame as the one shown, as in Pages 16.0 (D-171).
        if let Some(shown) = object.and_then(|o| o.gallery()?.shown_image()) {
            let scale = shown.place.scale;
            for image in &mut images {
                image.place.scale = scale;
            }
        }
        if let Some(object) = object
            && let Some(gallery) = object.gallery()
            && gallery.each_caption
        {
            let first = gallery.images.is_empty();
            let there = object
                .captions
                .as_deref()
                .map(|c| c.caption.paragraphs.clone());
            let mut there = there.filter(|p| first && !p.is_empty());
            for image in &mut images {
                image.caption = match there.take() {
                    Some(caption) => caption,
                    None => Arc::from([self.new_caption(false)?]),
                };
            }
        }
        self.change_gallery(id, |gallery| {
            gallery.shown = gallery.images.len();
            gallery.images = gallery.images.iter().cloned().chain(images).collect();
            Ok(())
        })
    }

    /// Takes pictures out of a gallery, each with the caption of its own.
    /// The next one shows when the one shown goes.
    pub fn remove_gallery_images(
        &mut self,
        id: NodeId,
        gone: &BTreeSet<usize>,
    ) -> Result<(), ModelError> {
        self.change_gallery(id, |gallery| {
            if gone.last().is_some_and(|&at| at >= gallery.images.len()) {
                return Err(ModelError::UnknownObject(id));
            }
            gallery.shown -= gone.range(..gallery.shown).count();
            let images = gallery.images.iter().enumerate();
            gallery.images = images
                .filter(|(at, _)| !gone.contains(at))
                .map(|(_, image)| image.clone())
                .collect();
            Ok(())
        })?;
        // The last one leaves a new caption, not its own.
        let Some(mut object) = self.document().objects().get(id).cloned() else {
            return Ok(());
        };
        let emptied = object
            .gallery()
            .is_some_and(|g| g.each_caption && g.images.is_empty());
        if let Some(captions) = object.captions.as_deref().filter(|_| emptied) {
            let mut captions = captions.clone();
            captions.caption.paragraphs = Arc::from([self.new_caption(false)?]);
            object.captions = Some(Arc::new(captions));
            self.replace_object(object)?;
        }
        Ok(())
    }

    /// Moves a picture of a gallery to another place in its order, the
    /// picture shown staying shown.
    pub fn move_gallery_image(
        &mut self,
        id: NodeId,
        from: usize,
        to: usize,
    ) -> Result<(), ModelError> {
        self.change_gallery(id, |gallery| {
            let count = gallery.images.len();
            if from >= count || to >= count {
                return Err(ModelError::UnknownObject(id));
            }
            let mut order: Vec<usize> = (0..count).collect();
            let moved = order.remove(from);
            order.insert(to, moved);
            let images: Vec<GalleryImage> = order
                .iter()
                .filter_map(|&i| gallery.images.get(i).cloned())
                .collect();
            gallery.shown = order
                .iter()
                .position(|&i| i == gallery.shown_index())
                .unwrap_or(0);
            gallery.images = images.into();
            Ok(())
        })
    }

    /// Shows a picture of a gallery, as its arrows do.
    pub fn show_gallery_image(&mut self, id: NodeId, index: usize) -> Result<(), ModelError> {
        self.change_gallery(id, |gallery| {
            if index >= gallery.images.len() {
                return Err(ModelError::UnknownObject(id));
            }
            gallery.shown = index;
            Ok(())
        })
    }

    /// Sets the description of a picture of a gallery.
    pub fn set_gallery_description(
        &mut self,
        id: NodeId,
        index: usize,
        description: &str,
    ) -> Result<(), ModelError> {
        self.change_gallery(id, |gallery| {
            let mut images = gallery.images.to_vec();
            let image = images.get_mut(index).ok_or(ModelError::UnknownObject(id))?;
            image.description = description.to_owned();
            gallery.images = images.into();
            Ok(())
        })
    }

    /// Copies of paragraphs with identifiers of their own.
    pub(crate) fn fresh_paragraphs(
        &mut self,
        paragraphs: &[Paragraph],
    ) -> Result<Arc<[Paragraph]>, ModelError> {
        paragraphs
            .iter()
            .map(|p| {
                Paragraph::from_runs(
                    self.new_id(),
                    p.style(),
                    p.attrs().clone(),
                    p.runs().cloned(),
                )
            })
            .collect::<Result<Vec<_>, _>>()
            .map(Arc::from)
    }

    /// Gives each picture of a gallery a caption of its own, or one for
    /// all of them. Each starts with the caption shown; one for all keeps
    /// the caption of the picture shown.
    pub fn set_gallery_each_caption(&mut self, id: NodeId, each: bool) -> Result<(), ModelError> {
        let shown_caption = self
            .document()
            .objects()
            .get(id)
            .and_then(|o| o.captions.as_deref())
            .map(|c| c.caption.paragraphs.clone())
            .unwrap_or_else(|| Arc::from([]));
        // Each picture starts with a copy of its own, with paragraphs of
        // its own.
        let count = self
            .document()
            .objects()
            .get(id)
            .and_then(Object::gallery)
            .map_or(0, |g| g.images.len());
        let mut copies = Vec::with_capacity(count);
        if each {
            for _ in 0..count {
                copies.push(self.fresh_paragraphs(&shown_caption)?);
            }
        }
        self.change_gallery(id, |gallery| {
            if gallery.each_caption == each {
                return Ok(());
            }
            gallery.each_caption = each;
            let mut copies = copies.into_iter();
            let images: Vec<GalleryImage> = gallery
                .images
                .iter()
                .cloned()
                .map(|mut image| {
                    image.caption = copies.next().unwrap_or_else(|| Arc::from([]));
                    image
                })
                .collect();
            gallery.images = images.into();
            Ok(())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Anchor, Document, Editor, Frame, ParaAttrs, Run, Story};

    fn picture(side: u32) -> Picture {
        // A PNG header is all the model reads.
        let mut png = b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR".to_vec();
        png.extend(side.to_be_bytes());
        png.extend(side.to_be_bytes());
        png.extend([8, 6, 0, 0, 0]);
        Picture::from_png(png).unwrap()
    }

    fn with_gallery() -> (Editor, NodeId) {
        let mut editor = Editor::new(Document::new_word_processing());
        let id = editor
            .edit("Insert Image Gallery", |edit| {
                let mut object = Object::new(
                    edit.new_id(),
                    ObjectKind::Gallery(Arc::new(Gallery::default())),
                    Frame::from_pt(72.0, 72.0, 320.0, 240.0),
                );
                object.anchor = Anchor::Page(0);
                let id = object.id;
                edit.add_object(object)?;
                Ok(id)
            })
            .unwrap();
        (editor, id)
    }

    fn gallery(editor: &Editor, id: NodeId) -> Gallery {
        editor
            .document()
            .objects()
            .get(id)
            .and_then(Object::gallery)
            .cloned()
            .unwrap()
    }

    #[test]
    fn w111_pictures_are_added_reordered_shown_and_taken_out() {
        let (mut editor, id) = with_gallery();
        assert!(gallery(&editor, id).shown_image().is_none());
        editor
            .edit("Add", |edit| {
                edit.add_gallery_images(id, vec![picture(1), picture(2), picture(3)])
            })
            .unwrap();
        let g = gallery(&editor, id);
        assert_eq!(g.images.len(), 3);
        assert_eq!(g.shown_image().unwrap().picture, picture(1));
        // Added after the last one, and shown.
        editor
            .edit("Next", |edit| edit.show_gallery_image(id, 1))
            .unwrap();
        editor
            .edit("Add", |edit| edit.add_gallery_images(id, vec![picture(4)]))
            .unwrap();
        let g = gallery(&editor, id);
        let sides: Vec<u32> = g.images.iter().map(|i| i.picture.width()).collect();
        assert_eq!(sides, [1, 2, 3, 4]);
        assert_eq!(g.shown, 3);
        // Moving keeps the one shown shown.
        editor
            .edit("Move", |edit| edit.move_gallery_image(id, 3, 0))
            .unwrap();
        let g = gallery(&editor, id);
        let sides: Vec<u32> = g.images.iter().map(|i| i.picture.width()).collect();
        assert_eq!(sides, [4, 1, 2, 3]);
        assert_eq!(g.shown_image().unwrap().picture.width(), 4);
        editor
            .edit("Describe", |edit| {
                edit.set_gallery_description(id, 0, "A harbor at dawn")
            })
            .unwrap();
        editor
            .edit("Remove", |edit| edit.remove_gallery_images(id, &[0].into()))
            .unwrap();
        let g = gallery(&editor, id);
        assert_eq!(g.images.len(), 3);
        assert_eq!(g.shown_image().unwrap().picture.width(), 1);
        assert!(
            editor
                .edit("Bad", |edit| edit.show_gallery_image(id, 9))
                .is_err()
        );
        // Several go at once, and the next one shows.
        editor
            .edit("Remove", |edit| {
                edit.show_gallery_image(id, 1)?;
                edit.remove_gallery_images(id, &[0, 1].into())
            })
            .unwrap();
        let g = gallery(&editor, id);
        assert_eq!((g.images.len(), g.shown), (1, 0));
        assert_eq!(g.shown_image().unwrap().picture.width(), 3);
        editor.undo().unwrap();
        // Each step is undone on its own.
        editor.undo().unwrap();
        assert_eq!(
            gallery(&editor, id).images[0].description,
            "A harbor at dawn"
        );
    }

    #[test]
    fn w111_the_first_picture_takes_the_caption_of_an_empty_gallery() {
        let (mut editor, id) = with_gallery();
        let story = Story::Caption {
            object: id,
            title: false,
        };
        let text = |editor: &Editor| editor.document().story_paragraphs(story)[0].text();
        editor
            .edit("Type", |edit| {
                edit.set_gallery_each_caption(id, true)?;
                edit.show_caption(id, false, true)?;
                let style = edit.document().styles().default_paragraph();
                let typed = Paragraph::from_runs(
                    edit.new_id(),
                    style,
                    ParaAttrs::default(),
                    [Run::new("Harbor")],
                )?;
                edit.set_story(story, vec![typed])
            })
            .unwrap();
        editor
            .edit("Add", |edit| {
                edit.add_gallery_images(id, vec![picture(1), picture(2)])
            })
            .unwrap();
        assert_eq!(text(&editor), "Harbor");
        editor
            .edit("Next", |edit| edit.show_gallery_image(id, 1))
            .unwrap();
        assert_eq!(text(&editor), "Caption");
        // The caption of a picture goes with it, that of the last one too.
        editor
            .edit("Remove", |edit| edit.remove_gallery_images(id, &[1].into()))
            .unwrap();
        assert_eq!(text(&editor), "Harbor");
        editor
            .edit("Remove", |edit| edit.remove_gallery_images(id, &[0].into()))
            .unwrap();
        assert_eq!(text(&editor), "Caption");
        editor.undo().unwrap();
        assert_eq!(text(&editor), "Harbor");
    }

    #[test]
    fn w111_each_picture_keeps_its_own_caption() {
        let (mut editor, id) = with_gallery();
        editor
            .edit("Add", |edit| {
                edit.add_gallery_images(id, vec![picture(1), picture(2)])?;
                edit.show_caption(id, false, true)?;
                edit.set_gallery_each_caption(id, true)
            })
            .unwrap();
        let story = Story::Caption {
            object: id,
            title: false,
        };
        let type_caption = |editor: &mut Editor, text: &str| {
            editor
                .edit("Type", |edit| {
                    let style = edit.document().styles().default_paragraph();
                    let p = Paragraph::from_runs(
                        edit.new_id(),
                        style,
                        ParaAttrs::default(),
                        [Run::new(text)],
                    )?;
                    edit.set_story(story, vec![p])
                })
                .unwrap();
        };
        type_caption(&mut editor, "The first");
        editor
            .edit("Next", |edit| edit.show_gallery_image(id, 1))
            .unwrap();
        // The second starts with the caption it was given.
        assert_eq!(
            editor.document().story_paragraphs(story)[0].text(),
            "Caption"
        );
        type_caption(&mut editor, "The second");
        editor
            .edit("Back", |edit| edit.show_gallery_image(id, 0))
            .unwrap();
        assert_eq!(
            editor.document().story_paragraphs(story)[0].text(),
            "The first"
        );
        editor
            .edit("Next", |edit| edit.show_gallery_image(id, 1))
            .unwrap();
        assert_eq!(
            editor.document().story_paragraphs(story)[0].text(),
            "The second"
        );
        // A picture added later starts with a caption to fill in.
        editor
            .edit("Add", |edit| edit.add_gallery_images(id, vec![picture(3)]))
            .unwrap();
        assert_eq!(
            editor.document().story_paragraphs(story)[0].text(),
            "Caption"
        );
        editor
            .edit("Back", |edit| edit.show_gallery_image(id, 1))
            .unwrap();
        assert_eq!(
            editor.document().story_paragraphs(story)[0].text(),
            "The second"
        );
        // One for all keeps the one shown.
        editor
            .edit("All", |edit| edit.set_gallery_each_caption(id, false))
            .unwrap();
        editor
            .edit("Back", |edit| edit.show_gallery_image(id, 0))
            .unwrap();
        assert_eq!(
            editor.document().story_paragraphs(story)[0].text(),
            "The second"
        );
    }

    #[test]
    fn b124_images_ac29_ac31_a_picture_has_a_size_and_a_place_in_the_frame() {
        let picture = picture(200);
        // A new one covers the frame.
        let covering = ImagePlace::default();
        let frame = (200.0, 100.0);
        // To a hundredth of a point, as a place counts in parts of the side.
        let at = |place: ImagePlace, frame, (x, y, w, h): (f64, f64, f64, f64)| {
            let (ax, ay, aw, ah) = place.area(&picture, frame);
            let far = [ax - x, ay - y, aw - w, ah - h];
            assert!(far.iter().all(|d| d.abs() < 0.02), "{place:?} {far:?}");
        };
        at(covering, frame, (0.0, -50.0, 200.0, 200.0));
        // The least shows the whole picture.
        assert_eq!(ImagePlace::least(&picture, frame), 50.0);
        let whole = covering.scaled(&picture, frame, 10.0);
        at(whole, frame, (50.0, 0.0, 100.0, 100.0));
        // Smaller than the frame across, it moves inside it and no further.
        let left = whole.moved_to(&picture, frame, (-40.0, 30.0));
        at(left, frame, (0.0, 0.0, 100.0, 100.0));
        // Larger, it covers the frame.
        let large = covering.scaled(&picture, frame, 150.0);
        at(large, frame, (-50.0, -100.0, 300.0, 300.0));
        let corner = large.moved_to(&picture, frame, (20.0, 20.0));
        at(corner, frame, (0.0, 0.0, 300.0, 300.0));
        // The point in the middle stays there as the size changes, and the
        // place follows the size of the frame.
        let near = large.moved_to(&picture, frame, (-70.0, -60.0));
        let less = near.scaled(&picture, frame, 125.0);
        at(less, frame, (-41.67, -41.67, 250.0, 250.0));
        at(near, (400.0, 200.0), (-140.0, -120.0, 600.0, 600.0));
        // The least in another frame is a part of a percent, and is whole.
        let small = covering.scaled(&picture, (300.0, 264.0), 88.0);
        at(small, (300.0, 264.0), (18.0, 0.0, 264.0, 264.0));
        // A size out of range is the nearest in it.
        let huge = ImagePlace {
            scale: u16::MAX,
            x: i32::MIN,
            y: i32::MAX,
        };
        at(huge, frame, (-400.0, 0.0, 600.0, 600.0));
    }
}

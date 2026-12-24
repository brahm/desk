// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The image gallery of Pages 15.4 on the page (W111, PXV-23): put there
//! from Insert > Image Gallery, filled with pictures dropped on it or
//! chosen with its button, and stepped through with the arrows and the dots
//! that show while it is selected. A double click shows a bar that gives the
//! image a size and a place in the frame (B-124-images).

use std::borrow::Cow;
use std::sync::Arc;

use desk_layout::PlacedObject;
use desk_model::{
    Anchor, Edit, Gallery, ImagePlace, ModelError, NodeId, Object, ObjectKind, Picture,
};
use gtk::prelude::*;
use gtk::{gdk, gio};

use super::TextEditor;
use super::handles::{Handle, handles};
use super::objects::{REACH, find, hit};
use crate::i18n::tr;
use crate::view::EmptyGallery;

/// How large a new gallery is, in points, on a page and on a sheet, as in
/// Pages and Numbers 16.0.
const NEW_GALLERY: (f64, f64) = (396.0, 264.0);
/// How much of a slide a new one takes: Keynote 16.0 gives it 874 by 533
/// points of 1024 by 768.
const NEW_ON_SLIDE: (f64, f64) = (874.0 / 1024.0, 533.0 / 768.0);

/// The radius of the arrows of a selected gallery and of the button of an
/// empty one, and how far their middle is from the sides, in pixels, as the
/// mockups draw them.
pub(crate) const BUTTON_RADIUS: f64 = 10.0;
pub(crate) const BUTTON_INSET: f64 = 15.0;
/// How near its middle a press is on a button, in pixels.
const BUTTON_REACH: f64 = 12.0;

/// The space between the dots of a selected gallery, and from its caption to
/// them, in pixels.
const DOTS_APART: f64 = 9.0;
const DOTS_UNDER: f64 = 10.0;
/// The room that the dots need, in points: this much for each, and this
/// much beside them. In Pages 16.0 the 25 of a gallery show when it is 4.6
/// inches wide, and none does at 4.55.
const DOT_ROOM: f32 = 12.0;
const DOTS_BESIDE: f32 = 30.0;

/// The name of the step of the history that places an image.
const PLACE: &str = "Place Image";

/// What a press on a selected gallery shows, and where it is, in points on
/// its page: the arrows, with whether each goes forward, and the dots, with
/// whether each is of the image shown.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Steps {
    pub(super) arrows: Vec<(f32, f32, bool)>,
    pub(super) dots: Vec<(f32, f32, usize)>,
}

/// The arrows and the dots of a gallery: an arrow on each side that has
/// another image, and a dot for each image below its caption, or none when
/// they do not fit its width (B-124-images AC-28).
pub(super) fn steps(placed: &PlacedObject, scale: f64) -> Steps {
    let Some(gallery) = placed.object.gallery().filter(|g| g.images.len() > 1) else {
        return Steps::default();
    };
    let (count, shown) = (gallery.images.len(), gallery.shown_index());
    let inset = ((BUTTON_INSET / scale) as f32).min(placed.width / 4.0);
    let arrows = [(inset, false), (placed.width - inset, true)]
        .into_iter()
        .filter(|&(_, forward)| {
            if forward {
                shown + 1 < count
            } else {
                shown > 0
            }
        })
        .map(|(x, forward)| {
            let (x, y) = placed.to_page(x, placed.height / 2.0);
            (x, y, forward)
        })
        .collect();
    let apart = (DOTS_APART / scale) as f32;
    let fit = count as f32 * apart.max(DOT_ROOM) + DOTS_BESIDE <= placed.width;
    let foot = placed.bounds().3 + placed.room.below + (DOTS_UNDER / scale) as f32;
    let left = placed.center().0 - (count - 1) as f32 / 2.0 * apart;
    let dots = (0..count)
        .filter(|_| fit)
        .map(|i| (left + i as f32 * apart, foot, i))
        .collect();
    Steps { arrows, dots }
}

/// Whether it is a gallery with no images.
fn is_empty(placed: &PlacedObject) -> bool {
    let gallery = placed.object.gallery();
    gallery.is_some_and(|gallery| gallery.images.is_empty())
}

/// Whether it is one, or a group with one in it.
fn holds_empty(placed: &PlacedObject) -> bool {
    is_empty(placed) || placed.children.iter().any(holds_empty)
}

/// How far a point of the page is from another along the sides of a placed
/// object, turned and flipped as it is.
fn in_frame(placed: &PlacedObject, from: (f32, f32), to: (f32, f32)) -> (f64, f64) {
    let (ax, ay) = placed.to_frame(from.0, from.1);
    let (bx, by) = placed.to_frame(to.0, to.1);
    let side = |by: f32, flipped: bool| f64::from(if flipped { -by } else { by });
    (
        side(bx - ax, placed.object.flip_horizontal),
        side(by - ay, placed.object.flip_vertical),
    )
}

/// Where the button of an empty gallery is, in points on its page.
fn add_button(placed: &PlacedObject, scale: f64) -> (f32, f32) {
    let inset = (BUTTON_INSET / scale) as f32;
    placed.to_page(
        placed.width - inset.min(placed.width / 2.0),
        placed.height - inset.min(placed.height / 2.0),
    )
}

/// A drag of the image of a gallery in its frame.
#[derive(Clone, Copy, Debug)]
struct ImageDrag {
    page: usize,
    from: (f32, f32),
    /// Where the image was.
    place: ImagePlace,
    /// Whether it has moved yet, as one step of the history.
    moved: bool,
}

/// The gallery whose image is placed in its frame.
#[derive(Clone, Copy, Debug)]
pub(super) struct ImageEdit {
    id: NodeId,
    drag: Option<ImageDrag>,
    /// How many steps the history had taken when the slider last moved: its
    /// next move is part of the last one when it has taken no other.
    slid: Option<u64>,
}

impl TextEditor {
    /// Puts an empty image gallery in the middle of the page shown, with a
    /// caption for each of its pictures, and selects it (W111).
    pub fn insert_gallery(&self) {
        let (slide, sheet) = (self.is_presentation(), self.is_spreadsheet());
        let size = |room: (f64, f64)| {
            if slide {
                (room.0 * NEW_ON_SLIDE.0, room.1 * NEW_ON_SLIDE.1)
            } else if sheet {
                NEW_GALLERY
            } else {
                (NEW_GALLERY.0.min(room.0), NEW_GALLERY.1.min(room.1))
            }
        };
        let (page, frame) = self.placed_frame(size, None);
        self.leave_story(None);
        let selection = self.selection();
        let result = self
            .state
            .borrow_mut()
            .editor
            .edit("Insert Image Gallery", |edit| {
                let id = edit.new_id();
                let gallery = Gallery {
                    each_caption: true,
                    ..Gallery::default()
                };
                let mut object = Object::new(id, ObjectKind::Gallery(Arc::new(gallery)), frame);
                object.anchor = edit.document().anchor_on(page);
                super::placement::add_moving(edit, object)?;
                edit.show_caption(id, false, true)?;
                Ok(id)
            });
        match result {
            Ok(id) => self.select_new_object(selection, id),
            Err(error) => gtk::glib::g_warning!("desk", "cannot insert: {error}"),
        }
    }

    /// The selected gallery, when one alone is selected.
    pub fn selected_gallery(&self) -> Option<(NodeId, Gallery)> {
        let info = self.object_info()?;
        if info.count != 1 {
            return None;
        }
        let gallery = info.object.gallery()?.clone();
        Some((info.object.id, gallery))
    }

    /// Changes the selected gallery as one action of the history.
    pub fn change_gallery(
        &self,
        name: &str,
        change: impl FnOnce(&mut Edit, NodeId) -> Result<(), ModelError>,
    ) {
        let Some((id, _)) = self.selected_gallery() else {
            return;
        };
        self.arrange_objects(name, |edit, _| {
            change(edit, id)?;
            Ok(None)
        });
    }

    /// Adds pictures to the selected gallery, after the ones there.
    pub fn add_gallery_pictures(&self, pictures: Vec<Picture>) {
        if pictures.is_empty() {
            return;
        }
        self.change_gallery("Add Images", |edit, id| {
            edit.add_gallery_images(id, pictures)
        });
    }

    /// Adds the pictures of files dropped on a gallery to it, and selects
    /// it. Returns false when they were not dropped on a gallery, or none
    /// of them is a picture.
    pub(super) fn drop_on_gallery(&self, files: &[gio::File], x: f64, y: f64) -> bool {
        let Some((page, px, py)) = self.view.page_at(x, y) else {
            return false;
        };
        let reach = (REACH / self.view.scale()) as f32;
        let id = {
            let state = self.state.borrow();
            hit(
                &state.layout,
                page,
                px as f32,
                py as f32,
                reach,
                state.selectable,
            )
            .filter(|id| {
                find(&state.layout, *id)
                    .is_some_and(|(_, p)| p.object.gallery().is_some() && !p.object.locked)
            })
        };
        let Some(id) = id else {
            return false;
        };
        let pictures: Vec<Picture> = files
            .iter()
            .filter_map(crate::bullet_pictures::document_picture_from_file)
            .collect();
        if pictures.is_empty() {
            return false;
        }
        self.leave_story(None);
        self.select_objects(vec![id]);
        self.add_gallery_pictures(pictures);
        true
    }

    /// Answers a press on an arrow or a dot of the selected gallery by
    /// showing its picture; returns whether the press was on one.
    pub(super) fn press_gallery_step(&self, page: usize, x: f32, y: f32) -> bool {
        let Some(index) = self.gallery_step_at(page, x, y) else {
            return false;
        };
        let shown = self.selected_gallery().map(|(_, g)| g.shown_index());
        if shown != Some(index) {
            self.change_gallery("Show Image", |edit, id| edit.show_gallery_image(id, index));
        }
        true
    }

    /// The picture that the arrow or the dot of the selected gallery under a
    /// point of a page shows, if one is there.
    pub(super) fn gallery_step_at(&self, page: usize, x: f32, y: f32) -> Option<usize> {
        let scale = self.view.scale();
        let state = self.state.borrow();
        let [id] = state.objects[..] else {
            return None;
        };
        let (on, placed) = find(&state.layout, id)?;
        let shown = placed.object.gallery()?.shown_index();
        // A handle under the press is the handle's.
        if on != page || placed.object.locked || on_handle(&placed, (x, y), scale).is_some() {
            return None;
        }
        let steps = steps(&placed, scale);
        // The middle of a small one is the gallery's.
        let reach = ((BUTTON_REACH / scale) as f32).min(placed.width / 4.0);
        let arrow = steps
            .arrows
            .iter()
            .find(|(ax, ay, _)| (ax - x).hypot(ay - y) < reach)
            .map(|&(.., forward)| if forward { shown + 1 } else { shown - 1 });
        let half = (DOTS_APART / 2.0 / scale) as f32;
        arrow.or_else(|| {
            steps
                .dots
                .iter()
                .find(|(dx, dy, _)| (dx - x).abs() <= half && (dy - y).abs() <= half)
                .map(|&(.., index)| index)
        })
    }

    /// The empty galleries of the pages that a press reaches, which say to
    /// drag images to them.
    pub(super) fn empty_galleries(&self) -> Vec<EmptyGallery> {
        let state = self.state.borrow();
        let mut found = Vec::new();
        for (page, laid) in state.layout.pages.iter().enumerate() {
            let mut left: Vec<Cow<'_, PlacedObject>> = laid
                .objects
                .iter()
                .filter(|o| !o.object.anchor.is_master())
                .map(Cow::Borrowed)
                .collect();
            while let Some(placed) = left.pop() {
                if !is_empty(&placed) {
                    if placed.children.iter().any(holds_empty) {
                        left.extend(placed.members().into_iter().map(Cow::Owned));
                    }
                    continue;
                }
                // One under another object shows nothing over it.
                let over = |(x, y): (f32, f32)| {
                    let id = hit(&state.layout, page, x, y, 0.0, state.selectable)?;
                    let top = laid.objects.iter().find(|o| o.object.id == id)?;
                    let own =
                        id == placed.object.id || top.object.member(placed.object.id).is_some();
                    own.then_some(())
                };
                if over(placed.center()).is_none() {
                    continue;
                }
                let (cx, cy) = placed.center();
                found.push(EmptyGallery {
                    page,
                    id: placed.object.id,
                    center: (f64::from(cx), f64::from(cy)),
                    size: (f64::from(placed.width), f64::from(placed.height)),
                    angle: f64::from(placed.angle()),
                    button: !placed.object.locked,
                });
            }
        }
        found
    }

    /// The empty gallery whose button is under a point of a page.
    pub(super) fn gallery_add_at(&self, page: usize, x: f32, y: f32) -> Option<NodeId> {
        let scale = self.view.scale();
        let reach = (BUTTON_REACH / scale) as f32;
        self.view
            .empty_galleries()
            .into_iter()
            .filter(|empty| empty.page == page && empty.button)
            .find(|empty| {
                let state = self.state.borrow();
                find(&state.layout, empty.id).is_some_and(|(_, placed)| {
                    let (bx, by) = add_button(&placed, scale);
                    (bx - x).hypot(by - y) <= reach
                        && on_handle(&placed, (x, y), scale)
                            .is_none_or(|_| !state.objects.contains(&empty.id))
                })
            })
            .map(|empty| empty.id)
    }

    /// Answers a press on the button of an empty gallery by asking for its
    /// images; returns whether the press was on one.
    pub(super) fn press_gallery_add(&self, page: usize, x: f32, y: f32) -> bool {
        let Some(id) = self.gallery_add_at(page, x, y) else {
            return false;
        };
        self.leave_story(None);
        self.select_objects(vec![id]);
        self.choose_gallery_images();
        true
    }

    /// Add Images: asks for images, and adds them to the selected gallery.
    pub fn choose_gallery_images(&self) {
        let dialog = gtk::FileDialog::builder()
            .title(tr("Add Images"))
            .modal(true)
            .filters(&crate::bullet_pictures::document_picture_filters(false))
            .build();
        let window = self.view.area().root().and_downcast::<gtk::Window>();
        let weak = self.downgrade();
        dialog.open_multiple(window.as_ref(), gio::Cancellable::NONE, move |result| {
            let (Ok(files), Some(editor)) = (result, weak.upgrade()) else {
                return;
            };
            let pictures = (0..files.n_items())
                .filter_map(|i| files.item(i).and_downcast::<gio::File>())
                .filter_map(|file| crate::bullet_pictures::document_picture_from_file(&file))
                .collect();
            editor.add_gallery_pictures(pictures);
        });
    }

    /// The gallery whose image is being placed, with its page.
    fn placing(&self) -> Option<(ImageEdit, usize, PlacedObject)> {
        let state = self.state.borrow();
        let edit = state.image_edit?;
        let (page, placed) = find(&state.layout, edit.id)?;
        Some((edit, page, placed.into_owned()))
    }

    /// The scale of the image that is being placed in a gallery, in percent
    /// of the size that covers the frame, and the least, for the bar; none out
    /// of the mode.
    pub fn gallery_scale(&self) -> Option<(f64, f64)> {
        let (_, _, placed) = self.placing()?;
        let image = placed.object.gallery()?.shown_image()?;
        let frame = (f64::from(placed.width), f64::from(placed.height));
        let least = ImagePlace::least(&image.picture, frame);
        Some((f64::from(image.place.scale).max(least), least))
    }

    /// Shows the bar that places the image shown in the frame of the
    /// selected gallery, or asks for images when it has none. Returns
    /// whether one gallery that can change is selected.
    pub fn place_gallery_image(&self) -> bool {
        let Some((id, gallery)) = self.selected_gallery() else {
            return false;
        };
        let object = self.object_by_id(id);
        if object.locked || (self.screen_view() && object.anchor != Anchor::InText) {
            return false;
        }
        if gallery.images.is_empty() {
            self.choose_gallery_images();
            return true;
        }
        self.leave_story(None);
        self.state.borrow_mut().image_edit = Some(ImageEdit {
            id,
            drag: None,
            slid: None,
        });
        self.changed();
        true
    }

    /// Ends placing the image of a gallery.
    pub fn stop_placing_image(&self) {
        if self.state.borrow_mut().image_edit.take().is_some() {
            self.changed();
        }
    }

    /// Goes on placing the image of a gallery that is still selected alone
    /// and has images, and of no other.
    pub(super) fn follow_placing(&self) {
        let Some(edit) = self.state.borrow().image_edit else {
            return;
        };
        let stays = self
            .selected_gallery()
            .is_some_and(|(id, gallery)| id == edit.id && !gallery.images.is_empty())
            && !self.object_by_id(edit.id).locked;
        if !stays {
            self.state.borrow_mut().image_edit = None;
        }
    }

    /// Puts the image that is being placed elsewhere, as a step of the
    /// history, or as part of the last when `continuing`. Returns whether
    /// it changed.
    fn put_image(
        &self,
        id: NodeId,
        continuing: bool,
        place: impl FnOnce(&Picture, (f64, f64), ImagePlace) -> ImagePlace,
    ) -> bool {
        let Some(mut object) = self.shown_object(id) else {
            return false;
        };
        let frame = (object.frame.width.to_pt(), object.frame.height.to_pt());
        let ObjectKind::Gallery(gallery) = &mut object.kind else {
            return false;
        };
        let gallery = Arc::make_mut(gallery);
        let shown = gallery.shown_index();
        let mut images = gallery.images.to_vec();
        let Some(image) = images.get_mut(shown) else {
            return false;
        };
        let to = place(&image.picture, frame, image.place);
        if to == image.place {
            return false;
        }
        image.place = to;
        gallery.images = images.into();
        self.edit_objects(PLACE, vec![object], continuing);
        true
    }

    /// Gives the image that is being placed a size, as the slider of the
    /// bar does.
    pub fn scale_gallery_image(&self, percent: f64) {
        let Some(edit) = self.state.borrow().image_edit else {
            return;
        };
        let steps = || self.state.borrow().editor.recorded();
        let going_on = edit.slid == Some(steps());
        if self.put_image(edit.id, going_on, |picture, frame, place| {
            place.scaled(picture, frame, percent)
        }) {
            let slid = Some(steps());
            if let Some(edit) = self.state.borrow_mut().image_edit.as_mut() {
                edit.slid = slid;
            }
        }
    }

    /// A press while an image is placed in a gallery: on the image it takes
    /// it to drag, a double click ends the mode, and so does a press off
    /// the gallery. The arrows, the dots and the handles keep what they do.
    /// Returns whether the press is used.
    pub(super) fn press_placing(&self, presses: i32, x: f64, y: f64) -> bool {
        let Some((_, on, placed)) = self.placing() else {
            return false;
        };
        let at = self.view.page_at(x, y);
        let Some((page, px, py)) = at.map(|(page, x, y)| (page, x as f32, y as f32)) else {
            self.stop_placing_image();
            return false;
        };
        let scale = self.view.scale();
        if page == on
            && (self.gallery_step_at(page, px, py).is_some()
                || on_handle(&placed, (px, py), scale).is_some())
        {
            return false;
        }
        if page != on || !placed.contains(px, py, 0.0) {
            self.stop_placing_image();
            return false;
        }
        if presses == 2 {
            self.stop_placing_image();
            return true;
        }
        let image = placed.object.gallery().and_then(Gallery::shown_image);
        let place = image.map(|image| image.place);
        if let Some(edit) = self.state.borrow_mut().image_edit.as_mut() {
            edit.slid = None;
            edit.drag = place.map(|place| ImageDrag {
                page,
                from: (px, py),
                place,
                moved: false,
            });
        }
        true
    }

    /// A drag of the image in the frame of its gallery. Returns whether it
    /// is used.
    pub(super) fn drag_placing(&self, x: f64, y: f64) -> bool {
        let Some((edit, _, placed)) = self.placing() else {
            return false;
        };
        let Some(drag) = edit.drag else { return false };
        let at = self.view.page_at(x, y).filter(|at| at.0 == drag.page);
        let Some((_, px, py)) = at else { return true };
        let by = in_frame(&placed, drag.from, (px as f32, py as f32));
        if self.put_image(edit.id, drag.moved, |picture, frame, _| {
            moved_by(drag.place, picture, frame, by)
        }) && let Some(edit) = self.state.borrow_mut().image_edit.as_mut()
            && let Some(drag) = edit.drag.as_mut()
        {
            drag.moved = true;
        }
        true
    }

    /// The end of a drag of the image of a gallery.
    pub(super) fn end_placing_drag(&self) {
        if let Some(edit) = self.state.borrow_mut().image_edit.as_mut() {
            edit.drag = None;
        }
    }

    /// The keys while an image is placed in a gallery: the arrow keys move
    /// it by a point, or by ten with Shift, Tab goes to the bar, and Escape
    /// and Return end the mode. Returns whether the key is used.
    pub(super) fn placing_key(&self, key: gdk::Key, modifiers: gdk::ModifierType) -> bool {
        if modifiers.intersects(gdk::ModifierType::CONTROL_MASK | gdk::ModifierType::ALT_MASK) {
            return false;
        }
        let Some((edit, _, placed)) = self.placing() else {
            return false;
        };
        match key {
            gdk::Key::Escape | gdk::Key::Return | gdk::Key::KP_Enter => self.stop_placing_image(),
            gdk::Key::Tab | gdk::Key::KP_Tab => self.go_to_bar(),
            _ => {
                let Some((dx, dy)) = super::mask::arrow_step(key, modifiers) else {
                    return false;
                };
                let (x, y) = placed.center();
                let by = in_frame(&placed, (x, y), (x + dx as f32, y + dy as f32));
                self.put_image(edit.id, false, |picture, frame, place| {
                    moved_by(place, picture, frame, by)
                });
            }
        }
        true
    }
}

/// The handle of a placed object under a point of its page, `scale` pixels
/// to a point.
fn on_handle(placed: &PlacedObject, (x, y): (f32, f32), scale: f64) -> Option<Handle> {
    let reach = (REACH / scale) as f32;
    handles(placed)
        .into_iter()
        .find(|(_, (hx, hy))| (hx - x).abs() <= reach && (hy - y).abs() <= reach)
        .map(|(handle, _)| handle)
}

/// A picture moved in the frame of its gallery, in points.
fn moved_by(
    place: ImagePlace,
    picture: &Picture,
    frame: (f64, f64),
    (dx, dy): (f64, f64),
) -> ImagePlace {
    let (x, y, ..) = place.area(picture, frame);
    place.moved_to(picture, frame, (x + dx, y + dy))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::view::DocumentView;
    use desk_model::{Document, Frame};

    /// A PNG of a size, by its header alone.
    fn png(w: u32, h: u32) -> Picture {
        let mut png = b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR".to_vec();
        png.extend(w.to_be_bytes());
        png.extend(h.to_be_bytes());
        png.extend([8, 6, 0, 0, 0]);
        Picture::from_png(png).unwrap()
    }

    fn placed(editor: &TextEditor, id: NodeId) -> (usize, PlacedObject) {
        let state = editor.state.borrow();
        let (page, placed) = find(&state.layout, id).unwrap();
        (page, placed.into_owned())
    }

    /// A page, a sheet and a slide: a gallery works the same on each (W111,
    /// T158, S098).
    fn surfaces() -> [Document; 3] {
        [
            Document::new_word_processing(),
            Document::new_spreadsheet("Sheet", "Table"),
            Document::new_presentation(),
        ]
    }

    #[test]
    fn w111_t158_s098_b124_images_ac28_arrows_and_dots_step_through_the_images() {
        crate::with_gtk(|| surfaces().into_iter().for_each(steps_through));
    }

    fn steps_through(document: Document) {
        let editor = TextEditor::new(&DocumentView::new(), document);
        editor.insert_gallery();
        let (id, gallery) = editor.selected_gallery().unwrap();
        assert!(gallery.images.is_empty());
        let of = |editor: &TextEditor| steps(&placed(editor, id).1, editor.view.scale());
        assert_eq!(of(&editor), Steps::default());
        editor.add_gallery_pictures(vec![png(1, 1)]);
        assert_eq!(of(&editor), Steps::default(), "one image has no other");
        editor.add_gallery_pictures(vec![png(2, 2), png(3, 3)]);
        let shown = |editor: &TextEditor| editor.selected_gallery().unwrap().1.shown;
        let sides = |editor: &TextEditor| {
            let arrows = of(editor).arrows;
            arrows.iter().map(|a| a.2).collect::<Vec<_>>()
        };
        let press = |editor: &TextEditor, x, y| {
            let page = placed(editor, id).0;
            editor.press_gallery_step(page, x, y)
        };
        // A dot shows its image, and there are arrows on both sides of the
        // one in the middle alone.
        for (dot, arrows) in [(0, vec![true]), (1, vec![false, true]), (2, vec![false])] {
            let (x, y, index) = of(&editor).dots[dot];
            assert_eq!(index, dot);
            assert!(press(&editor, x, y));
            assert_eq!((shown(&editor), sides(&editor)), (dot, arrows));
        }
        // The dots are below the caption.
        let (_, frame) = placed(&editor, id);
        let foot = frame.y + frame.height;
        assert!(frame.room.below > 0.0);
        assert!(of(&editor).dots[0].1 > foot + frame.room.below);
        let (x, y, _) = of(&editor).arrows[0];
        assert!(press(&editor, x, y));
        assert_eq!(shown(&editor), 1);
        // They follow the zoom, as they keep their size.
        let marked = |editor: &TextEditor| editor.view.object_marks()[0].arrows[0].0.0;
        let before = marked(&editor);
        editor.view.set_zoom(editor.view.zoom() * 2.0);
        assert!(marked(&editor) < before);
        let (x, y, _) = of(&editor).arrows[0];
        // Away from them the press is the object's.
        assert!(!press(&editor, x + 60.0, y));
        editor.undo();
        assert_eq!(shown(&editor), 2);
        editor.set_move_with_text(false);
        editor.lock_objects(true);
        assert!(!press(&editor, x, y), "a locked one does not change");
    }

    #[test]
    fn b124_images_ac28_the_dots_show_when_they_fit_the_width() {
        crate::with_gtk(|| {
            let editor = TextEditor::new(&DocumentView::new(), Document::new_word_processing());
            editor.insert_gallery();
            let (id, _) = editor.selected_gallery().unwrap();
            editor.add_gallery_pictures((1..=25).map(|side| png(side, side)).collect());
            // As read in Pages 16.0: 4.6 inches show all, and 4.55 none.
            for (inches, count) in [(5.5, 25), (4.6, 25), (4.55, 0)] {
                editor.set_object("Resize", |object| {
                    object.frame.width = desk_model::Length::from_pt(inches * 72.0);
                });
                let (_, frame) = placed(&editor, id);
                for scale in [0.5, 1.0, 3.0] {
                    let steps = steps(&frame, scale);
                    let far = scale * f64::from(frame.width) < 25.0 * DOTS_APART;
                    assert_eq!(steps.dots.len(), if far { 0 } else { count });
                    assert_eq!(steps.arrows.len(), 1, "the arrows stay");
                    let inside = frame.x..=frame.x + frame.width;
                    assert!(steps.dots.iter().all(|(x, ..)| inside.contains(x)));
                }
            }
        });
    }

    #[test]
    fn w111_t158_s098_b124_images_ac33_a_gallery_has_a_least_size() {
        crate::with_gtk(|| {
            for (document, size) in
                surfaces()
                    .into_iter()
                    .zip([(396.0, 264.0), (396.0, 264.0), (874.0, 533.0)])
            {
                let editor = TextEditor::new(&DocumentView::new(), document);
                editor.insert_gallery();
                let (id, _) = editor.selected_gallery().unwrap();
                let (_, frame) = placed(&editor, id);
                let near = |a: f32, b: f32| (a - b).abs() < 0.01;
                assert!(near(frame.width, size.0) && near(frame.height, size.1));
                let least = |keep, center| {
                    let to = if center {
                        frame.center()
                    } else {
                        frame.to_page(5.0, 5.0)
                    };
                    let resized = super::super::handles::resize(
                        &frame,
                        Handle::BottomRight,
                        to,
                        keep,
                        center,
                    );
                    (resized.2, resized.3)
                };
                for center in [false, true] {
                    let (w, h) = least(false, center);
                    assert!(near(w, 220.0) && near(h, 100.0));
                    let (w, h) = least(true, center);
                    assert!(near(w, 220.0) && near(h, 220.0 * size.1 / size.0));
                }
            }
        });
    }

    #[test]
    fn w111_t158_s098_b124_images_ac27_an_empty_gallery_has_a_button_for_its_images() {
        crate::with_gtk(|| {
            for document in surfaces() {
                let editor = TextEditor::new(&DocumentView::new(), document);
                assert!(editor.view.empty_galleries().is_empty());
                editor.insert_gallery();
                let (id, _) = editor.selected_gallery().unwrap();
                editor.select_objects(Vec::new());
                let empty = editor.view.empty_galleries();
                assert_eq!(empty.len(), 1);
                assert!(empty[0].id == id && empty[0].button);
                let (page, frame) = placed(&editor, id);
                let (x, y) = add_button(&frame, editor.view.scale());
                assert_eq!(editor.gallery_add_at(page, x, y), Some(id));
                assert_eq!(editor.gallery_add_at(page, x - 40.0, y), None);
                // A locked one says what it is, with no button.
                editor.select_objects(vec![id]);
                editor.set_move_with_text(false);
                editor.lock_objects(true);
                assert!(!editor.view.empty_galleries()[0].button);
                assert_eq!(editor.gallery_add_at(page, x, y), None);
                editor.lock_objects(false);
                // Under another object it says nothing over it.
                editor.insert_shape(crate::editing::NewShape::Rectangle);
                editor.set_object("Cover", |object| object.frame = frame.object.frame);
                assert!(editor.view.empty_galleries().is_empty());
                editor.delete_objects();
                // In a group it says so too, and its button chooses for it.
                let ends = [id, {
                    editor.insert_shape(crate::editing::NewShape::Rectangle);
                    editor.set_object("Away", |object| {
                        object.frame = Frame::from_pt(5.0, 5.0, 10.0, 10.0);
                    });
                    editor.selected_objects()[0]
                }];
                editor.select_objects(ends.to_vec());
                editor.group_objects();
                assert_eq!(editor.view.empty_galleries().len(), 1);
                assert_eq!(editor.gallery_add_at(page, x, y), Some(id));
                editor.undo();
                editor.select_objects(vec![id]);
                editor.add_gallery_pictures(vec![png(1, 1)]);
                assert!(editor.view.empty_galleries().is_empty());
            }
        });
    }

    #[test]
    fn w111_t158_s098_b124_images_ac29_ac30_ac31_an_image_is_placed_in_the_frame() {
        crate::with_gtk(|| surfaces().into_iter().for_each(places_an_image));
    }

    fn places_an_image(document: Document) {
        let editor = TextEditor::new(&DocumentView::new(), document);
        editor.insert_gallery();
        let (id, _) = editor.selected_gallery().unwrap();
        editor.set_object("Place", |object| {
            object.frame = Frame::from_pt(90.0, 90.0, 300.0, 200.0);
        });
        // As wide as the frame, and half as tall.
        let (page, frame) = placed(&editor, id);
        let (w, h) = (frame.width.round() as u32, frame.height.round() as u32);
        editor.add_gallery_pictures(vec![png(w, h / 2), png(9, 9)]);
        let none = gdk::ModifierType::empty();
        let place = |editor: &TextEditor| {
            let (_, gallery) = editor.selected_gallery().unwrap();
            gallery.shown_image().unwrap().place
        };
        let depth = |editor: &TextEditor| editor.state.borrow().editor.undo_depth();
        let area = |x: f32, y: f32| {
            let (x, y) = (f64::from(x), f64::from(y));
            editor.view.to_area(page, x, y).unwrap()
        };
        let (cx, cy) = frame.center();
        let middle = area(cx, cy);
        assert_eq!(editor.gallery_scale(), None);
        // A double click shows the bar, and another hides it.
        assert!(editor.press_object(2, middle.0, middle.1, none));
        assert_eq!(editor.gallery_scale(), Some((100.0, 50.0)));
        assert!(editor.press_placing(2, middle.0, middle.1));
        assert_eq!(editor.gallery_scale(), None);
        // So does Return, and Return and Escape end it.
        for key in [gdk::Key::Return, gdk::Key::Escape] {
            assert!(editor.object_key(gdk::Key::Return, none));
            assert!(editor.gallery_scale().is_some());
            assert!(editor.placing_key(key, none));
            assert_eq!(editor.gallery_scale(), None);
        }
        assert!(editor.place_gallery_image());
        editor.scale_gallery_image(30.0);
        assert_eq!(
            editor.gallery_scale(),
            Some((50.0, 50.0)),
            "the whole image"
        );
        // One added now is as large in the frame.
        editor.add_gallery_pictures(vec![png(9, 9)]);
        assert_eq!(place(&editor).scale, 30);
        editor.undo();
        editor.undo();
        // The slider is one step to undo while it moves.
        let steps_taken = depth(&editor);
        for percent in [30.0, 80.0, 100.0] {
            editor.scale_gallery_image(percent);
        }
        assert_eq!(editor.gallery_scale(), Some((100.0, 50.0)));
        assert_eq!(depth(&editor), steps_taken + 1);
        // A drag moves the image, by its two moves in one step, and stops
        // where the image would leave the frame empty.
        let drag = |dx: f32, dy: f32| {
            assert!(editor.press_placing(1, middle.0, middle.1));
            for part in [0.5, 1.0] {
                let (x, y) = area(cx + dx * part, cy + dy * part);
                assert!(editor.drag_placing(x, y));
            }
            editor.end_placing_drag();
        };
        drag(16.0, 0.0);
        assert_eq!(depth(&editor), steps_taken + 2);
        let near = |a: i32, b: f64| (f64::from(a) - b).abs() < 5.0;
        let across = f64::from(frame.width);
        assert!(near(place(&editor).x, 16.0 / across * ImagePlace::SIDE));
        assert_eq!(place(&editor).y, 0);
        drag(across as f32 / 2.0 - 2.0, 0.0);
        assert!(near(place(&editor).x, ImagePlace::SIDE / 2.0));
        assert_eq!(placed(&editor, id).1.object.frame, frame.object.frame);
        // The keys, by a point or ten.
        let x = place(&editor).x;
        let shift = gdk::ModifierType::SHIFT_MASK;
        assert!(editor.placing_key(gdk::Key::Left, none));
        assert!(near(
            place(&editor).x,
            f64::from(x) - ImagePlace::SIDE / across
        ));
        assert!(editor.placing_key(gdk::Key::Left, shift));
        assert!(near(
            place(&editor).x,
            f64::from(x) - 11.0 * ImagePlace::SIDE / across
        ));
        // The arrows still step, to an image with a place of its own.
        let first = place(&editor);
        let (ax, ay, _) = steps(&placed(&editor, id).1, editor.view.scale()).arrows[0];
        let (x, y) = area(ax, ay);
        assert!(!editor.press_placing(1, x, y));
        assert!(editor.press_object(1, x, y, none));
        assert_eq!(place(&editor), ImagePlace::default());
        assert_eq!(editor.gallery_scale().unwrap().0, 100.0);
        editor.change_gallery("Show Image", |edit, id| edit.show_gallery_image(id, 0));
        assert_eq!(place(&editor), first);
        // In a group that was flipped it still goes where it is moved.
        editor.set_object("Flip", |object| object.flip_horizontal = true);
        assert!(editor.placing_key(gdk::Key::Left, none));
        assert!(place(&editor).x > first.x);
        editor.undo();
        editor.undo();
        // A press off the gallery ends it, and so does another selection.
        let (x, y) = area(frame.x + 60.0, frame.y - 20.0);
        assert!(!editor.press_placing(1, x, y));
        assert_eq!(editor.gallery_scale(), None);
        assert!(editor.place_gallery_image());
        editor.select_objects(Vec::new());
        assert_eq!(editor.gallery_scale(), None);
        // One that is locked does not change.
        editor.select_objects(vec![id]);
        editor.set_move_with_text(false);
        editor.lock_objects(true);
        assert!(!editor.place_gallery_image());
    }
}

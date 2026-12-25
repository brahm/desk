// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The mask of an image on the page, as Edit Mask shows it in iWork
//! (OBJ-04, B-124-images): the whole picture is faint outside the mask, and
//! the handles and the drags change the mask, or the picture under it. A
//! shape selected with an image becomes its mask.

use desk_layout::PlacedObject;
use desk_model::{Anchor, Frame, GraphicStyle, NodeId, Object, ObjectKind, Shape};
use gtk::gdk;
use gtk::prelude::*;

use super::handles::{Handle, SMALLEST, handle_pointer, handles, resize};
use super::objects::{find, refresh_contour};
use super::{TextEditor, points};
use crate::view::MaskMark;

/// How near a handle a press takes it, in pixels.
const REACH: f64 = 6.0;

/// The sizes of the picture that the slider reaches, in percent of the one
/// that shows it whole in the mask (D-162).
pub const PICTURE_SIZES: (f64, f64) = (100.0, 300.0);

/// How opaque the picture is outside the mask, as the mockups draw it.
const FAINT: f64 = 0.38;

/// The name of the step of the history.
const STEP: &str = "Edit Mask";

/// A box by its left, its top, its width and its height.
type Area = (f64, f64, f64, f64);

/// The mask and the whole picture, measured from the top left corner of
/// the frame of the object, as it shows and before it is turned.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Areas {
    mask: Area,
    picture: Area,
}

impl Areas {
    fn of(placed: &PlacedObject) -> Self {
        let (w, h) = (f64::from(placed.width), f64::from(placed.height));
        let whole = (0.0, 0.0, w, h);
        let object = &placed.object;
        let picture = object.picture.mask.map_or(whole, |m| {
            let (x, y) = (m.x.to_pt(), m.y.to_pt());
            let (mw, mh) = (m.width.to_pt(), m.height.to_pt());
            flipped(object, (x, y, mw, mh), (w, h))
        });
        Self {
            mask: whole,
            picture,
        }
    }

    /// The size of the picture, in percent of the one that shows it whole in
    /// the mask.
    fn percent(&self) -> f64 {
        let least = f64::from(SMALLEST);
        let ((.., w, h), (.., pw, ph)) = (self.mask, self.picture);
        let fits = (w.max(least) / pw.max(least)).min(h.max(least) / ph.max(least));
        100.0 / fits
    }

    /// The picture at a size, with its middle where it is.
    fn scaled(self, percent: f64) -> Self {
        let k = percent.clamp(PICTURE_SIZES.0, PICTURE_SIZES.1) / self.percent().max(0.01);
        let (cx, cy) = middle(self.picture);
        let (.., w, h) = self.picture;
        let (w, h) = (w * k, h * k);
        Self {
            picture: (cx - w / 2.0, cy - h / 2.0, w, h),
            ..self
        }
    }
}

fn middle((x, y, w, h): Area) -> (f64, f64) {
    (x + w / 2.0, y + h / 2.0)
}

/// A box in a frame of `w` by `h`, flipped as the object is, and back:
/// flipping is its own inverse.
fn flipped(object: &Object, (x, y, bw, bh): Area, (w, h): (f64, f64)) -> Area {
    let x = if object.flip_horizontal {
        w - x - bw
    } else {
        x
    };
    let y = if object.flip_vertical { h - y - bh } else { y };
    (x, y, bw, bh)
}

/// The object as it would be placed with a box of its frame for a frame.
fn placed_at(placed: &PlacedObject, area: Area) -> PlacedObject {
    let (cx, cy) = middle(area);
    let (cx, cy) = placed.to_page(cx as f32, cy as f32);
    let (w, h) = (area.2 as f32, area.3 as f32);
    let mut at = placed.clone();
    (at.x, at.y) = (cx - w / 2.0, cy - h / 2.0);
    (at.width, at.height) = (w, h);
    at
}

/// The object with a mask and a picture in other places, from where it was
/// placed. A mask that shows all of the picture is no mask.
fn with_areas(object: &Object, placed: &PlacedObject, areas: Areas) -> Object {
    let mut changed = object.clone();
    let was = Areas::of(placed);
    if areas.mask != was.mask {
        let at = placed_at(placed, areas.mask);
        changed.frame = Frame::from_pt(
            object.frame.x.to_pt() + f64::from(at.x - placed.x),
            object.frame.y.to_pt() + f64::from(at.y - placed.y),
            areas.mask.2,
            areas.mask.3,
        );
    }
    let ((mx, my, mw, mh), (px, py, pw, ph)) = (areas.mask, areas.picture);
    let whole = [px - mx, py - my, pw - mw, ph - mh]
        .iter()
        .all(|d| d.abs() < 0.01);
    changed.picture.mask = (!whole || changed.picture.mask_shape.is_some()).then(|| {
        let (x, y, w, h) = flipped(object, (px - mx, py - my, pw, ph), (mw, mh));
        Frame::from_pt(x, y, w, h)
    });
    refresh_contour(&mut changed, object);
    changed
}

/// The shape of the mask that a shape selected with a picture makes, and
/// the box it takes in the frame of the picture.
fn mask_of(shape: &PlacedObject, picture: &PlacedObject) -> Option<(Shape, Area)> {
    let center = shape.center();
    let (cx, cy) = picture.to_frame(center.0, center.1);
    let (w, h) = (f64::from(shape.width), f64::from(shape.height));
    let mut upright = shape.object.clone();
    upright.locked = false;
    upright.rotation -= picture.object.rotation;
    upright.frame = Frame::from_pt(
        f64::from(cx) - w / 2.0,
        f64::from(cy) - h / 2.0,
        shape.object.frame.width.to_pt(),
        shape.object.frame.height.to_pt(),
    );
    // A flipped picture flips its mask, which must show as the shape did.
    let mut mirrored = upright.clone();
    if picture.object.flip_horizontal {
        mirrored.rotation = -mirrored.rotation;
        mirrored.flip_horizontal ^= true;
    }
    if picture.object.flip_vertical {
        mirrored.rotation = -mirrored.rotation;
        mirrored.flip_vertical ^= true;
    }
    let settled = |object: Object| points::unturned(&object).unwrap_or(object);
    let f = settled(upright).frame;
    let ObjectKind::Shape(outline) = settled(mirrored).kind else {
        return None;
    };
    let area = (f.x.to_pt(), f.y.to_pt(), f.width.to_pt(), f.height.to_pt());
    Some((outline, area))
}

/// A drag in the mask mode.
#[derive(Clone, Debug)]
struct MaskDrag {
    /// The handle it holds, or none to move the picture.
    handle: Option<Handle>,
    page: usize,
    from: (f32, f32),
    /// The object as it was, placed and in the document.
    placed: PlacedObject,
    object: Object,
    /// Whether it has changed the object yet, as one step of the history.
    moved: bool,
}

/// The image whose mask shows on the page.
#[derive(Clone, Debug)]
pub(super) struct MaskEdit {
    pub(super) id: NodeId,
    /// Whether the handles and the arrow keys are of the picture.
    pub(super) picture: bool,
    drag: Option<MaskDrag>,
    /// How many steps the history had taken when the slider last moved: its
    /// next move is part of the last one when it has taken no other.
    slid: Option<u64>,
}

impl MaskEdit {
    /// What shows over the page.
    pub(super) fn mark(&self, page: usize, placed: &PlacedObject) -> MaskMark {
        let areas = Areas::of(placed);
        let mut whole = placed_at(placed, areas.picture);
        whole.object.picture.mask = None;
        whole.object.picture.mask_shape = None;
        whole.object.style = GraphicStyle {
            fill: None,
            stroke: None,
            opacity: 100,
            shadow: None,
            reflection: None,
            frame: None,
        };
        whole.object.captions = None;
        whole.title.clear();
        whole.caption.clear();
        let on_page = |p: (f32, f32)| (f64::from(p.0), f64::from(p.1));
        let corners = |p: &PlacedObject| {
            [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)]
                .map(|(u, v)| on_page(p.to_page(u * p.width, v * p.height)))
        };
        let shape = placed.object.picture.mask_shape.as_ref();
        let (w, h) = (f64::from(placed.width), f64::from(placed.height));
        let held = if self.picture { &whole } else { placed };
        MaskMark {
            page,
            faint: FAINT,
            picture: desk_render::DisplayList::of_object(&whole),
            at: (f64::from(whole.x), f64::from(whole.y)),
            outline: shape
                .unwrap_or(&Shape::Rectangle)
                .outline(w, h)
                .into_iter()
                .map(|s| s.moved(|x, y| points::to_page(placed, (x, y))))
                .collect(),
            corners: corners(&whole),
            mask: corners(placed),
            handles: handles(held).into_iter().map(|(_, p)| on_page(p)).collect(),
            picture_held: self.picture,
        }
    }
}

impl TextEditor {
    /// The image and the mask mode, when it is on.
    fn masked(&self) -> Option<(MaskEdit, usize, PlacedObject)> {
        let state = self.state.borrow();
        let edit = state.mask_edit.clone()?;
        let (page, placed) = find(&state.layout, edit.id)?;
        Some((edit, page, placed.into_owned()))
    }

    /// Whether the mask of an image shows on the page.
    pub fn editing_mask(&self) -> bool {
        self.state.borrow().mask_edit.is_some()
    }

    /// Whether the handles of the mask mode are those of the picture, and the
    /// size of the picture in percent of the one that shows it whole, for the
    /// bar; none out of it.
    pub fn mask_state(&self) -> Option<(bool, f64)> {
        let (edit, _, placed) = self.masked()?;
        Some((edit.picture, Areas::of(&placed).percent()))
    }

    /// Edit Mask: shows the mask of the selected image on the page, or
    /// hides it. A shape selected with the image first becomes its mask, as
    /// Mask with Selection does. Returns whether the mask shows.
    pub fn edit_mask(&self) -> bool {
        if self.editing_mask() {
            self.stop_editing_mask();
            return false;
        }
        if self.selected_objects().len() == 2 && !self.mask_with_selection() {
            return false;
        }
        let ids = self.selected_objects();
        let editable = matches!(ids[..], [id] if {
            let state = self.state.borrow();
            let object = state.editor.document().objects().get(id);
            object.is_some_and(|o| {
                matches!(o.kind, ObjectKind::Image(_))
                    && !o.locked
                    && (!self.screen_view() || o.anchor == Anchor::InText)
            })
        });
        if !editable {
            return false;
        }
        self.stop_instant_alpha();
        self.stop_editing_points();
        self.state.borrow_mut().mask_edit = Some(MaskEdit {
            id: ids[0],
            picture: false,
            drag: None,
            slid: None,
        });
        self.show_objects();
        self.changed();
        true
    }

    /// Hides the mask.
    pub fn stop_editing_mask(&self) {
        if self.state.borrow_mut().mask_edit.take().is_some() {
            self.show_objects();
            self.changed();
        }
    }

    /// Keeps the mask of an image that is still selected alone, and hides
    /// any other.
    pub(super) fn follow_mask(&self) {
        let Some(id) = self.state.borrow().mask_edit.as_ref().map(|e| e.id) else {
            return;
        };
        let stays = self.selected_objects() == [id] && {
            let state = self.state.borrow();
            let object = state.editor.document().objects().get(id);
            object.is_some_and(|o| matches!(o.kind, ObjectKind::Image(_)) && !o.locked)
        };
        if !stays {
            self.state.borrow_mut().mask_edit = None;
            self.show_objects();
        }
    }

    /// Makes the handles and the arrow keys those of the picture, or of the
    /// mask.
    pub fn hold_masked_picture(&self, picture: bool) {
        if let Some(edit) = self.state.borrow_mut().mask_edit.as_mut() {
            edit.picture = picture;
            edit.drag = None;
        }
        self.show_objects();
        self.changed();
    }

    /// Makes the one shape selected with one image the mask of the image,
    /// where the shape is. Returns whether it does.
    fn mask_with_selection(&self) -> bool {
        let found = {
            let state = self.state.borrow();
            let objects = state.editor.document().objects();
            let placed: Vec<(usize, PlacedObject)> = state
                .objects
                .iter()
                .filter(|&&id| objects.holder_of(id).is_none())
                .filter_map(|&id| find(&state.layout, id).map(|(p, o)| (p, o.into_owned())))
                .collect();
            let image = placed
                .iter()
                .find(|(_, o)| matches!(o.object.kind, ObjectKind::Image(_)));
            let shape = placed
                .iter()
                .find(|(_, o)| points::editable(&o.object).is_some());
            match (image, shape) {
                (Some((on, image)), Some((page, shape))) if on == page && !image.object.locked => {
                    mask_of(shape, image).and_then(|mask| {
                        let object = objects.shown(image.object.id)?;
                        Some((object, image.clone(), shape.object.id, mask))
                    })
                }
                _ => None,
            }
        };
        let Some((mut object, image, shape, (outline, area))) = found else {
            return false;
        };
        object.picture.mask_shape = Some(outline).filter(|s| *s != Shape::Rectangle);
        let areas = Areas {
            mask: area,
            ..Areas::of(&image)
        };
        let masked = with_areas(&object, &image, areas);
        self.arrange_objects(STEP, |edit, _| {
            let id = masked.id;
            edit.replace_shown(masked)?;
            edit.delete_objects(&[shape])?;
            Ok(Some(vec![id]))
        });
        true
    }

    /// Puts the mask and the picture in other places, as a step of the
    /// history, or as part of the last when `continuing`.
    fn change_mask(
        &self,
        object: &Object,
        placed: &PlacedObject,
        areas: Areas,
        continuing: bool,
    ) -> bool {
        let changed = with_areas(object, placed, areas);
        let same = |o: &Object| (o.frame, o.picture.mask) == (changed.frame, changed.picture.mask);
        if self.shown_object(object.id).as_ref().is_none_or(same) {
            return false;
        }
        self.edit_objects(STEP, vec![changed], continuing);
        true
    }

    /// Reset Mask: the selected image shows whole, where it was.
    pub fn unmask_picture(&self) {
        let ids = self.selected_objects();
        let [id] = ids[..] else { return };
        let found = {
            let state = self.state.borrow();
            let object = state.editor.document().objects().shown(id);
            let placed = find(&state.layout, id).map(|(_, p)| p.into_owned());
            object
                .zip(placed)
                .filter(|(o, _)| matches!(o.kind, ObjectKind::Image(_)) && !o.locked)
        };
        let Some((mut object, placed)) = found else {
            return;
        };
        if object.picture.mask.is_none() && object.picture.mask_shape.is_none() {
            return;
        }
        object.picture.mask_shape = None;
        let Areas { picture, .. } = Areas::of(&placed);
        let whole = Areas {
            mask: picture,
            picture,
        };
        self.edit_objects(
            "Reset Mask",
            vec![with_areas(&object, &placed, whole)],
            false,
        );
    }

    /// Gives the picture under the mask a size, in percent of the one that
    /// shows it whole, as the slider of the bar does.
    pub fn scale_masked_picture(&self, percent: f64) {
        let Some((edit, _, placed)) = self.masked() else {
            return;
        };
        let Some(object) = self.shown_object(edit.id) else {
            return;
        };
        let steps = || self.state.borrow().editor.recorded();
        let going_on = edit.slid == Some(steps());
        let areas = Areas::of(&placed).scaled(percent);
        if self.change_mask(&object, &placed, areas, going_on) {
            let slid = Some(steps());
            if let Some(edit) = self.state.borrow_mut().mask_edit.as_mut() {
                edit.slid = slid;
            }
        }
    }

    /// Gives the mask a width or a height, in points, while its handles show,
    /// and leaves the picture under it. Returns whether they do.
    pub fn size_mask(&self, width: Option<f64>, height: Option<f64>) -> bool {
        let Some((edit, _, placed)) = self.masked() else {
            return false;
        };
        if edit.picture || (width, height) == (None, None) {
            return false;
        }
        let mut areas = Areas::of(&placed);
        let least = f64::from(SMALLEST);
        areas.mask.2 = width.unwrap_or(areas.mask.2).max(least);
        areas.mask.3 = height.unwrap_or(areas.mask.3).max(least);
        if let Some(object) = self.shown_object(edit.id) {
            self.change_mask(&object, &placed, areas, false);
        }
        true
    }

    /// An object of the document, framed on its page also in a group.
    pub(super) fn shown_object(&self, id: NodeId) -> Option<Object> {
        let state = self.state.borrow();
        state.editor.document().objects().shown(id)
    }

    /// What a press on a point of a page holds in the mask mode: a handle of
    /// the mask or of the picture, or the picture itself, inside either. None
    /// off them.
    fn mask_hold(&self, at: (usize, f32, f32)) -> Option<Option<Handle>> {
        let (edit, on, placed) = self.masked()?;
        let (page, x, y) = at;
        if page != on {
            return None;
        }
        let areas = Areas::of(&placed);
        let held = placed_at(
            &placed,
            if edit.picture {
                areas.picture
            } else {
                areas.mask
            },
        );
        let reach = (REACH / self.view.scale()) as f32;
        let handle = handles(&held)
            .into_iter()
            .find(|(_, (hx, hy))| (hx - x).abs() <= reach && (hy - y).abs() <= reach);
        if let Some((handle, _)) = handle {
            return Some(Some(handle));
        }
        let whole = placed_at(&placed, areas.picture);
        (on_frame(&whole, x, y) || on_frame(&placed, x, y)).then_some(None)
    }

    /// The pointer over the mask, or none when it does not show.
    pub(super) fn mask_pointer(&self, x: f64, y: f64) -> Option<&'static str> {
        let (_, _, placed) = self.masked()?;
        let (page, px, py) = self.view.page_at(x, y)?;
        let (px, py) = (px as f32, py as f32);
        if self.control_at(page, px, py).is_some() {
            return Some("grab");
        }
        Some(match self.mask_hold((page, px, py)) {
            Some(Some(handle)) => handle_pointer(&placed, handle),
            Some(None) => "move",
            None => "default",
        })
    }

    /// A press while the mask shows: it takes a handle, or the picture, to
    /// drag. A double click, or a press off the image, hides the mask. Returns
    /// whether the press is used.
    pub(super) fn press_mask(&self, presses: i32, x: f64, y: f64) -> bool {
        let Some((edit, _, placed)) = self.masked() else {
            return false;
        };
        let Some((page, px, py)) = self.view.page_at(x, y) else {
            self.stop_editing_mask();
            return false;
        };
        let (px, py) = (px as f32, py as f32);
        let hold = self.mask_hold((page, px, py));
        if hold.is_none() {
            self.stop_editing_mask();
            return false;
        }
        if presses == 2 {
            self.stop_editing_mask();
            return true;
        }
        if self.press_shape_control(page, px, py) {
            return true;
        }
        let drag = hold
            .zip(self.shown_object(edit.id))
            .map(|(handle, object)| MaskDrag {
                handle,
                page,
                from: (px, py),
                placed,
                object,
                moved: false,
            });
        if let Some(edit) = self.state.borrow_mut().mask_edit.as_mut() {
            edit.drag = drag;
            edit.slid = None;
        }
        true
    }

    /// A drag in the mask mode. Returns whether it is used.
    pub(super) fn drag_mask(&self, x: f64, y: f64, modifiers: gdk::ModifierType) -> bool {
        let edit = self.state.borrow().mask_edit.clone();
        let Some(edit) = edit else { return false };
        let Some(drag) = edit.drag else {
            // A press that holds nothing does not move the image.
            return true;
        };
        let at = self.view.page_at(x, y);
        let Some((_, px, py)) = at.filter(|(page, ..)| *page == drag.page) else {
            return true;
        };
        let to = (px as f32, py as f32);
        let mut areas = Areas::of(&drag.placed);
        let held = if edit.picture || drag.handle.is_none() {
            &mut areas.picture
        } else {
            &mut areas.mask
        };
        let in_frame = |(x, y): (f32, f32)| {
            let (x, y) = drag.placed.to_frame(x, y);
            (f64::from(x), f64::from(y))
        };
        match drag.handle {
            None => {
                let ((ax, ay), (bx, by)) = (in_frame(drag.from), in_frame(to));
                held.0 += bx - ax;
                held.1 += by - ay;
            }
            Some(handle) => {
                let keep = edit.picture || modifiers.contains(gdk::ModifierType::SHIFT_MASK);
                let (x, y, w, h, _) =
                    resize(&placed_at(&drag.placed, *held), handle, to, keep, false);
                let (cx, cy) = in_frame((x + w / 2.0, y + h / 2.0));
                let (w, h) = (f64::from(w), f64::from(h));
                *held = (cx - w / 2.0, cy - h / 2.0, w, h);
            }
        }
        if self.change_mask(&drag.object, &drag.placed, areas, drag.moved)
            && let Some(edit) = self.state.borrow_mut().mask_edit.as_mut()
            && let Some(drag) = edit.drag.as_mut()
        {
            drag.moved = true;
        }
        true
    }

    /// The end of a drag in the mask mode.
    pub(super) fn end_mask_drag(&self) {
        if let Some(edit) = self.state.borrow_mut().mask_edit.as_mut() {
            edit.drag = None;
        }
    }

    /// Gives the keyboard to the bar under the object.
    pub(super) fn go_to_bar(&self) {
        if let Some(root) = self.view.area().root() {
            root.child_focus(gtk::DirectionType::TabForward);
        }
    }

    /// The keys while the mask shows: the arrow keys move the mask or the
    /// picture by a point, or by ten with Shift, Tab goes to the bar, and
    /// Escape and Return hide the mask. Escape takes the selection off too,
    /// as in Pages 16.0. Returns whether the key is used.
    pub(super) fn mask_key(&self, key: gdk::Key, modifiers: gdk::ModifierType) -> bool {
        if modifiers.intersects(gdk::ModifierType::CONTROL_MASK | gdk::ModifierType::ALT_MASK) {
            return false;
        }
        let Some((edit, _, placed)) = self.masked() else {
            return false;
        };
        match key {
            gdk::Key::Return | gdk::Key::KP_Enter => {
                self.stop_editing_mask();
                return true;
            }
            gdk::Key::Escape => {
                self.stop_editing_mask();
                self.select_objects(Vec::new());
                return true;
            }
            gdk::Key::Tab | gdk::Key::KP_Tab => {
                self.go_to_bar();
                return true;
            }
            _ => {}
        }
        let Some((dx, dy)) = arrow_step(key, modifiers) else {
            return false;
        };
        // Across and down the page, however the image is turned.
        let (sin, cos) = f64::from(placed.angle()).sin_cos();
        let (dx, dy) = (dx * cos - dy * sin, dx * sin + dy * cos);
        let mut areas = Areas::of(&placed);
        let held = if edit.picture {
            &mut areas.picture
        } else {
            &mut areas.mask
        };
        held.0 += dx;
        held.1 += dy;
        if let Some(object) = self.shown_object(edit.id) {
            self.change_mask(&object, &placed, areas, false);
        }
        true
    }
}

/// How far an arrow key moves what a bar places on the page, in points: one,
/// or ten with Shift. None for other keys.
pub(super) fn arrow_step(key: gdk::Key, modifiers: gdk::ModifierType) -> Option<(f64, f64)> {
    let step = if modifiers.contains(gdk::ModifierType::SHIFT_MASK) {
        10.0
    } else {
        1.0
    };
    Some(match key {
        gdk::Key::Left | gdk::Key::KP_Left => (-step, 0.0),
        gdk::Key::Right | gdk::Key::KP_Right => (step, 0.0),
        gdk::Key::Up | gdk::Key::KP_Up => (0.0, -step),
        gdk::Key::Down | gdk::Key::KP_Down => (0.0, step),
        _ => return None,
    })
}

/// Whether a point of a page is in the frame of a placed object.
fn on_frame(placed: &PlacedObject, x: f32, y: f32) -> bool {
    let (fx, fy) = placed.to_frame(x, y);
    (0.0..=placed.width).contains(&fx) && (0.0..=placed.height).contains(&fy)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::editing::NewShape;
    use desk_model::{Document, Length, PathSegment, Picture};

    /// A PNG of one pixel.
    fn png() -> Picture {
        let mut bytes = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR".to_vec();
        bytes.extend([0, 0, 0, 200, 0, 0, 0, 100, 8, 2, 0, 0, 0]);
        Picture::from_png(bytes).unwrap()
    }

    /// An editor with a picture of 200 by 100 points alone on the page, and
    /// selected.
    fn with_a_picture(change: impl FnOnce(&mut Object)) -> (TextEditor, NodeId) {
        let editor = TextEditor::new(
            &crate::view::DocumentView::new(),
            Document::new_word_processing(),
        );
        editor.insert_picture_at(png(), Some((0, 100.0, 100.0)));
        let id = editor.selected_objects()[0];
        editor.set_object("Place", |object| {
            object.frame = Frame::from_pt(200.0, 200.0, 200.0, 100.0);
            change(object);
        });
        (editor, id)
    }

    fn object(editor: &TextEditor, id: NodeId) -> Object {
        editor.document().objects().get(id).unwrap().clone()
    }

    /// Where a point of the picture, by its parts across and down, is on
    /// the page.
    fn spot(editor: &TextEditor, id: NodeId, u: f64, v: f64) -> (i32, i32) {
        let state = editor.state.borrow();
        let (_, placed) = find(&state.layout, id).unwrap();
        let (x, y, w, h) = Areas::of(&placed).picture;
        let (x, y) = placed.to_page((x + u * w) as f32, (y + v * h) as f32);
        (x.round() as i32, y.round() as i32)
    }

    /// Where a point of the frame is on the page.
    fn corner(editor: &TextEditor, id: NodeId, u: f32, v: f32) -> (f64, f64) {
        let state = editor.state.borrow();
        let (_, p) = find(&state.layout, id).unwrap();
        let (x, y) = p.to_page(u * p.width, v * p.height);
        (f64::from(x), f64::from(y))
    }

    /// Drags from a point of the page to another, in two moves.
    fn drag(editor: &TextEditor, from: (f64, f64), to: (f64, f64)) {
        let area = |(x, y)| editor.view.to_area(0, x, y).unwrap();
        let (x, y) = area(from);
        assert!(editor.press_mask(1, x, y));
        let none = gdk::ModifierType::empty();
        let (x, y) = area((f64::midpoint(from.0, to.0), f64::midpoint(from.1, to.1)));
        assert!(editor.drag_mask(x, y, none));
        let (x, y) = area(to);
        assert!(editor.drag_mask(x, y, none));
        editor.end_mask_drag();
    }

    #[test]
    fn b124_images_ac3_ac10_the_picture_stays_while_its_mask_changes() {
        crate::with_gtk(|| {
            for (rotation, across, down) in [
                (0, false, false),
                (3_000, false, false),
                (0, true, false),
                (6_000, true, true),
            ] {
                let (editor, id) = with_a_picture(|o| {
                    o.rotation = rotation;
                    (o.flip_horizontal, o.flip_vertical) = (across, down);
                });
                assert!(editor.edit_mask());
                let points =
                    |e: &TextEditor| [(0.0, 0.0), (1.0, 0.3)].map(|(u, v)| spot(e, id, u, v));
                let before = (object(&editor, id), points(&editor));
                // The corner on the right at the bottom goes to the middle.
                drag(
                    &editor,
                    corner(&editor, id, 1.0, 1.0),
                    corner(&editor, id, 0.5, 0.5),
                );
                let masked = object(&editor, id);
                let near = |a: Length, b: f64| (a.to_pt() - b).abs() < 0.5;
                assert!(near(masked.frame.width, 100.0) && near(masked.frame.height, 50.0));
                assert_eq!(points(&editor), before.1, "{rotation} {across} {down}");
                // A drag inside moves the picture under the mask, and so does
                // one of the faint part.
                for part in [0.5, 1.4] {
                    let at = points(&editor);
                    let from = corner(&editor, id, part, part);
                    drag(&editor, from, (from.0 + 30.0, from.1 + 10.0));
                    let moved = at.map(|(x, y)| (x + 30, y + 10));
                    for (got, want) in points(&editor).into_iter().zip(moved) {
                        let far = (got.0 - want.0).abs().max((got.1 - want.1).abs());
                        assert!(far <= 1, "{got:?} {want:?}");
                    }
                    assert_eq!(object(&editor, id).frame, masked.frame);
                }
                editor.undo();
                // Each drag is a step to undo.
                editor.undo();
                editor.undo();
                assert_eq!(object(&editor, id), before.0);
                assert!(editor.editing_mask());
            }
        });
    }

    /// An autosave comes while a slider or a drag goes on: what they change
    /// after it is still to save, and is a step of its own.
    #[test]
    fn a_slider_and_a_drag_that_go_on_after_a_save_are_still_to_save() {
        crate::with_gtk(|| {
            let (editor, id) = with_a_picture(|_| {});
            let steps = || editor.state.borrow().editor.undo_depth();
            let goes_on = |what: &str, change: &dyn Fn(i32)| {
                let before = steps();
                change(1);
                editor.mark_saved();
                assert!(!editor.is_modified());
                change(2);
                assert!(editor.is_modified(), "{what} after a save");
                editor.mark_saved_at(editor.save_point());
                change(3);
                assert!(editor.is_modified(), "{what} after an autosave");
                assert_eq!(steps(), before + 3, "{what}");
            };
            goes_on("a slider of Adjust Image", &|i| {
                editor.adjust_image("Exposure", |a| a.exposure = i as i8 * 10);
            });
            assert!(editor.edit_mask());
            goes_on("the slider of the mask", &|i| {
                editor.scale_masked_picture(100.0 + f64::from(i) * 10.0);
            });
            let area = |x: f64, y: f64| editor.view.to_area(0, x, y).unwrap();
            let (x, y) = area(400.0, 300.0);
            assert!(editor.press_mask(1, x, y));
            goes_on("a drag of the mask", &|i| {
                let (x, y) = area(400.0 - f64::from(i) * 10.0, 300.0);
                editor.drag_mask(x, y, gdk::ModifierType::empty());
            });
            editor.end_mask_drag();
            // The history of the window goes with that of the document.
            let last = object(&editor, id);
            while editor.can_undo() {
                editor.undo();
            }
            assert_eq!(steps(), 0);
            while editor.can_redo() {
                editor.redo();
            }
            assert_eq!(object(&editor, id), last);
        });
    }

    #[test]
    fn b124_images_ac4_ac5_ac6_the_picture_moves_under_the_mask() {
        crate::with_gtk(|| {
            let (editor, id) = with_a_picture(|_| {});
            assert!(editor.edit_mask());
            editor.hold_masked_picture(true);
            let frame = object(&editor, id).frame;
            // By a corner it keeps its proportions.
            drag(&editor, (400.0, 300.0), (500.0, 320.0));
            assert_eq!(spot(&editor, id, 1.0, 1.0), (500, 350));
            drag(&editor, (300.0, 250.0), (280.0, 245.0));
            assert_eq!(spot(&editor, id, 0.0, 0.0), (180, 195));
            // The slider keeps the middle of the picture, and is one step
            // while it moves. It goes from the whole picture to three times
            // that.
            let steps = editor.state.borrow().editor.undo_depth();
            assert!((editor.mask_state().unwrap().1 - 150.0).abs() < 0.1);
            let middle = spot(&editor, id, 0.5, 0.5);
            editor.scale_masked_picture(20.0);
            assert_eq!(spot(&editor, id, 0.5, 0.5), middle);
            assert!((editor.mask_state().unwrap().1 - 100.0).abs() < 0.1);
            for percent in [160.0, 200.0, 900.0] {
                editor.scale_masked_picture(percent);
            }
            assert_eq!(editor.state.borrow().editor.undo_depth(), steps + 1);
            assert_eq!(spot(&editor, id, 0.5, 0.5), middle);
            assert!((editor.mask_state().unwrap().1 - 300.0).abs() < 0.1);
            // The keys, however the image is turned.
            let at = spot(&editor, id, 0.0, 0.0);
            let shift = gdk::ModifierType::SHIFT_MASK;
            assert!(editor.mask_key(gdk::Key::Left, shift));
            assert!(editor.mask_key(gdk::Key::Down, gdk::ModifierType::empty()));
            assert_eq!(spot(&editor, id, 0.0, 0.0), (at.0 - 10, at.1 + 1));
            assert_eq!(object(&editor, id).frame, frame, "the mask stays");
            // Undo of the slider starts a step of its own again.
            for _ in 0..3 {
                editor.undo();
            }
            assert_eq!(editor.state.borrow().editor.undo_depth(), steps);
            editor.scale_masked_picture(200.0);
            assert_eq!(editor.state.borrow().editor.undo_depth(), steps + 1);
        });
    }

    #[test]
    fn b124_images_ac7_ac8_ac9_the_mask_shows_and_hides_and_is_taken_off() {
        crate::with_gtk(|| {
            let (editor, id) = with_a_picture(|_| {});
            let before = object(&editor, id);
            let area = |(x, y)| editor.view.to_area(0, x, y).unwrap();
            let none = gdk::ModifierType::empty();
            // A double click shows it, and another hides it.
            let (x, y) = area((300.0, 250.0));
            assert!(editor.press_object(2, x, y, none));
            assert!(editor.editing_mask());
            assert_eq!(editor.mask_pointer(x, y), Some("move"));
            assert!(editor.press_mask(2, x, y));
            assert!(!editor.editing_mask());
            assert_eq!(object(&editor, id), before, "not masked");
            // Return keeps the image selected, and Escape does not.
            for (key, left) in [(gdk::Key::Return, vec![id]), (gdk::Key::Escape, vec![])] {
                assert!(editor.edit_mask());
                assert!(editor.mask_key(key, none));
                assert!(!editor.editing_mask());
                assert_eq!(editor.selected_objects(), left);
            }
            editor.select_objects(vec![id]);
            // A press off the image ends it too, and so does another
            // selection.
            editor.edit_mask();
            let (x, y) = area((60.0, 60.0));
            assert!(!editor.press_mask(1, x, y));
            assert!(!editor.editing_mask());
            editor.edit_mask();
            editor.select_objects(Vec::new());
            assert!(!editor.editing_mask());
            editor.select_objects(vec![id]);
            // Reset Mask shows the picture whole, where it was.
            editor.edit_mask();
            drag(&editor, (400.0, 300.0), (300.0, 260.0));
            assert!(object(&editor, id).picture.mask.is_some());
            editor.unmask_picture();
            assert_eq!(object(&editor, id).frame, before.frame);
            assert_eq!(object(&editor, id).picture.mask, None);
            assert!(editor.editing_mask(), "Reset does not end it");
            // A locked image has no mask to change.
            editor.stop_editing_mask();
            editor.set_move_with_text(false);
            editor.lock_objects(true);
            assert!(!editor.edit_mask());
        });
    }

    #[test]
    fn b124_images_ac11_mask_with_shape_shows_the_mask_and_its_controls() {
        crate::with_gtk(|| {
            let (editor, id) = with_a_picture(|_| {});
            editor.mask_picture(NewShape::Star);
            assert!(editor.editing_mask());
            editor.stop_editing_mask();
            let control = {
                let state = editor.state.borrow();
                let (_, placed) = find(&state.layout, id).unwrap();
                super::super::shape_controls::shape_controls(&placed, editor.view.scale())[0].2
            };
            let area = |(x, y): (f32, f32)| {
                let (x, y) = (f64::from(x), f64::from(y));
                editor.view.to_area(0, x, y).unwrap()
            };
            let before = object(&editor, id);
            assert!(editor.press_shape_control(0, control.0, control.1));
            let (x, y) = area((control.0 - 5.0, control.1 + 12.0));
            assert!(editor.drag_shape_control(x, y));
            editor.end_control_drag();
            let after = object(&editor, id);
            assert_ne!(after.picture.mask_shape, before.picture.mask_shape);
            assert_eq!(after.kind, before.kind, "still a picture");
            assert_eq!(after.frame, before.frame);
            // The tail of a balloon takes the frame with it, and not the
            // picture.
            editor.mask_picture(NewShape::Callout);
            let at = spot(&editor, id, 0.0, 0.0);
            let tip = {
                let state = editor.state.borrow();
                let (_, placed) = find(&state.layout, id).unwrap();
                let controls =
                    super::super::shape_controls::shape_controls(&placed, editor.view.scale());
                controls.last().unwrap().2
            };
            assert!(editor.press_mask(1, area(tip).0, area(tip).1));
            let (x, y) = area((tip.0 - 150.0, tip.1 + 60.0));
            assert!(editor.drag_shape_control(x, y));
            editor.end_control_drag();
            assert_ne!(object(&editor, id).frame, before.frame);
            assert_eq!(spot(&editor, id, 0.0, 0.0), at);
        });
    }

    #[test]
    fn b124_images_ac12_a_shape_selected_with_the_image_becomes_its_mask() {
        crate::with_gtk(|| {
            for (turned, flip) in [(0, false), (2_000, false), (2_000, true)] {
                let (editor, image) = with_a_picture(|o| {
                    o.rotation = turned;
                    o.flip_horizontal = flip;
                });
                editor.insert_shape(NewShape::RightTriangle);
                let shape = editor.selected_objects()[0];
                editor.set_object("Place", |object| {
                    object.frame = Frame::from_pt(250.0, 220.0, 80.0, 60.0);
                });
                let before = editor.document();
                let outline = |id: NodeId, masked: bool| {
                    let state = editor.state.borrow();
                    let (_, p) = find(&state.layout, id).unwrap();
                    let shape = match &p.object.kind {
                        ObjectKind::Shape(shape) if !masked => shape.clone(),
                        _ => p.object.picture.mask_shape.clone().unwrap(),
                    };
                    let (w, h) = (f64::from(p.width), f64::from(p.height));
                    let mut points = Vec::new();
                    for segment in shape.outline(w, h) {
                        if let PathSegment::Move(x, y) | PathSegment::Line(x, y) = segment {
                            let (x, y) = super::points::to_page(&p, (x, y));
                            points.push((x.round() as i32, y.round() as i32));
                        }
                    }
                    points.sort_unstable();
                    points.dedup();
                    points
                };
                let drawn = outline(shape, false);
                let at = spot(&editor, image, 0.0, 0.0);
                editor.select_objects(vec![image, shape]);
                let mut state = crate::commands::State::default();
                editor.selected_object_state(&mut state);
                assert!(state.with_a_shape());
                assert!(crate::commands::When::Mask.holds(&state));
                assert!(editor.edit_mask() && editor.editing_mask());
                assert_eq!(editor.selected_objects(), [image]);
                assert!(editor.document().objects().get(shape).is_none());
                assert_eq!(outline(image, true), drawn, "{turned} {flip}");
                assert_eq!(spot(&editor, image, 0.0, 0.0), at);
                editor.undo();
                assert_eq!(editor.document().objects(), before.objects());
            }
        });
    }

    #[test]
    fn b124_images_a_width_typed_takes_the_mask_with_it() {
        crate::with_gtk(|| {
            let (editor, id) = with_a_picture(|_| {});
            editor.edit_mask();
            // While the mask shows, it changes alone and with no proportions.
            let proportions = |editor: &TextEditor| {
                let measures = editor.object_info().unwrap().measures;
                (measures.proportions, measures.chooses_proportions)
            };
            assert_eq!(proportions(&editor), (Some(false), false));
            let at = spot(&editor, id, 1.0, 1.0);
            assert!(editor.size_mask(Some(120.0), None));
            let f = object(&editor, id).frame;
            assert_eq!((f.width.to_pt(), f.height.to_pt()), (120.0, 100.0));
            assert_eq!(spot(&editor, id, 1.0, 1.0), at);
            editor.undo();
            editor.hold_masked_picture(true);
            assert_eq!(proportions(&editor), (Some(true), true));
            assert!(!editor.size_mask(Some(120.0), None));
            editor.hold_masked_picture(false);
            drag(&editor, (400.0, 300.0), (300.0, 250.0));
            editor.stop_editing_mask();
            assert_eq!(proportions(&editor), (Some(true), true));
            editor.set_object("Width", |object| {
                object.frame.width = Length::from_pt(200.0);
                object.frame.height = Length::from_pt(100.0);
            });
            let mask = object(&editor, id).picture.mask.unwrap();
            assert!((mask.width.to_pt() - 400.0).abs() < 1.0, "{mask:?}");
        });
    }
}

// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Objects moved, resized, rotated, flipped, layered, grouped, aligned,
//! distributed and locked, as the Arrange menu of Pages does (OBJ-23,
//! OBJ-24, OBJ-26, OBJ-30, OBJ-32, OBJ-33, OBJ-34).
//!
//! A locked object is left as it is by every edit here but unlocking it.
//! The objects of a group keep their frames on the page, so a group is
//! moved by moving them with it and resized by scaling them with it.

use std::collections::HashMap;
use std::sync::Arc;

use crate::Length;
use crate::error::ModelError;
use crate::id::NodeId;
use crate::object::{Anchor, Frame, Object, ObjectKind};
use crate::transaction::Edit;

/// Where objects are lined up, by their frames (OBJ-26).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ObjectAlignment {
    /// Their left edges, on the leftmost.
    Left,
    /// Their centers, across, on the middle of all of them.
    Center,
    /// Their right edges, on the rightmost.
    Right,
    /// Their top edges, on the topmost.
    Top,
    /// Their middles, down, on the middle of all of them.
    Middle,
    /// Their bottom edges, on the lowest.
    Bottom,
}

/// Which way objects are spread evenly (OBJ-26).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Distribution {
    /// Across, with the same room between each and the next.
    Horizontally,
    /// Down, with the same room between each and the next.
    Vertically,
    /// Across and down.
    Evenly,
}

/// Where an object goes among the others, from back to front (OBJ-04).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Layer {
    /// In front of all the others.
    Front,
    /// In front of the next one.
    Forward,
    /// Behind the one before.
    Backward,
    /// Behind all the others.
    Back,
}

/// An object moved by `dx` and `dy`, with the objects of a group.
pub fn translated(object: &Object, dx: Length, dy: Length) -> Object {
    let mut moved = object.clone();
    moved.frame.x = moved.frame.x + dx;
    moved.frame.y = moved.frame.y + dy;
    if let ObjectKind::Group(objects) = &object.kind {
        moved.kind = ObjectKind::Group(objects.iter().map(|o| translated(o, dx, dy)).collect());
    }
    moved
}

/// An object given a new frame, with the objects of a group scaled from
/// the old one to the new one.
pub fn reframed(object: &Object, frame: Frame) -> Object {
    let mut changed = object.clone();
    let old = object.frame;
    changed.frame = frame;
    // A masked picture grows and shrinks with its mask (OBJ-04).
    if let Some(mask) = object.picture.mask {
        let scale = |from: Length, to: Length| {
            if from.millipoints() == 0 {
                1.0
            } else {
                to.to_pt() / from.to_pt()
            }
        };
        let (sx, sy) = (
            scale(old.width, frame.width),
            scale(old.height, frame.height),
        );
        changed.picture.mask = Some(Frame::from_pt(
            mask.x.to_pt() * sx,
            mask.y.to_pt() * sy,
            mask.width.to_pt() * sx,
            mask.height.to_pt() * sy,
        ));
    }
    if let ObjectKind::Group(objects) = &object.kind {
        let scale = |from: Length, to: Length| {
            if from.millipoints() == 0 {
                1.0
            } else {
                to.to_pt() / from.to_pt()
            }
        };
        let sx = scale(old.width, frame.width);
        let sy = scale(old.height, frame.height);
        let map_x = |x: Length| frame.x + Length::from_pt((x - old.x).to_pt() * sx);
        let map_y = |y: Length| frame.y + Length::from_pt((y - old.y).to_pt() * sy);
        changed.kind = ObjectKind::Group(
            objects
                .iter()
                .map(|o| {
                    let f = o.frame;
                    let x = map_x(f.x);
                    let y = map_y(f.y);
                    let child = Frame {
                        x,
                        y,
                        width: map_x(f.x + f.width) - x,
                        height: map_y(f.y + f.height) - y,
                    };
                    reframed(o, child)
                })
                .collect(),
        );
    }
    changed
}

/// The smallest upright box that holds a frame turned by `rotation`
/// hundredths of a degree about its center, as Pages measures where an
/// object is (OBJ-29).
pub fn bounding_box(frame: (f64, f64, f64, f64), rotation: i32) -> (f64, f64, f64, f64) {
    let (x, y, w, h) = frame;
    let (sin, cos) = (f64::from(rotation) / 100.0).to_radians().sin_cos();
    let bw = (w * cos).abs() + (h * sin).abs();
    let bh = (w * sin).abs() + (h * cos).abs();
    (x + (w - bw) / 2.0, y + (h - bh) / 2.0, bw, bh)
}

/// The frame of a group of `objects`: the smallest that holds each as it is
/// turned.
pub fn frame_of_group(objects: &[Object]) -> Option<Frame> {
    union(objects.iter().map(|o| {
        if o.rotation == 0 {
            return o.frame;
        }
        let f = o.frame;
        let frame = [f.x, f.y, f.width, f.height].map(|l| l.to_pt());
        let (x, y, w, h) = bounding_box(frame.into(), o.rotation);
        Frame::from_pt(x, y, w, h)
    }))
}

/// The smallest frame that holds every one of `frames`.
pub fn union(frames: impl IntoIterator<Item = Frame>) -> Option<Frame> {
    let mut frames = frames.into_iter();
    let first = frames.next()?;
    let (mut x0, mut y0) = (first.x, first.y);
    let (mut x1, mut y1) = (first.x + first.width, first.y + first.height);
    for f in frames {
        x0 = x0.min(f.x);
        y0 = y0.min(f.y);
        x1 = x1.max(f.x + f.width);
        y1 = y1.max(f.y + f.height);
    }
    Some(Frame {
        x: x0,
        y: y0,
        width: x1 - x0,
        height: y1 - y0,
    })
}

/// The objects of `order`, from back to front, with those of `moving` in
/// front of others or behind them.
fn layered(mut order: Vec<NodeId>, moving: &[NodeId], layer: Layer) -> Vec<NodeId> {
    let chosen = |id: &NodeId| moving.contains(id);
    match layer {
        Layer::Front | Layer::Back => {
            let (picked, rest): (Vec<NodeId>, Vec<NodeId>) =
                order.into_iter().partition(|id| chosen(id));
            order = if layer == Layer::Front {
                [rest, picked].concat()
            } else {
                [picked, rest].concat()
            };
        }
        Layer::Forward => {
            for i in (0..order.len().saturating_sub(1)).rev() {
                if chosen(&order[i]) && !chosen(&order[i + 1]) {
                    order.swap(i, i + 1);
                }
            }
        }
        Layer::Backward => {
            for i in 1..order.len() {
                if chosen(&order[i]) && !chosen(&order[i - 1]) {
                    order.swap(i, i - 1);
                }
            }
        }
    }
    order
}

impl Edit {
    pub(crate) fn object(&self, id: NodeId) -> Result<&Object, ModelError> {
        self.document()
            .objects()
            .get(id)
            .ok_or(ModelError::UnknownObject(id))
    }

    /// The objects among `ids`, from back to front, each once, as they
    /// show on the page; those inside groups come last.
    fn chosen(&self, ids: &[NodeId]) -> Result<Vec<Object>, ModelError> {
        for &id in ids {
            self.object(id)?;
        }
        let objects = self.document().objects();
        let own = objects.iter().filter(|o| ids.contains(&o.id)).cloned();
        let inside = ids.iter().filter(|&&id| objects.index_of(id).is_none());
        Ok(own
            .chain(inside.filter_map(|&id| objects.shown(id)))
            .collect())
    }

    /// The objects among `ids` that are not locked, as [`Self::chosen`]
    /// gives them.
    fn unlocked(&self, ids: &[NodeId]) -> Result<Vec<Object>, ModelError> {
        let mut objects = self.chosen(ids)?;
        objects.retain(|o| !o.locked);
        Ok(objects)
    }

    /// Replaces an object inside a group, or takes it out: see
    /// [`Object::with_member`] for what the group becomes.
    pub(crate) fn change_member(
        &mut self,
        id: NodeId,
        changed: Option<Object>,
    ) -> Result<(), ModelError> {
        let unknown = || ModelError::UnknownObject(id);
        let objects = self.document().objects();
        let group = objects.group_of(id).ok_or_else(unknown)?;
        let (index, old) = (objects.index_of(group.id).unwrap_or(0), group.id);
        let changed = group.with_member(id, changed).ok_or_else(unknown)?;
        if changed.id == old {
            return self.replace_object(changed);
        }
        self.remove_object(old)?;
        self.insert_object(index, changed)
    }

    /// Replaces an object by one given as it shows on the page, which
    /// differs for one inside a group that is turned or flipped
    /// (B-124 AC-18).
    pub fn replace_shown(&mut self, object: Object) -> Result<(), ModelError> {
        let held = self.document().objects().held(object);
        self.replace_object(held)
    }

    /// Moves objects by `dx` across and `dy` down, leaving the locked
    /// ones where they are (OBJ-23).
    pub fn move_objects(
        &mut self,
        ids: &[NodeId],
        dx: Length,
        dy: Length,
    ) -> Result<(), ModelError> {
        if dx == Length::ZERO && dy == Length::ZERO {
            return Ok(());
        }
        for object in self.unlocked(ids)? {
            self.replace_shown(translated(&object, dx, dy))?;
        }
        Ok(())
    }

    /// Puts an object at a frame and an anchor, as when it is dragged to
    /// another page, or resized; the objects of a group are scaled with
    /// it. A locked object is left as it is.
    pub fn place_object(
        &mut self,
        id: NodeId,
        anchor: Anchor,
        frame: Frame,
    ) -> Result<(), ModelError> {
        let object = self.object(id)?;
        if object.locked {
            return Ok(());
        }
        let mut placed = reframed(object, frame);
        placed.anchor = anchor;
        self.replace_object(placed)
    }

    /// Sets how far objects are rotated, in hundredths of a degree
    /// counterclockwise, from 0 up to a whole turn (OBJ-34).
    pub fn rotate_objects(&mut self, ids: &[NodeId], rotation: i32) -> Result<(), ModelError> {
        let rotation = rotation.rem_euclid(36_000);
        for mut object in self.unlocked(ids)? {
            object.rotation = rotation;
            self.replace_shown(object)?;
        }
        Ok(())
    }

    /// Flips objects left to right, or upside down (OBJ-34).
    pub fn flip_objects(&mut self, ids: &[NodeId], horizontally: bool) -> Result<(), ModelError> {
        for mut object in self.unlocked(ids)? {
            if !object.kind.turns() {
                continue;
            }
            if horizontally {
                object.flip_horizontal = !object.flip_horizontal;
            } else {
                object.flip_vertical = !object.flip_vertical;
            }
            self.replace_shown(object)?;
        }
        Ok(())
    }

    /// Links objects to a place, or takes their links away (W102).
    pub fn set_object_links(
        &mut self,
        ids: &[NodeId],
        link: Option<Arc<str>>,
    ) -> Result<(), ModelError> {
        for &id in ids {
            let mut object = self.object(id)?.clone();
            if object.link != link {
                object.link.clone_from(&link);
                self.replace_object(object)?;
            }
        }
        Ok(())
    }

    /// Gives the objects that move with a paragraph that is gone, since
    /// the document was as in `before`, to the paragraph before it, which
    /// took its text if any did, or else to the first one after it (OBJ-01).
    /// Each keeps the line of its pin where the text of the pin stays, and
    /// goes to the line of the seam where it went (B-313).
    pub(crate) fn follow_paragraphs(&mut self, before: &crate::Document) -> Result<(), ModelError> {
        if !self.removed_paragraphs() {
            return Ok(());
        }
        let left: Vec<(NodeId, NodeId, crate::Pin)> = self
            .document()
            .objects()
            .iter()
            .filter_map(|o| match o.anchor {
                Anchor::Paragraph(id, pin) if !self.document().body().contains(id) => {
                    Some((o.id, id, pin))
                }
                _ => None,
            })
            .collect();
        if left.is_empty() {
            return Ok(());
        }
        let body = self.document().body();
        let old = || before.body().iter().map(crate::Paragraph::id);
        // Where the objects of each paragraph that is gone go, and whether
        // that is the paragraph before.
        let mut takes = HashMap::new();
        let mut near = old()
            .find(|&id| body.contains(id))
            .or_else(|| body.get(0).map(crate::Paragraph::id))
            .map(|id| (id, false));
        for id in old() {
            if body.contains(id) {
                near = Some((id, true));
            } else {
                takes.insert(id, near);
            }
        }
        // The text of the last paragraph gone ends the one before it.
        let text = |document: &crate::Document, id: NodeId| {
            document.paragraph(id).map(crate::Paragraph::text)
        };
        for (id, gone, pin) in left {
            // One that was already gone stays as it was.
            let (Some(&Some((near, is_before))), Some(object)) =
                (takes.get(&gone), self.document().objects().get(id))
            else {
                continue;
            };
            let mut object = object.clone();
            let (now, was) = (text(self.document(), near)?, text(before, gone)?);
            let stays: usize = (now.chars().rev().zip(was.chars().rev()))
                .take_while(|(a, b)| a == b)
                .map(|(c, _)| c.len_utf8())
                .sum();
            let from_end = (was.len().saturating_sub(pin.at as usize)).min(stays);
            let at = if is_before { now.len() - from_end } else { 0 };
            object.anchor = Anchor::Paragraph(near, pin.moved_to(at));
            // It follows the text, which is no move of its own (W148).
            self.untracked(|edit| edit.replace_object(object))?;
        }
        Ok(())
    }

    /// Locks objects, or unlocks them (OBJ-07).
    pub fn lock_objects(&mut self, ids: &[NodeId], locked: bool) -> Result<(), ModelError> {
        for &id in ids {
            let mut object = self.object(id)?.clone();
            if object.locked != locked {
                object.locked = locked;
                self.replace_object(object)?;
            }
        }
        Ok(())
    }

    /// Removes objects, leaving the locked ones. A linked text box
    /// leaves the boxes before and after it linked to each other, and the
    /// first of linked boxes leaves its text to the next (OBJ-13). The
    /// objects in the text of an object go with it (W106), and a group
    /// goes with its last object.
    pub fn delete_objects(&mut self, ids: &[NodeId]) -> Result<(), ModelError> {
        for mut object in self.unlocked(ids)? {
            while let Some(group) = self.document().objects().holder_of(object.id)
                && group.members().len() == 1
            {
                object = group.clone();
            }
            let inner = crate::objects_in_texts([&object]);
            if let ObjectKind::TextBox(text) = &object.kind {
                self.unlink_text_box(object.id, text)?;
            }
            if let Some(mark) = self.document().object_mark(object.id) {
                self.remove_mark(mark)?;
            } else if let Some(&(story, mark)) =
                self.document().story_object_marks().get(&object.id)
            {
                self.remove_story_mark(story, mark)?;
            } else {
                self.remove_cell_mark(object.id)?;
            }
            self.remove_object(object.id)?;
            self.remove_unmarked_objects(&inner)?;
        }
        Ok(())
    }

    /// Takes a text box out of the boxes it is linked with.
    pub(crate) fn unlink_text_box(
        &mut self,
        id: NodeId,
        text: &crate::object::TextBox,
    ) -> Result<(), ModelError> {
        let before = self
            .document()
            .objects()
            .iter()
            .find_map(|o| match &o.kind {
                ObjectKind::TextBox(t) if t.next == Some(id) => Some(o.clone()),
                _ => None,
            });
        match before {
            Some(mut before) => {
                if let ObjectKind::TextBox(t) = &mut before.kind {
                    t.next = text.next;
                }
                let head = self.document().text_box_head(before.id);
                self.replace_object(before)?;
                // What is left of the thread stays one (PXV-13).
                self.set_text_box_thread(head, true)
            }
            None => {
                let Some(next) = text.next else {
                    return Ok(());
                };
                let Some(mut after) = self.document().objects().get(next).cloned() else {
                    return Ok(());
                };
                if let ObjectKind::TextBox(t) = &mut after.kind {
                    // The paragraphs change boxes, so the box about to
                    // go gives them up first.
                    let mut emptied = self.object(id)?.clone();
                    if let ObjectKind::TextBox(e) = &mut emptied.kind {
                        let style = text
                            .paragraphs
                            .first()
                            .map(crate::text::Paragraph::style)
                            .unwrap_or_else(|| self.document().styles().default_paragraph());
                        let empty = crate::text::Paragraph::new(self.new_id(), style);
                        e.paragraphs = std::sync::Arc::from([empty]);
                        e.next = None;
                    }
                    self.replace_object(emptied)?;
                    t.paragraphs = text.paragraphs.clone();
                    t.thread = true;
                }
                self.replace_object(after)
            }
        }
    }

    /// Marks the first box of a thread as in a thread, or not.
    fn set_text_box_thread(&mut self, head: NodeId, thread: bool) -> Result<(), ModelError> {
        let mut object = self.object(head)?.clone();
        match &mut object.kind {
            ObjectKind::TextBox(t) if t.thread != thread => t.thread = thread,
            _ => return Ok(()),
        }
        self.replace_object(object)
    }

    /// Starts a thread with a text box, as its circle does in Pages: the
    /// box is numbered 1 in it, and other boxes can be added (PXV-13). A
    /// box already in a thread stays as it is.
    pub fn start_text_box_thread(&mut self, id: NodeId) -> Result<(), ModelError> {
        let head = self.document().text_box_head(id);
        self.set_text_box_thread(head, true)
    }

    /// Takes a text box out of its thread, as Remove from Thread does
    /// (PXV-13): the boxes before and after it are linked to each other,
    /// and the first box leaves its text to the next. The box is left
    /// empty when it had none of the text, and in no thread.
    pub fn remove_from_text_box_thread(&mut self, id: NodeId) -> Result<(), ModelError> {
        let object = self.object(id)?.clone();
        let ObjectKind::TextBox(text) = &object.kind else {
            return Ok(());
        };
        let head = self.document().text_box_head(id);
        if head == id && text.next.is_none() {
            return self.set_text_box_thread(id, false);
        }
        self.unlink_text_box(id, text)?;
        let mut object = self.object(id)?.clone();
        if let ObjectKind::TextBox(t) = &mut object.kind {
            t.next = None;
            t.thread = false;
        }
        self.replace_object(object)
    }

    /// Moves a text box out of its thread into a new one of its own, as
    /// Create New Thread does (PXV-13).
    pub fn new_text_box_thread(&mut self, id: NodeId) -> Result<(), ModelError> {
        self.remove_from_text_box_thread(id)?;
        self.start_text_box_thread(id)
    }

    /// Moves a text box to the end of another thread, by one of its
    /// boxes, as choosing the thread in the menu of the box does
    /// (PXV-13). Its text goes with it, at the end of that of the thread.
    pub fn move_to_text_box_thread(
        &mut self,
        id: NodeId,
        thread: NodeId,
    ) -> Result<(), ModelError> {
        let document = self.document();
        let head = document.text_box_head(thread);
        if document.text_box_head(id) == head
            || !matches!(
                document.objects().get(head).map(|o| &o.kind),
                Some(ObjectKind::TextBox(_))
            )
        {
            return Ok(());
        }
        self.remove_from_text_box_thread(id)?;
        self.link_text_box(head, id)
    }

    /// Puts the boxes of a thread in another order, as Layout Order does
    /// with the order of the pages (PXV-13): the text goes to the box that
    /// becomes the first. `order` has every box of the thread, or nothing
    /// changes.
    pub fn order_text_box_thread(&mut self, order: &[NodeId]) -> Result<(), ModelError> {
        let Some(&first) = order.first() else {
            return Ok(());
        };
        let head = self.document().text_box_head(first);
        let chain = self.document().text_box_chain(head);
        let mut sorted = order.to_vec();
        sorted.sort();
        sorted.dedup();
        let mut had = chain.clone();
        had.sort();
        if sorted != had || order.len() != chain.len() || order == chain.as_slice() {
            return Ok(());
        }
        let Some(ObjectKind::TextBox(old)) =
            self.document().objects().get(head).map(|o| o.kind.clone())
        else {
            return Ok(());
        };
        let style = old
            .paragraphs
            .first()
            .map(crate::text::Paragraph::style)
            .unwrap_or_else(|| self.document().styles().default_paragraph());
        // The old first box gives up the text before the new one takes
        // it, as no two boxes can hold the same paragraphs.
        let mut by_place: Vec<(usize, NodeId)> = order.iter().copied().enumerate().collect();
        by_place.sort_by_key(|&(_, id)| id != head);
        for (i, id) in by_place {
            let mut object = self.object(id)?.clone();
            let ObjectKind::TextBox(t) = &mut object.kind else {
                return Ok(());
            };
            t.next = order.get(i + 1).copied();
            t.thread = i == 0 && old.thread;
            if i == 0 {
                t.paragraphs = old.paragraphs.clone();
            } else if id == head {
                t.paragraphs = Arc::from([crate::text::Paragraph::new(self.new_id(), style)]);
            }
            self.replace_object(object)?;
        }
        Ok(())
    }

    /// Links a text box after the last of the boxes linked from another,
    /// so that the text that does not fit goes on in it (OBJ-13). Its own
    /// text is added at the end of theirs, and its lines run as those of
    /// the first (D-196).
    pub fn link_text_box(&mut self, from: NodeId, to: NodeId) -> Result<(), ModelError> {
        let head = self.document().text_box_head(from);
        let chain = self.document().text_box_chain(head);
        if chain.contains(&to) || self.document().text_box_head(to) != to {
            return Ok(());
        }
        let last = *chain.last().unwrap_or(&head);
        let first = self.object(head)?.text_box();
        let top_to_bottom = first.is_some_and(|text| text.top_to_bottom);
        let mut moved = self.object(to)?.clone();
        let ObjectKind::TextBox(added) = &mut moved.kind else {
            return Ok(());
        };
        let text: Vec<crate::text::Paragraph> = added
            .paragraphs
            .iter()
            .filter(|p| !p.is_empty())
            .cloned()
            .collect();
        let style = added
            .paragraphs
            .first()
            .map(crate::text::Paragraph::style)
            .unwrap_or_else(|| self.document().styles().default_paragraph());
        added.paragraphs =
            std::sync::Arc::from([crate::text::Paragraph::new(self.new_id(), style)]);
        added.top_to_bottom = top_to_bottom;
        self.replace_object(moved)?;
        if !text.is_empty() {
            let mut first = self.object(head)?.clone();
            if let ObjectKind::TextBox(t) = &mut first.kind {
                let mut all = t.paragraphs.to_vec();
                all.extend(text);
                t.paragraphs = all.into();
            }
            self.replace_object(first)?;
        }
        let mut end = self.object(last)?.clone();
        if let ObjectKind::TextBox(t) = &mut end.kind {
            t.next = Some(to);
        }
        self.replace_object(end)
    }

    /// Moves objects in front of others or behind them, keeping their
    /// order among themselves (OBJ-04). They pass only the objects that
    /// `among` takes, those of their page: one of another page would change
    /// nothing that shows. Those inside a group pass the objects of the
    /// group (D-154).
    pub fn layer_objects(
        &mut self,
        ids: &[NodeId],
        among: impl Fn(&Object) -> bool,
        layer: Layer,
    ) -> Result<(), ModelError> {
        let moving = self.unlocked(ids)?;
        if moving.is_empty() {
            return Ok(());
        }
        let objects = self.document().objects();
        let moving: Vec<NodeId> = moving.iter().map(|o| o.id).collect();
        if let Some(group) = objects.holder_of(moving[0]) {
            let ids = group.members().iter().map(|m| m.id).collect();
            let order = layered(ids, &moving, layer);
            let members = order.iter().filter_map(|id| objects.get(*id));
            let mut group = group.clone();
            group.kind = ObjectKind::Group(members.cloned().collect());
            return self.replace_object(group);
        }
        let mut all: Vec<NodeId> = objects.iter().map(|o| o.id).collect();
        let (places, order): (Vec<usize>, Vec<NodeId>) = objects
            .iter()
            .enumerate()
            .filter(|(_, o)| among(o))
            .map(|(i, o)| (i, o.id))
            .unzip();
        let order = layered(order, &moving, layer);
        for (place, id) in places.into_iter().zip(order) {
            all[place] = id;
        }
        for (index, id) in all.into_iter().enumerate() {
            if self.document().objects().index_of(id) != Some(index) {
                let object = self.object(id)?.clone();
                self.remove_object(id)?;
                self.insert_object(index, object)?;
            }
        }
        Ok(())
    }

    /// Adds copies of objects in front of the others, with identifiers
    /// of their own, and returns those identifiers in the same order
    /// (OBJ-22). A connection line among them stays joined to the copies
    /// of the objects it joined. Objects in the text are not copied, as
    /// each is a character of it, but those among them in the texts of
    /// the others, which the copies of those texts hold copies of
    /// (W106). Each copy shares its origin with the
    /// object it copies, which takes one if it has none and is in the
    /// document (IOP-33).
    ///
    /// A copy copies no object of a page template, so that Reapply Page
    /// Template leaves it (W095).
    pub fn add_copies(&mut self, objects: &[Object]) -> Result<Vec<NodeId>, ModelError> {
        self.add_copies_with(objects, false)
    }

    /// Adds copies of objects as [`Self::add_copies`] does, keeping the
    /// objects of page templates they copy: those of a page put back or
    /// copied with its template (W095).
    pub(crate) fn add_copies_of_template(
        &mut self,
        objects: &[Object],
    ) -> Result<Vec<NodeId>, ModelError> {
        self.add_copies_with(objects, true)
    }

    fn add_copies_with(
        &mut self,
        objects: &[Object],
        templates: bool,
    ) -> Result<Vec<NodeId>, ModelError> {
        // The objects in the texts of those copied, given with them in the
        // text, which the copies of their texts take copies of (W106).
        let given = objects;
        let objects: Vec<Object> = objects
            .iter()
            .filter(|o| o.anchor != Anchor::InText)
            .map(|o| self.with_origin(o))
            .collect::<Result<_, _>>()?;
        let objects: Vec<&Object> = objects.iter().collect();
        let mut copies = Vec::with_capacity(objects.len());
        for object in &objects {
            let mut copy = self.renumbered_object(object)?;
            if !templates {
                copy.template_object = None;
            }
            copies.push(copy);
        }
        crate::connection::join_copies(&mut copies, &objects);
        let mut ids = Vec::with_capacity(copies.len());
        for (mut copy, source) in copies.into_iter().zip(&objects) {
            self.copy_text_objects(&mut copy, given, &mut vec![source.id])?;
            self.copy_cell_objects(&mut copy, source, given)?;
            let here = self.document().objects().get(source.id);
            if matches!(source.kind, ObjectKind::Table(_))
                && here.is_some_and(|own| own.kind == source.kind)
            {
                self.copied.insert(copy.id, source.id);
            }
            ids.push(copy.id);
            self.add_object(copy)?;
        }
        Ok(ids)
    }

    /// Adds copies of the objects of some marks, for a copy of the text
    /// that holds the marks, and returns the copy of each. The objects
    /// and those in their texts are in `given`; a mark whose object is
    /// not there has none.
    pub fn copy_marked_objects(
        &mut self,
        marks: &[NodeId],
        given: &[Object],
    ) -> Result<HashMap<NodeId, NodeId>, ModelError> {
        let by_id: HashMap<NodeId, &Object> = given.iter().map(|o| (o.id, o)).collect();
        let mut copies = HashMap::new();
        for &id in marks {
            let Some(source) = by_id.get(&id) else {
                continue;
            };
            if copies.contains_key(&id) {
                continue;
            }
            let mut copy = self.renumbered_object(source)?;
            self.copy_text_objects(&mut copy, given, &mut vec![id])?;
            self.copy_cell_objects(&mut copy, source, given)?;
            copies.insert(id, copy.id);
            self.add_object(copy)?;
        }
        Ok(copies)
    }

    /// Gives the marks in the text of a copy of an object, and in those of
    /// the objects of a group, copies of the objects they hold, added to
    /// the document: those of `given` (W106). A mark whose object is not
    /// given goes, and so does one whose object holds the text it is in,
    /// as `within` has them.
    fn copy_text_objects(
        &mut self,
        copy: &mut Object,
        given: &[Object],
        within: &mut Vec<NodeId>,
    ) -> Result<(), ModelError> {
        if let ObjectKind::Group(members) = &copy.kind {
            let mut members = members.to_vec();
            for member in &mut members {
                self.copy_text_objects(member, given, within)?;
            }
            copy.kind = ObjectKind::Group(members.into());
        }
        let Some(text) = copy.text_box() else {
            return Ok(());
        };
        if crate::marks_in(&text.paragraphs).is_empty() {
            return Ok(());
        }
        let mut paragraphs = text.paragraphs.to_vec();
        for paragraph in &mut paragraphs {
            let mut runs = Vec::new();
            for mut run in paragraph.runs().cloned() {
                if let Some(Some(crate::Field::ObjectMark { object })) = run.attrs.field {
                    let source = given.iter().find(|o| o.id == object).cloned();
                    let Some(source) = source.filter(|s| !within.contains(&s.id)) else {
                        continue;
                    };
                    let mut inner = self.renumbered_object(&source)?;
                    inner.anchor = Anchor::InText;
                    inner.template_object = None;
                    within.push(source.id);
                    self.copy_text_objects(&mut inner, given, within)?;
                    within.pop();
                    run.attrs.field = Some(Some(crate::Field::ObjectMark { object: inner.id }));
                    self.add_object(inner)?;
                }
                runs.push(run);
            }
            *paragraph = crate::Paragraph::from_runs(
                paragraph.id(),
                paragraph.style(),
                paragraph.attrs().clone(),
                runs,
            )?;
        }
        if let Some(text) = copy.text_box_mut() {
            text.paragraphs = paragraphs.into();
        }
        Ok(())
    }

    /// Gives the cells of a copy of a table copies of the objects in the
    /// lines of the cells of the table it copies, added to the document:
    /// those of `given` (W106). One not given is left out.
    fn copy_cell_objects(
        &mut self,
        copy: &mut Object,
        source: &Object,
        given: &[Object],
    ) -> Result<(), ModelError> {
        let (ObjectKind::Table(from), ObjectKind::Table(to)) = (&source.kind, &mut copy.kind)
        else {
            return Ok(());
        };
        let cells = from.cell_objects();
        if cells.is_empty() {
            return Ok(());
        }
        let to = std::sync::Arc::make_mut(to);
        for ((r, c), id) in cells {
            let Some(source) = given.iter().find(|o| o.id == NodeId::from_nonzero(id)) else {
                continue;
            };
            let mut inner = self.renumbered_object(source)?;
            inner.anchor = Anchor::InText;
            inner.template_object = None;
            self.copy_text_objects(&mut inner, given, &mut vec![source.id])?;
            let cell = to.cell_mut(r, c);
            let mut ids = cell.objects.to_vec();
            ids.push(inner.id.nonzero());
            cell.objects = ids.into();
            self.add_object(inner)?;
        }
        Ok(())
    }

    /// An object to copy, with an origin: its own, or a new one, which
    /// the object in the document with its identifier takes too, if that
    /// is the same object and has none (IOP-33).
    fn with_origin(&mut self, object: &Object) -> Result<Object, ModelError> {
        let mut object = object.clone();
        if object.origin.is_some() {
            return Ok(object);
        }
        let source = self
            .document()
            .objects()
            .get(object.id)
            .filter(|source| source.kind == object.kind)
            .cloned();
        match source {
            Some(Object {
                origin: Some(origin),
                ..
            }) => object.origin = Some(origin),
            Some(source) => {
                let origin = new_origin();
                object.origin = Some(origin);
                self.replace_object(Object {
                    origin: Some(origin),
                    ..source
                })?;
            }
            None => object.origin = Some(new_origin()),
        }
        Ok(object)
    }

    /// Adds copies of objects moved by `dx` across and `dy` down, as
    /// Duplicate does, and returns their identifiers, from back to front
    /// (OBJ-22). Those of an object inside a group are out of it, and the
    /// copy of one in the text stands after it there (B-124-media AC-23).
    pub fn duplicate_objects(
        &mut self,
        ids: &[NodeId],
        dx: Length,
        dy: Length,
    ) -> Result<Vec<NodeId>, ModelError> {
        let chosen = self.chosen(ids)?;
        let (in_text, floating): (Vec<Object>, Vec<Object>) =
            chosen.into_iter().partition(|o| o.anchor == Anchor::InText);
        let mut objects: Vec<Object> = floating.iter().map(|o| translated(o, dx, dy)).collect();
        // With the objects in their texts (W106).
        let nested = self.document().objects_in_texts_of(&objects);
        objects.extend(nested);
        let mut copies = self.add_copies(&objects)?;
        for object in in_text {
            copies.extend(self.duplicate_in_text(&object)?);
        }
        Ok(copies)
    }

    /// Adds copies of objects of a group to the group, moved by `dx` across
    /// and `dy` down from where they show, and returns their identifiers
    /// (D-154).
    pub fn duplicate_in_group(
        &mut self,
        ids: &[NodeId],
        dx: Length,
        dy: Length,
    ) -> Result<Vec<NodeId>, ModelError> {
        let chosen = self.chosen(ids)?;
        let mut objects: Vec<Object> = chosen.iter().map(|o| translated(o, dx, dy)).collect();
        // With the objects in their texts (W106).
        let nested = self.document().objects_in_texts_of(&objects);
        objects.extend(nested);
        self.add_copies_beside(&objects, ids[0])
    }

    /// Adds copies of objects to the group that holds `beside`, in front of
    /// its objects and where `objects` show, and returns their identifiers.
    /// The group grows to hold them, as in Keynote (D-154).
    pub fn add_copies_beside(
        &mut self,
        objects: &[Object],
        beside: NodeId,
    ) -> Result<Vec<NodeId>, ModelError> {
        let ids = self.add_copies(objects)?;
        let held = self.document().objects();
        let Some(group) = held.holder_of(beside).cloned() else {
            return Ok(ids);
        };
        let mut members = group.members().to_vec();
        for &id in &ids {
            let mut copy = held.held_in(group.id, self.object(id)?.clone());
            copy.untrack();
            members.push(copy);
        }
        for &id in &ids {
            self.remove_object(id)?;
        }
        self.replace_object(group.framed(members))?;
        Ok(ids)
    }

    /// Adds an object, given as the group that holds `beside` would hold it,
    /// to that group, in front of its objects; or to the page, when no group
    /// holds `beside`.
    pub fn add_object_beside(&mut self, object: Object, beside: NodeId) -> Result<(), ModelError> {
        let Some(group) = self.document().objects().holder_of(beside).cloned() else {
            return self.add_object(object);
        };
        let mut members = group.members().to_vec();
        members.push(object);
        self.replace_object(group.framed(members))
    }

    /// Groups objects into one, where the frontmost of them was, and
    /// returns its identifier (OBJ-06). They must move with the same
    /// thing, and not be locked. Some of the objects of a group make a
    /// group inside it (D-154).
    pub fn group_objects(&mut self, ids: &[NodeId]) -> Result<Option<NodeId>, ModelError> {
        let members = self.unlocked(ids)?;
        if members.len() < 2 {
            return Ok(None);
        }
        let anchor = members[0].anchor;
        let objects = self.document().objects();
        if let Some(holder) = objects.holder_of(members[0].id).cloned() {
            return self.group_inside(&holder, &members);
        }
        if members.iter().any(|o| objects.index_of(o.id).is_none()) {
            return Ok(None);
        }
        // Objects in the text are each a character of it.
        if anchor == Anchor::InText || members.iter().any(|o| o.anchor != anchor) {
            return Ok(None);
        }
        let index = members
            .iter()
            .filter_map(|o| objects.index_of(o.id))
            .max()
            .unwrap_or(0)
            + 1
            - members.len();
        let frame = frame_of_group(&members).unwrap_or_default();
        for object in &members {
            self.remove_object(object.id)?;
        }
        // Grouped, they are no longer in the changes that moved them,
        // which they leave as they are (W148).
        let members: Vec<Object> = members
            .into_iter()
            .map(|mut o| {
                o.untrack();
                o
            })
            .collect();
        let id = self.new_id();
        let mut group = Object::new(id, ObjectKind::Group(Arc::from(members)), frame);
        group.anchor = anchor;
        self.insert_object(index, group)?;
        Ok(Some(id))
    }

    /// Groups some of the objects of a group, where the frontmost of them
    /// was. All of them are a group already.
    fn group_inside(
        &mut self,
        holder: &Object,
        chosen: &[Object],
    ) -> Result<Option<NodeId>, ModelError> {
        let (inner, mut members): (Vec<Object>, Vec<Object>) =
            (holder.members().iter().cloned()).partition(|m| chosen.iter().any(|o| o.id == m.id));
        if inner.len() < chosen.len() || members.is_empty() {
            return Ok(None);
        }
        let front = inner.last().map(|o| o.id);
        let after = (holder.members().iter().rev())
            .take_while(|m| Some(m.id) != front)
            .count();
        let id = self.new_id();
        let frame = frame_of_group(&inner).unwrap_or_default();
        let mut group = Object::new(id, ObjectKind::Group(Arc::from(inner)), frame);
        group.anchor = holder.anchor;
        members.insert(members.len() - after, group);
        self.replace_object(holder.framed(members))?;
        Ok(Some(id))
    }

    /// Breaks groups into their objects, in their place, and returns the
    /// identifiers of those objects (OBJ-06). Those of a group inside
    /// another are then objects of that one.
    pub fn ungroup_objects(&mut self, ids: &[NodeId]) -> Result<Vec<NodeId>, ModelError> {
        let mut freed = Vec::new();
        for group in self.unlocked(ids)? {
            let grouped = matches!(group.kind, ObjectKind::Group(_));
            if !grouped {
                continue;
            }
            if let Some(holder) = self.document().objects().holder_of(group.id).cloned() {
                let mut members = Vec::new();
                for member in holder.members() {
                    if member.id == group.id {
                        freed.extend(member.members().iter().map(|m| m.id));
                        members.extend(member.loosened());
                    } else {
                        members.push(member.clone());
                    }
                }
                self.replace_object(holder.framed(members))?;
                continue;
            }
            if group.anchor == Anchor::InText {
                continue;
            }
            let Some(index) = self.document().objects().index_of(group.id) else {
                continue;
            };
            self.remove_object(group.id)?;
            for (i, mut member) in group.loosened().into_iter().enumerate() {
                member.untrack();
                // While it was in the group another box may have taken the
                // one after it, which goes on from one box alone.
                if let ObjectKind::TextBox(text) = &mut member.kind {
                    let before = self.document().objects().boxes_before();
                    text.next = text.next.filter(|next| !before.contains_key(next));
                }
                freed.push(member.id);
                self.insert_object(index + i, member)?;
            }
        }
        Ok(freed)
    }

    /// Lines up objects by their frames (OBJ-05).
    pub fn align_objects(
        &mut self,
        ids: &[NodeId],
        alignment: ObjectAlignment,
    ) -> Result<(), ModelError> {
        let objects = self.unlocked(ids)?;
        let Some(all) = union(objects.iter().map(|o| o.frame)) else {
            return Ok(());
        };
        let half = |l: Length| Length::from_millipoints(l.millipoints() / 2);
        for object in objects {
            let f = object.frame;
            let (dx, dy) = match alignment {
                ObjectAlignment::Left => (all.x - f.x, Length::ZERO),
                ObjectAlignment::Center => {
                    (all.x + half(all.width) - f.x - half(f.width), Length::ZERO)
                }
                ObjectAlignment::Right => (all.x + all.width - f.x - f.width, Length::ZERO),
                ObjectAlignment::Top => (Length::ZERO, all.y - f.y),
                ObjectAlignment::Middle => (
                    Length::ZERO,
                    all.y + half(all.height) - f.y - half(f.height),
                ),
                ObjectAlignment::Bottom => (Length::ZERO, all.y + all.height - f.y - f.height),
            };
            if dx != Length::ZERO || dy != Length::ZERO {
                self.replace_shown(translated(&object, dx, dy))?;
            }
        }
        Ok(())
    }

    /// Spreads objects so that the room between each and the next is the
    /// same, leaving the first and the last where they are (OBJ-05).
    pub fn distribute_objects(
        &mut self,
        ids: &[NodeId],
        distribution: Distribution,
    ) -> Result<(), ModelError> {
        if distribution == Distribution::Evenly {
            self.distribute_objects(ids, Distribution::Horizontally)?;
            return self.distribute_objects(ids, Distribution::Vertically);
        }
        let mut objects = self.unlocked(ids)?;
        if objects.len() < 3 {
            return Ok(());
        }
        let across = distribution == Distribution::Horizontally;
        let start = |f: &Frame| if across { f.x } else { f.y };
        let size = |f: &Frame| if across { f.width } else { f.height };
        objects.sort_by_key(|o| start(&o.frame));
        let first = &objects[0].frame;
        let last = &objects[objects.len() - 1].frame;
        let span = start(last) + size(last) - start(first);
        let taken: i64 = objects
            .iter()
            .map(|o| size(&o.frame).millipoints() as i64)
            .sum();
        let gaps = (objects.len() - 1) as i64;
        let room = (span.millipoints() as i64 - taken) / gaps;
        let mut at = start(first).millipoints() as i64;
        for object in objects {
            let target = Length::from_millipoints(at as i32);
            let shift = target - start(&object.frame);
            at += size(&object.frame).millipoints() as i64 + room;
            if shift == Length::ZERO {
                continue;
            }
            let (dx, dy) = if across {
                (shift, Length::ZERO)
            } else {
                (Length::ZERO, shift)
            };
            self.replace_shown(translated(&object, dx, dy))?;
        }
        Ok(())
    }

    /// Adds a page after page `after` of a page layout document, moving
    /// the objects of the pages after it down by one (INT-03). A word
    /// processing document is left as it is.
    pub fn add_layout_page(&mut self, after: u32) -> Result<(), ModelError> {
        let mut setup = *self.document().page_setup();
        let Some(pages) = setup.layout_pages else {
            return Ok(());
        };
        let later: Vec<Object> = self
            .document()
            .objects()
            .iter()
            .filter(|o| matches!(o.anchor, Anchor::Page(p) if p > after))
            .cloned()
            .collect();
        for mut object in later {
            if let Anchor::Page(p) = object.anchor {
                object.anchor = Anchor::Page(p + 1);
            }
            self.replace_object(object)?;
        }
        // The new page has no template (W095).
        self.change_page_template_pages(|templates| {
            let at = (after as usize + 1).min(templates.len());
            templates.insert(at, None);
        })?;
        setup.layout_pages = Some(pages.saturating_add(1));
        self.insert_slide(after as usize + 1)?;
        // Links to the pages after it follow them (B-079).
        self.follow_pages(|p| Some(if p > after { p + 1 } else { p }))?;
        self.set_page_setup(setup)
    }

    /// Takes page `page` out of a page layout document with the objects
    /// on it, locked ones too, moving the objects of the pages after it up
    /// by one (INT-03). The last page left, and a word processing
    /// document, are left as they are.
    pub fn delete_layout_page(&mut self, page: u32) -> Result<(), ModelError> {
        let mut setup = *self.document().page_setup();
        let Some(pages) = setup.layout_pages else {
            return Ok(());
        };
        if pages <= 1 || page >= pages {
            return Ok(());
        }
        let on_or_after: Vec<Object> = self
            .document()
            .objects()
            .iter()
            .filter(|o| matches!(o.anchor, Anchor::Page(p) if p >= page))
            .cloned()
            .collect();
        for mut object in on_or_after {
            match object.anchor {
                Anchor::Page(p) if p == page => {
                    if let ObjectKind::TextBox(text) = &object.kind {
                        self.unlink_text_box(object.id, text)?;
                    }
                    self.remove_object(object.id)?;
                }
                Anchor::Page(p) => {
                    object.anchor = Anchor::Page(p - 1);
                    self.replace_object(object)?;
                }
                _ => {}
            }
        }
        self.change_page_template_pages(|templates| {
            if (page as usize) < templates.len() {
                templates.remove(page as usize);
            }
        })?;
        setup.layout_pages = Some(pages - 1);
        self.remove_slide(page as usize)?;
        // Links to the page go with it, and those to the pages after it
        // follow them (B-079).
        self.follow_pages(|p| match p.cmp(&page) {
            std::cmp::Ordering::Less => Some(p),
            std::cmp::Ordering::Equal => None,
            std::cmp::Ordering::Greater => Some(p - 1),
        })?;
        self.set_page_setup(setup)
    }

    /// Takes pages out of a page layout document, by index, with the
    /// objects on them; at least one page is left (INT-03, TXT-02).
    pub fn delete_layout_pages(&mut self, pages: &[u32]) -> Result<(), ModelError> {
        let mut pages = pages.to_vec();
        pages.sort_unstable();
        pages.dedup();
        for &page in pages.iter().rev() {
            self.delete_layout_page(page)?;
        }
        Ok(())
    }

    /// Moves pages of a page layout document, by index, with their
    /// objects, to before page `before` as the pages stood, or to the end
    /// when it is their count (EST-16). Gives back the index of the first
    /// moved.
    pub fn move_layout_pages(&mut self, pages: &[u32], before: u32) -> Result<u32, ModelError> {
        let Some(count) = self.document().page_setup().layout_pages else {
            return Ok(0);
        };
        let moved: Vec<u32> = (0..count).filter(|p| pages.contains(p)).collect();
        if moved.is_empty() {
            return Ok(0);
        }
        let before = before.min(count);
        let mut order: Vec<u32> = (0..count).filter(|p| !moved.contains(p)).collect();
        let at = order.iter().take_while(|&&p| p < before).count();
        order.splice(at..at, moved.iter().copied());
        // Where each page goes.
        let mut to = vec![0; count as usize];
        for (new, &old) in order.iter().enumerate() {
            to[old as usize] = new as u32;
        }
        let objects: Vec<Object> = self
            .document()
            .objects()
            .iter()
            .filter(|o| matches!(o.anchor, Anchor::Page(p) if to.get(p as usize).is_some_and(|&n| n != p)))
            .cloned()
            .collect();
        for mut object in objects {
            if let Anchor::Page(p) = object.anchor {
                object.anchor = Anchor::Page(to[p as usize]);
            }
            self.replace_object(object)?;
        }
        self.order_slides(&order)?;
        self.change_page_template_pages(|templates| {
            let old = templates.clone();
            for (new, &from) in order.iter().enumerate() {
                if let (Some(slot), Some(template)) =
                    (templates.get_mut(new), old.get(from as usize))
                {
                    slot.clone_from(template);
                }
            }
        })?;
        // Links to the pages follow them (B-079).
        self.follow_pages(|p| Some(to.get(p as usize).copied().unwrap_or(p)))?;
        Ok(at as u32)
    }

    /// Puts copies of the pages of a clip, with their objects, before page
    /// `before` of a page layout document, or at the end when it is their
    /// count. Gives back the index of the first.
    pub fn paste_layout_pages(
        &mut self,
        before: u32,
        clip: &LayoutPagesClip,
    ) -> Result<u32, ModelError> {
        let mut setup = *self.document().page_setup();
        let Some(count) = setup.layout_pages else {
            return Ok(0);
        };
        let before = before.min(count);
        let added = u32::try_from(clip.pages.len()).unwrap_or(u32::MAX);
        if added == 0 {
            return Ok(before);
        }
        let later: Vec<Object> = self
            .document()
            .objects()
            .iter()
            .filter(|o| matches!(o.anchor, Anchor::Page(p) if p >= before))
            .cloned()
            .collect();
        for mut object in later {
            if let Anchor::Page(p) = object.anchor {
                object.anchor = Anchor::Page(p.saturating_add(added));
            }
            self.replace_object(object)?;
        }
        self.change_page_template_pages(|templates| {
            let at = (before as usize).min(templates.len());
            for i in 0..clip.pages.len() {
                let template = clip.templates.get(i).cloned().flatten();
                templates.insert(at + i, template);
            }
        })?;
        setup.layout_pages = Some(count.saturating_add(added));
        // Links to the pages after them follow those pages, in the copies
        // too (B-079).
        let shifted = move |p: u32| {
            Some(if p >= before {
                p.saturating_add(added)
            } else {
                p
            })
        };
        self.follow_pages(shifted)?;
        for (page, guides) in (before..).zip(&clip.guides) {
            self.paste_guides(page, guides)?;
        }
        for i in 0..clip.pages.len() {
            match clip.slides.get(i) {
                Some(slide) => {
                    self.insert_slide_copy(before as usize + i, slide, &clip.comments)?
                }
                None => self.insert_slide(before as usize + i)?,
            }
        }
        self.set_page_setup(setup)?;
        // The objects keep the template objects they copy only where
        // their page has that template here: pages from another document
        // name objects of its own (W095).
        let templates = self.document().page_templates().clone();
        let objects: Vec<Object> = clip
            .pages
            .iter()
            .zip(before..)
            .enumerate()
            .flat_map(|(i, (objects, page))| {
                let template = clip
                    .templates
                    .get(i)
                    .cloned()
                    .flatten()
                    .and_then(|name| templates.get(&name).cloned());
                objects.iter().map(move |o| Object {
                    anchor: Anchor::Page(page),
                    template_object: o.template_object.filter(|id| {
                        template
                            .as_ref()
                            .is_some_and(|t| t.objects.iter().any(|t| t.id == *id))
                    }),
                    ..o.clone()
                })
            })
            .collect();
        let mut objects: Vec<Object> = objects;
        crate::page_links::renumber_objects(&mut objects, &shifted)?;
        self.add_copies_of_template(&objects)?;
        Ok(before)
    }

    /// Puts copies of pages of a page layout document after the last of
    /// them. Gives back the index of the first copy.
    pub fn duplicate_layout_pages(&mut self, pages: &[u32]) -> Result<u32, ModelError> {
        let clip = self.document().copy_layout_pages(pages);
        let after = pages.iter().copied().max().map_or(0, |p| p + 1);
        self.paste_layout_pages(after, &clip)
    }
}

/// A style that the whole text of an object takes when the object is
/// selected rather than its text (STY-02).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextStyling {
    /// A paragraph style, with or without the attributes set over it
    /// (STY-04).
    Paragraph {
        /// The style.
        style: crate::StyleId,
        /// Whether the attributes set over it go.
        clean: bool,
    },
    /// A character style, or none, with or without the attributes set
    /// over it.
    Character {
        /// The style.
        style: Option<crate::StyleId>,
        /// Whether the attributes set over it go.
        clean: bool,
    },
}

impl Edit {
    /// Gives the whole text of an object, a text box or a shape with
    /// text, a paragraph or a character style, as Pages does when the
    /// object is selected (STY-02). Other objects stay as they are.
    pub fn style_object_text(
        &mut self,
        id: NodeId,
        styling: TextStyling,
    ) -> Result<(), ModelError> {
        let Some(mut object) = self.document().objects().get(id).cloned() else {
            return Err(ModelError::UnknownObject(id));
        };
        let Some(text) = object.text_box_mut() else {
            return Ok(());
        };
        let paragraphs = text
            .paragraphs
            .iter()
            .map(|p| {
                let (style, mut attrs) = match styling {
                    TextStyling::Paragraph { style, clean: true } => (style, p.attrs().structure()),
                    TextStyling::Paragraph { style, .. } => (style, p.attrs().clone()),
                    TextStyling::Character { .. } => (p.style(), p.attrs().clone()),
                };
                if let TextStyling::Paragraph { .. } = styling {
                    // A new paragraph style takes the place of a list.
                    attrs.list_style = None;
                }
                let runs = p.runs().cloned().map(|mut run| {
                    match styling {
                        TextStyling::Paragraph { clean: true, .. } => {
                            run.attrs = run.attrs.text_bound()
                        }
                        TextStyling::Character { style, clean } => {
                            run.style = style;
                            if clean {
                                run.attrs = run.attrs.text_bound();
                            }
                        }
                        TextStyling::Paragraph { .. } => {}
                    }
                    run
                });
                crate::text::Paragraph::from_runs(p.id(), style, attrs, runs)
            })
            .collect::<Result<Vec<_>, _>>()?;
        text.paragraphs = paragraphs.into();
        if self.document().objects().get(id) == Some(&object) {
            return Ok(());
        }
        self.replace_object(object)
    }
}

/// Pages of a page layout document, copied with the objects on them, to
/// paste (EST-16).
#[derive(Clone, Debug, PartialEq)]
pub struct LayoutPagesClip {
    /// The objects of each page, from back to front.
    pages: Vec<Vec<Object>>,
    /// The slides of the pages, when they come from a presentation.
    slides: Vec<crate::Slide>,
    /// The comments on those slides themselves.
    comments: Vec<crate::Comment>,
    /// The page template of each page (W095).
    templates: Vec<Option<Arc<str>>>,
    /// The guides fixed on each page (OBJ-28).
    guides: Vec<Vec<crate::FixedGuide>>,
}

impl crate::Document {
    /// Copies pages of a page layout document, by index, in order, with
    /// the objects fixed on them.
    pub fn copy_layout_pages(&self, pages: &[u32]) -> LayoutPagesClip {
        let count = self.page_setup().layout_pages.unwrap_or(0);
        let copied = (0..count)
            .filter(|p| pages.contains(p))
            .map(|page| {
                self.objects()
                    .iter()
                    .filter(|o| o.anchor == Anchor::Page(page))
                    .cloned()
                    .collect()
            })
            .collect();
        let slides: Vec<crate::Slide> = (0..count)
            .filter(|p| pages.contains(p))
            .filter_map(|p| self.slide(p))
            .cloned()
            .collect();
        let on_them = |c: &&crate::Comment| {
            c.surface
                .is_some_and(|on| slides.iter().any(|s| s.id == on.id))
        };
        let comments = self.comments().iter().filter(on_them).cloned().collect();
        let templates = (0..count)
            .filter(|p| pages.contains(p))
            .map(|p| self.page_templates().of_page(p).cloned())
            .collect();
        let guides = (0..count)
            .filter(|p| pages.contains(p))
            .map(|p| self.guides_of(p).collect())
            .collect();
        LayoutPagesClip {
            pages: copied,
            slides,
            comments,
            templates,
            guides,
        }
    }
}

/// An origin for the copies of an object that has none: a number no other
/// object is likely to have, in this document or another (IOP-33).
pub fn new_origin() -> u64 {
    use std::hash::{BuildHasher, Hasher};
    use std::sync::atomic::{AtomicU64, Ordering};
    static COUNT: AtomicU64 = AtomicU64::new(0);
    let mut hasher = std::collections::hash_map::RandomState::new().build_hasher();
    hasher.write_u64(COUNT.fetch_add(1, Ordering::Relaxed));
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos() as u64);
    hasher.write_u64(now);
    hasher.finish().max(1)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::object::Shape;
    use crate::{Document, Editor};

    #[test]
    fn obj_01_an_object_goes_to_the_paragraph_that_takes_the_text_of_its_own() {
        let mut editor = Editor::new(Document::new_word_processing());
        let first = editor.document().body().get(0).unwrap().id();
        let (second, third) = editor
            .edit("Typing", |e| {
                let end = e.insert_text(crate::Position::new(first, 0), "one\ntwo\nthree")?;
                Ok((e.document().body().get(1).unwrap().id(), end.paragraph))
            })
            .unwrap();
        let object = add(&mut editor, 10.0, 20.0, 30.0, 40.0);
        let anchor = |editor: &Editor| editor.document().objects().get(object).unwrap().anchor;
        let frame = Frame::from_pt(10.0, 20.0, 30.0, 40.0);
        editor
            .edit("Place", |e| {
                e.place_object(object, Anchor::Paragraph(second, crate::Pin::START), frame)
            })
            .unwrap();
        // Joined with the paragraph before, as Backspace at its start does.
        editor.edit("Typing", |e| e.join_with_next(first)).unwrap();
        let seam = crate::Pin {
            at: 3,
            down: Length::ZERO,
        };
        assert_eq!(anchor(&editor), Anchor::Paragraph(first, seam));
        editor.undo().unwrap();
        assert_eq!(
            anchor(&editor),
            Anchor::Paragraph(second, crate::Pin::START)
        );
        editor.redo().unwrap();
        // The first paragraph goes: the object goes to the one after it.
        editor
            .edit("Cut", |e| {
                e.apply(crate::Op::RemoveParagraph { paragraph: first })
            })
            .unwrap();
        assert_eq!(anchor(&editor), Anchor::Paragraph(third, crate::Pin::START));
    }

    #[test]
    fn b313_a_pin_keeps_its_place_in_the_text() {
        use crate::{Pin, Position};
        let mut editor = Editor::new(Document::new_word_processing());
        let start = editor.document().start();
        let (first, second, object) = editor
            .edit("Text", |e| {
                let end = e.insert_text(start, "One line")?;
                let next = e.split_paragraph(end)?;
                e.insert_text(next, "Some words of text")?;
                let kind = ObjectKind::Shape(Shape::Rectangle);
                let object = Object::new(e.new_id(), kind, Frame::from_pt(10.0, 20.0, 30.0, 40.0));
                let id = object.id;
                e.add_object(object)?;
                Ok((start.paragraph, next.paragraph, id))
            })
            .unwrap();
        let down = Length::from_pt(12.0);
        // After "Some words".
        let pin = |at| Pin { at, down };
        editor
            .edit("Place", |e| {
                let frame = Frame::from_pt(10.0, 20.0, 30.0, 40.0);
                e.place_object(object, Anchor::Paragraph(second, pin(10)), frame)
            })
            .unwrap();
        let anchor = |editor: &Editor| editor.document().objects().get(object).unwrap().anchor;
        let at = |offset| Position::new(second, offset);
        let mut check = |what: &str, change: &dyn Fn(&mut Edit) -> Result<(), ModelError>, to| {
            editor.edit("Typing", change).unwrap();
            assert_eq!(anchor(&editor), to, "{what}");
            editor.undo().unwrap();
            assert_eq!(
                anchor(&editor),
                Anchor::Paragraph(second, pin(10)),
                "{what}"
            );
        };
        let same = |at| Anchor::Paragraph(second, pin(at));
        check("before", &|e| e.insert_text(at(4), "ç").map(drop), same(12));
        check(
            "at it",
            &|e| e.insert_text(at(10), " x").map(drop),
            same(12),
        );
        check("after", &|e| e.insert_text(at(12), "x").map(drop), same(10));
        check(
            "gone before",
            &|e| e.delete(at(0), at(5)).map(drop),
            same(5),
        );
        check(
            "gone around",
            &|e| e.delete(at(5), at(14)).map(drop),
            same(5),
        );
        check(
            "split after",
            &|e| e.split_paragraph(at(10)).map(drop),
            same(10),
        );
        check(
            "joined",
            &|e| e.join_with_next(first),
            Anchor::Paragraph(first, pin(18)),
        );
        check(
            "gone from the paragraph before",
            &|e| e.delete(Position::new(first, 3), at(5)).map(drop),
            Anchor::Paragraph(first, pin(8)),
        );
        check(
            "gone from the paragraph before to past it",
            &|e| e.delete(Position::new(first, 3), at(14)).map(drop),
            Anchor::Paragraph(first, pin(3)),
        );
        // Split before it, it goes with its words.
        editor
            .edit("Typing", |e| e.split_paragraph(at(5)).map(drop))
            .unwrap();
        let third = editor.document().body().get(2).unwrap().id();
        assert_eq!(anchor(&editor), Anchor::Paragraph(third, pin(5)));
        editor.undo().unwrap();
        assert_eq!(anchor(&editor), same(10));
    }

    fn add(editor: &mut Editor, x: f64, y: f64, w: f64, h: f64) -> NodeId {
        editor
            .edit("Arrange", |e| {
                let id = e.new_id();
                e.add_object(Object::new(
                    id,
                    ObjectKind::Shape(Shape::Rectangle),
                    Frame::from_pt(x, y, w, h),
                ))?;
                Ok(id)
            })
            .unwrap()
    }

    fn frame(editor: &Editor, id: NodeId) -> (f64, f64, f64, f64) {
        let f = editor.document().objects().get(id).unwrap().frame;
        (f.x.to_pt(), f.y.to_pt(), f.width.to_pt(), f.height.to_pt())
    }

    fn order(editor: &Editor) -> Vec<NodeId> {
        editor.document().objects().iter().map(|o| o.id).collect()
    }

    #[test]
    fn obj_23_obj_32_obj_34_objects_move_rotate_and_flip_but_not_when_locked() {
        let mut editor = Editor::new(Document::new_word_processing());
        let a = add(&mut editor, 10.0, 10.0, 50.0, 20.0);
        let b = add(&mut editor, 100.0, 10.0, 50.0, 20.0);
        editor
            .edit("Arrange", |e| e.lock_objects(&[b], true))
            .unwrap();
        editor
            .edit("Arrange", |e| {
                e.move_objects(&[a, b], Length::from_pt(5.0), Length::from_pt(-2.0))
            })
            .unwrap();
        assert_eq!(frame(&editor, a), (15.0, 8.0, 50.0, 20.0));
        assert_eq!(frame(&editor, b), (100.0, 10.0, 50.0, 20.0));
        editor
            .edit("Arrange", |e| e.rotate_objects(&[a], -9000))
            .unwrap();
        editor
            .edit("Arrange", |e| e.flip_objects(&[a], true))
            .unwrap();
        let object = editor.document().objects().get(a).unwrap();
        assert_eq!(object.rotation, 27_000);
        assert!(object.flip_horizontal && !object.flip_vertical);
        editor
            .edit("Arrange", |e| e.delete_objects(&[a, b]))
            .unwrap();
        assert_eq!(order(&editor), vec![b]);
        editor.undo().unwrap();
        assert_eq!(order(&editor), vec![a, b]);
    }

    #[test]
    fn obj_22_copies_get_ids_of_their_own_and_keep_their_lines_joined() {
        let mut editor = Editor::new(Document::new_word_processing());
        let a = add(&mut editor, 10.0, 10.0, 50.0, 20.0);
        let b = add(&mut editor, 100.0, 10.0, 50.0, 20.0);
        let line = editor
            .edit("Arrange", |e| {
                let id = e.new_id();
                e.add_object(Object::new(
                    id,
                    ObjectKind::Shape(Shape::Connection(crate::Connection {
                        start: Some(a),
                        end: Some(b),
                        from: (0, 5_000),
                        to: (10_000, 5_000),
                        ..crate::Connection::default()
                    })),
                    Frame::from_pt(60.0, 20.0, 40.0, 0.0),
                ))?;
                Ok(id)
            })
            .unwrap();
        // Duplicate: copies a little lower and to the right, in front.
        let copies = editor
            .edit("Duplicate", |e| {
                e.duplicate_objects(&[line, a, b], Length::from_pt(9.0), Length::from_pt(9.0))
            })
            .unwrap();
        assert_eq!(copies.len(), 3);
        assert_eq!(order(&editor)[..3], [a, b, line]);
        assert_eq!(order(&editor)[3..], copies[..]);
        assert!(copies.iter().all(|c| ![a, b, line].contains(c)));
        assert_eq!(frame(&editor, copies[0]), (19.0, 19.0, 50.0, 20.0));
        let ObjectKind::Shape(Shape::Connection(joined)) =
            &editor.document().objects().get(copies[2]).unwrap().kind
        else {
            panic!("a line");
        };
        assert_eq!(
            (joined.start, joined.end),
            (Some(copies[0]), Some(copies[1]))
        );
        // A line copied without its objects joins nothing.
        let alone = editor
            .edit("Paste", |e| {
                let line = e.document().objects().get(line).unwrap().clone();
                e.add_copies(&[line])
            })
            .unwrap();
        let ObjectKind::Shape(Shape::Connection(loose)) =
            &editor.document().objects().get(alone[0]).unwrap().kind
        else {
            panic!("a line");
        };
        assert_eq!((loose.start, loose.end), (None, None));
        editor.undo().unwrap();
        editor.undo().unwrap();
        assert_eq!(order(&editor), vec![a, b, line]);
    }

    #[test]
    fn obj_24_objects_go_forward_backward_front_and_back() {
        let mut editor = Editor::new(Document::new_word_processing());
        let ids: Vec<NodeId> = (0..4)
            .map(|i| add(&mut editor, i as f64, 0.0, 1.0, 1.0))
            .collect();
        let [a, b, c, d] = ids[..] else {
            unreachable!()
        };
        editor
            .edit("Arrange", |e| {
                e.layer_objects(&[a], |_| true, Layer::Forward)
            })
            .unwrap();
        assert_eq!(order(&editor), vec![b, a, c, d]);
        editor
            .edit("Arrange", |e| {
                e.layer_objects(&[b, c], |_| true, Layer::Front)
            })
            .unwrap();
        assert_eq!(order(&editor), vec![a, d, b, c]);
        editor
            .edit("Arrange", |e| e.layer_objects(&[c], |_| true, Layer::Back))
            .unwrap();
        assert_eq!(order(&editor), vec![c, a, d, b]);
        editor
            .edit("Arrange", |e| {
                e.layer_objects(&[b], |_| true, Layer::Backward)
            })
            .unwrap();
        assert_eq!(order(&editor), vec![c, a, b, d]);
        editor.undo().unwrap();
        assert_eq!(order(&editor), vec![c, a, d, b]);
        // Among some of them, only those pass each other, and the others
        // keep their places (B-124 AC-11).
        let page = |o: &Object| [a, b, c].contains(&o.id);
        editor
            .edit("Arrange", |e| e.layer_objects(&[c], page, Layer::Front))
            .unwrap();
        assert_eq!(order(&editor), vec![a, b, d, c]);
        editor
            .edit("Arrange", |e| e.layer_objects(&[c], page, Layer::Backward))
            .unwrap();
        assert_eq!(order(&editor), vec![a, c, d, b]);
    }

    #[test]
    fn obj_30_obj_33_objects_are_grouped_resized_and_ungrouped() {
        let mut editor = Editor::new(Document::new_word_processing());
        let back = add(&mut editor, 0.0, 0.0, 5.0, 5.0);
        let a = add(&mut editor, 10.0, 10.0, 10.0, 10.0);
        let b = add(&mut editor, 30.0, 20.0, 10.0, 20.0);
        let group = editor
            .edit("Arrange", |e| e.group_objects(&[a, b]))
            .unwrap()
            .unwrap();
        assert_eq!(order(&editor), vec![back, group]);
        assert_eq!(frame(&editor, group), (10.0, 10.0, 30.0, 30.0));
        editor
            .edit("Arrange", |e| {
                e.place_object(group, Anchor::Page(1), Frame::from_pt(0.0, 0.0, 60.0, 30.0))
            })
            .unwrap();
        let ids = editor
            .edit("Arrange", |e| e.ungroup_objects(&[group]))
            .unwrap();
        assert_eq!(ids, vec![a, b]);
        assert_eq!(order(&editor), vec![back, a, b]);
        assert_eq!(frame(&editor, a), (0.0, 0.0, 20.0, 10.0));
        assert_eq!(frame(&editor, b), (40.0, 10.0, 20.0, 20.0));
        assert_eq!(
            editor.document().objects().get(b).unwrap().anchor,
            Anchor::Page(1)
        );
    }

    #[test]
    fn b124_ac18_an_object_inside_a_turned_group_changes_as_it_shows() {
        let mut editor = Editor::new(Document::new_word_processing());
        let a = add(&mut editor, 0.0, 0.0, 20.0, 20.0);
        let b = add(&mut editor, 80.0, 0.0, 20.0, 20.0);
        let c = add(&mut editor, 80.0, 80.0, 20.0, 20.0);
        let group = editor
            .edit("Group", |e| {
                let group = e.group_objects(&[a, b, c])?.unwrap();
                e.rotate_objects(&[group], 9000)?;
                e.flip_objects(&[group], true)?;
                Ok(group)
            })
            .unwrap();
        // Flipped, b goes to the top left, and a quarter turn to the left
        // takes it to the bottom left.
        let shown = |editor: &Editor, id| {
            let object = editor.document().objects().shown(id).unwrap();
            let (x, y) = (object.frame.x.to_pt(), object.frame.y.to_pt());
            (
                x.round(),
                y.round(),
                object.rotation,
                object.flip_horizontal,
            )
        };
        assert_eq!(shown(&editor, b), (0.0, 80.0, 9000, true));
        assert_eq!(shown(&editor, c), (80.0, 80.0, 9000, true));
        let before = [a, b, c].map(|id| shown(&editor, id));
        // Moved, it is where it was put, and so are the others.
        editor
            .edit("Move", |e| {
                e.move_objects(&[b], Length::from_points(-30), Length::ZERO)
            })
            .unwrap();
        assert_eq!(shown(&editor, b), (-30.0, 80.0, 9000, true));
        assert_eq!([a, c].map(|id| shown(&editor, id)), [before[0], before[2]]);
        let now = editor.document().objects().get(group).unwrap();
        // The group is still turned, and holds what it held.
        assert_eq!((now.rotation, now.flip_horizontal), (9000, true));
        assert_eq!(now.member(b).unwrap().rotation, 0);
        let (width, height) = (now.frame.width.to_pt(), now.frame.height.to_pt());
        assert_eq!((width, height), (100.0, 130.0));
        editor.undo().unwrap();
        // Out of the group, the objects are where they showed.
        editor
            .edit("Ungroup", |e| e.ungroup_objects(&[group]))
            .unwrap();
        assert_eq!([a, b, c].map(|id| shown(&editor, id)), before);
        editor.undo().unwrap();
        // The last object left is no group.
        editor
            .edit("Delete", |e| e.delete_objects(&[a, b]))
            .unwrap();
        assert_eq!(order(&editor), vec![c]);
        assert_eq!(shown(&editor, c), before[2]);
        editor.undo().unwrap();
        assert_eq!(order(&editor), vec![group]);
    }

    #[test]
    fn b124_ac18_a_group_in_the_text_stays_one_until_its_last_object_goes() {
        let mut editor = Editor::new(Document::new_word_processing());
        let a = add(&mut editor, 0.0, 0.0, 10.0, 10.0);
        let b = add(&mut editor, 20.0, 0.0, 10.0, 10.0);
        let start = editor.document().start();
        let group = editor
            .edit("Group", |e| {
                let group = e.group_objects(&[a, b])?.unwrap();
                e.put_object_in_text(group, start)?;
                Ok(group)
            })
            .unwrap();
        editor.edit("Delete", |e| e.delete_objects(&[a])).unwrap();
        assert_eq!(order(&editor), vec![group]);
        assert!(editor.document().object_mark(group).is_some());
        editor.edit("Delete", |e| e.delete_objects(&[b])).unwrap();
        assert_eq!(order(&editor), vec![]);
        assert!(editor.document().object_mark(group).is_none());
        editor.undo().unwrap();
        editor.undo().unwrap();
        editor
            .edit("Delete", |e| e.delete_objects(&[a, b]))
            .unwrap();
        assert_eq!(order(&editor), vec![]);
        assert!(editor.document().object_mark(group).is_none());
    }

    #[test]
    fn b124_ac18_a_group_inside_a_group_gives_its_objects_too() {
        let mut editor = Editor::new(Document::new_word_processing());
        let a = add(&mut editor, 0.0, 0.0, 10.0, 10.0);
        let b = add(&mut editor, 20.0, 0.0, 10.0, 10.0);
        let c = add(&mut editor, 50.0, 0.0, 10.0, 10.0);
        let outer = editor
            .edit("Group", |e| {
                let inner = e.group_objects(&[a, b])?.unwrap();
                e.group_objects(&[inner, c])
            })
            .unwrap()
            .unwrap();
        editor
            .edit("Move", |e| {
                e.move_objects(&[a], Length::ZERO, Length::from_points(40))
            })
            .unwrap();
        assert_eq!(frame(&editor, a), (0.0, 40.0, 10.0, 10.0));
        assert_eq!(frame(&editor, outer), (0.0, 0.0, 60.0, 50.0));
        assert_eq!(
            editor.document().objects().group_of(a).map(|g| g.id),
            Some(outer)
        );
    }

    #[test]
    fn obj_26_objects_are_aligned_and_distributed() {
        let mut editor = Editor::new(Document::new_word_processing());
        let a = add(&mut editor, 10.0, 0.0, 10.0, 10.0);
        let b = add(&mut editor, 50.0, 30.0, 20.0, 10.0);
        let c = add(&mut editor, 30.0, 60.0, 10.0, 30.0);
        editor
            .edit("Arrange", |e| {
                e.align_objects(&[a, b, c], ObjectAlignment::Right)
            })
            .unwrap();
        assert_eq!(frame(&editor, a).0, 60.0);
        assert_eq!(frame(&editor, b).0, 50.0);
        assert_eq!(frame(&editor, c).0, 60.0);
        editor
            .edit("Arrange", |e| {
                e.align_objects(&[a, b], ObjectAlignment::Middle)
            })
            .unwrap();
        assert_eq!(frame(&editor, a).1, 15.0);
        assert_eq!(frame(&editor, b).1, 15.0);
        let d = add(&mut editor, 0.0, 200.0, 10.0, 10.0);
        // a is at 15 to 25, c 30 high and d at 200 to 210: the room left
        // between them is shared evenly.
        editor
            .edit("Arrange", |e| {
                e.distribute_objects(&[a, c, d], Distribution::Vertically)
            })
            .unwrap();
        assert_eq!(frame(&editor, a).1, 15.0);
        assert_eq!(frame(&editor, c).1, 97.5);
        assert_eq!(frame(&editor, d).1, 200.0);
        // Evenly does both (B-124 AC-12): a is 10 wide at 60, c 10 wide at
        // 60 too, and d goes from 0 to 10.
        editor
            .edit("Arrange", |e| {
                e.move_objects(&[c], Length::from_pt(-5.0), Length::from_pt(12.0))?;
                e.distribute_objects(&[a, c, d], Distribution::Evenly)
            })
            .unwrap();
        assert_eq!(frame(&editor, c).0, 30.0);
        assert_eq!(frame(&editor, c).1, 97.5);
    }

    #[test]
    fn obj_15_text_boxes_are_linked_and_unlinked() {
        use crate::object::TextBox;
        use crate::story::Story;
        use crate::text::{Paragraph, Run};
        let mut editor = Editor::new(Document::new_word_processing());
        let boxes: Vec<NodeId> = ["One", "Two", ""]
            .iter()
            .map(|text| {
                editor
                    .edit("Add", |e| {
                        let style = e.document().styles().default_paragraph();
                        let paragraph = Paragraph::from_runs(
                            e.new_id(),
                            style,
                            crate::ParaAttrs::default(),
                            [Run::new(text)],
                        )?;
                        let id = e.new_id();
                        e.add_object(Object::new(
                            id,
                            ObjectKind::TextBox(TextBox::new(
                                Arc::from([paragraph]),
                                Length::from_points(4),
                            )),
                            Frame::from_pt(0.0, 0.0, 50.0, 50.0),
                        ))?;
                        Ok(id)
                    })
                    .unwrap()
            })
            .collect();
        let [a, b, c] = boxes[..] else { unreachable!() };
        editor
            .edit("Vertical Text", |e| {
                let mut first = e.object(a)?.clone();
                first.text_box_mut().unwrap().top_to_bottom = true;
                e.replace_object(first)
            })
            .unwrap();
        editor.edit("Link", |e| e.link_text_box(a, b)).unwrap();
        editor.edit("Link", |e| e.link_text_box(b, c)).unwrap();
        let document = editor.document();
        // The lines of all run as those of the first.
        let object = |id| document.objects().get(id).unwrap();
        assert!([a, b, c].map(object).iter().all(|o| {
            let text = o.text_box().unwrap();
            text.top_to_bottom
        }));
        assert_eq!(document.text_box_chain(a), vec![a, b, c]);
        assert_eq!(document.text_box_head(c), a);
        // The text of b went to the end of that of a.
        let text: Vec<String> = document
            .story_paragraphs(Story::TextBox(c))
            .iter()
            .map(|p| p.text().to_string())
            .collect();
        assert_eq!(text, vec!["One", "Two"]);
        assert_eq!(document.text_box_stories(), vec![Story::TextBox(a)]);
        // Linking again, or in a circle, changes nothing.
        editor.edit("Link", |e| e.link_text_box(c, a)).unwrap();
        assert_eq!(editor.document().text_box_chain(a), vec![a, b, c]);
        // Without the box in the middle, the others stay linked; without
        // the first, its text goes on in the next.
        editor.edit("Delete", |e| e.delete_objects(&[b])).unwrap();
        assert_eq!(editor.document().text_box_chain(a), vec![a, c]);
        editor.edit("Delete", |e| e.delete_objects(&[a])).unwrap();
        let document = editor.document();
        assert_eq!(document.text_box_chain(c), vec![c]);
        assert_eq!(document.story_paragraphs(Story::TextBox(c)).len(), 2);
    }

    #[test]
    fn pxv_13_text_boxes_are_put_in_threads() {
        use crate::object::TextBox;
        use crate::story::Story;
        use crate::text::{Paragraph, Run};
        let mut editor = Editor::new(Document::new_page_layout());
        let boxes: Vec<NodeId> = ["One two three four five", "Six", "", "Seven"]
            .iter()
            .map(|text| {
                editor
                    .edit("Add", |e| {
                        let style = e.document().styles().default_paragraph();
                        let paragraph = Paragraph::from_runs(
                            e.new_id(),
                            style,
                            crate::ParaAttrs::default(),
                            [Run::new(text)],
                        )?;
                        let id = e.new_id();
                        e.add_object(Object::new(
                            id,
                            ObjectKind::TextBox(TextBox::new(
                                Arc::from([paragraph]),
                                Length::from_points(4),
                            )),
                            Frame::from_pt(0.0, 0.0, 50.0, 50.0),
                        ))?;
                        Ok(id)
                    })
                    .unwrap()
            })
            .collect();
        let [a, b, c, d] = boxes[..] else {
            unreachable!()
        };
        let text = |editor: &Editor, id| -> Vec<String> {
            editor
                .document()
                .story_paragraphs(Story::TextBox(id))
                .iter()
                .map(|p| p.text().to_string())
                .collect()
        };
        assert!(editor.document().text_box_threads().is_empty());
        // The circle of a box starts a thread of one, numbered 1.
        editor
            .edit("Thread", |e| e.start_text_box_thread(a))
            .unwrap();
        assert_eq!(editor.document().text_box_threads(), vec![vec![a]]);
        assert_eq!(
            editor.document().text_box_thread_name(a),
            "One two three four…"
        );
        editor.edit("Link", |e| e.link_text_box(a, b)).unwrap();
        editor.edit("Link", |e| e.link_text_box(a, c)).unwrap();
        editor
            .edit("Thread", |e| e.start_text_box_thread(d))
            .unwrap();
        assert_eq!(
            editor.document().text_box_threads(),
            vec![vec![a, b, c], vec![d]]
        );
        // Layout Order: the text goes to the new first box.
        editor
            .edit("Order", |e| e.order_text_box_thread(&[c, a, b]))
            .unwrap();
        let document = editor.document();
        assert_eq!(document.text_box_chain(c), vec![c, a, b]);
        assert_eq!(document.text_box_head(b), c);
        assert_eq!(text(&editor, c), vec!["One two three four five", "Six"]);
        let first = editor
            .document()
            .objects()
            .get(a)
            .unwrap()
            .text_box()
            .unwrap();
        assert!(first.paragraphs.iter().all(Paragraph::is_empty));
        // An order without every box of the thread changes nothing.
        editor
            .edit("Order", |e| e.order_text_box_thread(&[a, b]))
            .unwrap();
        assert_eq!(editor.document().text_box_chain(c), vec![c, a, b]);
        // Remove from Thread: the first box leaves its text to the next.
        editor
            .edit("Remove", |e| e.remove_from_text_box_thread(c))
            .unwrap();
        assert_eq!(
            editor.document().text_box_threads(),
            vec![vec![a, b], vec![d]]
        );
        assert_eq!(text(&editor, a), vec!["One two three four five", "Six"]);
        // Create New Thread: the box leaves its thread for one of its own,
        // and what is left of the old one stays a thread.
        editor.edit("New", |e| e.new_text_box_thread(b)).unwrap();
        let threads = editor.document().text_box_threads();
        assert_eq!(threads.len(), 3);
        assert!(threads.contains(&vec![a]) && threads.contains(&vec![b]));
        // Choosing another thread moves the box to its end, with its text.
        editor
            .edit("Move", |e| e.move_to_text_box_thread(d, a))
            .unwrap();
        assert_eq!(editor.document().text_box_chain(a), vec![a, d]);
        assert_eq!(
            text(&editor, a),
            vec!["One two three four five", "Six", "Seven"]
        );
        // A box alone in its thread leaves it.
        editor
            .edit("Remove", |e| e.remove_from_text_box_thread(b))
            .unwrap();
        assert_eq!(editor.document().text_box_threads(), vec![vec![a, d]]);
        assert!(
            editor
                .document()
                .text_box_threads()
                .iter()
                .all(|t| !t.contains(&c))
        );
    }

    #[test]
    fn int_03_pages_are_added_and_taken_out_with_their_objects() {
        let mut editor = Editor::new(Document::new_page_layout());
        editor.edit("Add Page", |e| e.add_layout_page(0)).unwrap();
        let a = add(&mut editor, 10.0, 10.0, 20.0, 20.0);
        let b = add(&mut editor, 10.0, 10.0, 20.0, 20.0);
        editor
            .edit("Move", |e| {
                let frame = e.document().objects().get(b).unwrap().frame;
                e.place_object(b, Anchor::Page(1), frame)
            })
            .unwrap();
        // A page between them moves the second down.
        editor.edit("Add Page", |e| e.add_layout_page(0)).unwrap();
        let anchor = |editor: &Editor, id| editor.document().objects().get(id).map(|o| o.anchor);
        assert_eq!(editor.document().page_setup().layout_pages, Some(3));
        assert_eq!(anchor(&editor, a), Some(Anchor::Page(0)));
        assert_eq!(anchor(&editor, b), Some(Anchor::Page(2)));
        // Taking out the first takes its object with it.
        editor
            .edit("Delete Page", |e| e.delete_layout_page(0))
            .unwrap();
        assert_eq!(editor.document().page_setup().layout_pages, Some(2));
        assert_eq!(anchor(&editor, a), None);
        assert_eq!(anchor(&editor, b), Some(Anchor::Page(1)));
        editor
            .edit("Delete Page", |e| e.delete_layout_page(0))
            .unwrap();
        // The last page stays.
        editor
            .edit("Delete Page", |e| e.delete_layout_page(0))
            .unwrap();
        assert_eq!(editor.document().page_setup().layout_pages, Some(1));
        assert_eq!(anchor(&editor, b), Some(Anchor::Page(0)));
        // A word processing document has no pages of its own to add.
        let mut editor = Editor::new(Document::new_word_processing());
        editor.edit("Add Page", |e| e.add_layout_page(0)).unwrap();
        assert_eq!(editor.document().page_setup().layout_pages, None);
    }

    #[test]
    fn b_079_links_to_pages_follow_their_pages() {
        let mut editor = Editor::new(Document::new_page_layout());
        editor
            .edit("Pages", |e| {
                e.add_layout_page(0)?;
                e.add_layout_page(1)
            })
            .unwrap();
        // An object on the first page links to the third.
        let id = add(&mut editor, 10.0, 10.0, 20.0, 20.0);
        editor
            .edit("Link", |e| {
                let mut object = e.document().objects().get(id).unwrap().clone();
                object.anchor = Anchor::Page(0);
                object.link = Some(crate::page_link(2).into());
                e.replace_object(object)
            })
            .unwrap();
        // And the footer links to the second.
        let place = crate::MarginPlace::new(crate::MarginKind::Footer, crate::MarginPages::Default);
        editor
            .edit("Footer", |e| {
                let attrs = crate::CharAttrs {
                    link: Some(Some(crate::page_link(1).into())),
                    ..crate::CharAttrs::default()
                };
                let style = e.document().styles().default_paragraph();
                let paragraph = crate::Paragraph::from_runs(
                    e.new_id(),
                    style,
                    crate::ParaAttrs::default(),
                    [crate::text::Run::with_attrs("p. 2", None, attrs)],
                )?;
                e.set_header_footer(place, vec![paragraph])
            })
            .unwrap();
        let footer = |editor: &Editor| {
            editor
                .document()
                .section_headers_footers(None)
                .get(place)
                .iter()
                .flat_map(|p| p.runs())
                .find_map(|r| r.attrs.link.clone().flatten())
                .and_then(|l| crate::linked_page(&l))
        };
        let link = |editor: &Editor| {
            editor
                .document()
                .objects()
                .get(id)
                .and_then(|o| o.link.as_deref().and_then(crate::linked_page))
        };
        // A page added before it moves it on.
        editor.edit("Add Page", |e| e.add_layout_page(0)).unwrap();
        assert_eq!(link(&editor), Some(3));
        assert_eq!(footer(&editor), Some(2));
        // Moved to the front, it is the first.
        editor
            .edit("Move Pages", |e| e.move_layout_pages(&[3], 0))
            .unwrap();
        assert_eq!(link(&editor), Some(0));
        // A copy of the page with the object links to the same page; the
        // copies go after the last copied, and the linked page is before.
        editor
            .edit("Duplicate", |e| e.duplicate_layout_pages(&[1]))
            .unwrap();
        assert_eq!(link(&editor), Some(0));
        let copies: Vec<_> = editor
            .document()
            .objects()
            .iter()
            .filter_map(|o| o.link.as_deref().and_then(crate::linked_page))
            .collect();
        assert_eq!(copies, [0, 0]);
        // Taken out, its page takes the link with it.
        editor
            .edit("Delete Pages", |e| e.delete_layout_pages(&[0]))
            .unwrap();
        assert_eq!(editor.document().objects().get(id).unwrap().link, None);
        // The footer, whose page is still there, follows it.
        assert_eq!(footer(&editor), Some(3));
    }

    #[test]
    fn est_16_pages_of_a_page_layout_document_move_copy_and_go_as_sections() {
        let mut editor = Editor::new(Document::new_page_layout());
        editor
            .edit("Pages", |e| {
                e.add_layout_page(0)?;
                e.add_layout_page(1)
            })
            .unwrap();
        let mut on = Vec::new();
        for page in 0..3 {
            let id = add(&mut editor, 10.0, 10.0, 20.0, 20.0);
            editor
                .edit("Move", |e| {
                    let frame = e.document().objects().get(id).unwrap().frame;
                    e.place_object(id, Anchor::Page(page), frame)
                })
                .unwrap();
            on.push(id);
        }
        let anchor = |editor: &Editor, id| editor.document().objects().get(id).map(|o| o.anchor);
        // The last page moves first.
        let first = editor
            .edit("Move Pages", |e| e.move_layout_pages(&[2], 0))
            .unwrap();
        assert_eq!(first, 0);
        let anchors: Vec<_> = on.iter().map(|&id| anchor(&editor, id)).collect();
        assert_eq!(
            anchors,
            [
                Some(Anchor::Page(1)),
                Some(Anchor::Page(2)),
                Some(Anchor::Page(0))
            ]
        );
        // A copy of the first page goes after it, with a copy of its object.
        let copy = editor
            .edit("Duplicate", |e| e.duplicate_layout_pages(&[0]))
            .unwrap();
        assert_eq!(copy, 1);
        let document = editor.document();
        assert_eq!(document.page_setup().layout_pages, Some(4));
        assert_eq!(
            document
                .objects()
                .iter()
                .filter(|o| o.anchor == Anchor::Page(1))
                .count(),
            1
        );
        assert_eq!(anchor(&editor, on[0]), Some(Anchor::Page(2)));
        // Two pages go at once, and at least one page stays.
        editor
            .edit("Delete Pages", |e| e.delete_layout_pages(&[0, 1]))
            .unwrap();
        assert_eq!(editor.document().page_setup().layout_pages, Some(2));
        assert_eq!(anchor(&editor, on[0]), Some(Anchor::Page(0)));
        editor
            .edit("Delete Pages", |e| e.delete_layout_pages(&[0, 1]))
            .unwrap();
        assert_eq!(editor.document().page_setup().layout_pages, Some(1));
    }

    #[test]
    fn doc_20_statistics_count_the_text_of_objects_and_the_graphics() {
        use crate::object::TextBox;
        use crate::text::{Paragraph, Run};
        let mut editor = Editor::new(Document::new_page_layout());
        let boxes: Vec<NodeId> = ["Três palavras aqui", ""]
            .iter()
            .map(|text| {
                editor
                    .edit("Add", |e| {
                        let style = e.document().styles().default_paragraph();
                        let paragraph = Paragraph::from_runs(
                            e.new_id(),
                            style,
                            crate::ParaAttrs::default(),
                            [Run::new(text)],
                        )?;
                        let id = e.new_id();
                        e.add_object(Object::new(
                            id,
                            ObjectKind::TextBox(TextBox::new(
                                Arc::from([paragraph]),
                                Length::from_points(4),
                            )),
                            Frame::from_pt(0.0, 0.0, 50.0, 50.0),
                        ))?;
                        Ok(id)
                    })
                    .unwrap()
            })
            .collect();
        editor
            .edit("Link", |e| e.link_text_box(boxes[0], boxes[1]))
            .unwrap();
        add(&mut editor, 100.0, 100.0, 20.0, 20.0);
        let statistics = editor.document().statistics();
        assert_eq!(statistics.words, 3);
        assert_eq!(statistics.graphics, 3);
        // The empty paragraph of the body and the one of the text.
        assert_eq!(statistics.paragraphs, 2);
    }

    #[test]
    fn sty_02_a_selected_text_box_takes_a_style_in_all_its_text() {
        use crate::object::TextBox;
        use crate::style::ParagraphStyle;
        use crate::text::{Paragraph, Run};
        let mut document = Document::new_word_processing();
        let heading = document.new_id();
        document
            .put_style(ParagraphStyle::new(heading, "Heading"))
            .unwrap();
        let mut editor = Editor::new(document);
        let id = editor
            .edit("Add", |e| {
                let style = e.document().styles().default_paragraph();
                let mut paragraphs = Vec::new();
                for text in ["One", "Two"] {
                    let mut run = Run::new(text);
                    run.attrs.italic = Some(true);
                    paragraphs.push(Paragraph::from_runs(
                        e.new_id(),
                        style,
                        crate::ParaAttrs::default(),
                        [run],
                    )?);
                }
                let id = e.new_id();
                e.add_object(Object::new(
                    id,
                    ObjectKind::TextBox(TextBox::new(paragraphs.into(), Length::from_points(4))),
                    Frame::from_pt(0.0, 0.0, 50.0, 50.0),
                ))?;
                Ok(id)
            })
            .unwrap();
        editor
            .edit("Paragraph Style", |e| {
                e.style_object_text(
                    id,
                    TextStyling::Paragraph {
                        style: heading,
                        clean: true,
                    },
                )
            })
            .unwrap();
        let object = editor.document().objects().get(id).unwrap().clone();
        let paragraphs: Vec<_> = object.paragraphs().collect();
        assert!(paragraphs.iter().all(|p| p.style() == heading));
        // The bold set over the style goes with Clean.
        assert!(
            paragraphs
                .iter()
                .flat_map(|p| p.runs())
                .all(|r| r.attrs.italic.is_none())
        );
    }

    #[test]
    fn sty_09_replacing_a_style_reaches_text_boxes() {
        use crate::object::TextBox;
        use crate::style::ParagraphStyle;
        use crate::text::{Paragraph, Run};
        let mut document = Document::new_word_processing();
        let quote = document.new_id();
        document
            .put_style(ParagraphStyle::new(quote, "Quote"))
            .unwrap();
        let mut editor = Editor::new(document);
        let id = editor
            .edit("Add", |e| {
                let paragraph = Paragraph::from_runs(
                    e.new_id(),
                    quote,
                    crate::ParaAttrs::default(),
                    [Run::new("Hi")],
                )?;
                let id = e.new_id();
                e.add_object(Object::new(
                    id,
                    ObjectKind::TextBox(TextBox::new(
                        Arc::from([paragraph]),
                        Length::from_points(4),
                    )),
                    Frame::from_pt(0.0, 0.0, 50.0, 50.0),
                ))?;
                Ok(id)
            })
            .unwrap();
        let body = editor.document().styles().default_paragraph();
        let stories = editor.document().text_box_stories();
        let count = editor
            .edit("Replace Style", |e| {
                e.replace_style_uses(quote, Some(body), &stories)
            })
            .unwrap();
        assert_eq!(count, 1);
        let object = editor.document().objects().get(id).unwrap();
        assert!(object.paragraphs().all(|p| p.style() == body));
    }
}

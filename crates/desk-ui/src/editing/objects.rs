// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Objects selected, moved, resized and rotated on the pages, as in Pages
//! (OBJ-04, OBJ-06, OBJ-07, OBJ-21, OBJ-23,
//! OBJ-24, OBJ-26, OBJ-27, OBJ-33).
//!
//! A click on an object selects it, with its outline and eight handles;
//! Shift or Ctrl and a click add it to the selection or take it out. A
//! drag of an object moves the selected ones, snapping to the edges and
//! the middle of the page and of the other objects, with blue guides;
//! Shift keeps it straight across, down or at 45 degrees. A drag of a handle resizes the
//! object, keeping its proportions with Shift; with Ctrl it rotates the
//! object around its center, by steps of 45 degrees with Shift. The drag
//! shows the outline where the objects go, and becomes one action of the
//! history when it ends. The arrows nudge the selected objects by a point,
//! or ten with Shift; Delete removes them and Escape deselects them.
//!
//! This module finds, selects and changes the objects; the modules beside
//! it have the handles, the presses, the drags and the keys.

use std::borrow::Cow;

use desk_layout::{DocumentLayout, PlacedObject, object_at};
use desk_model::{Anchor, Frame, Length, NodeId, Object, ObjectKind, Wrap};

use super::handles::{
    Handle, Placement, connection_spots, handles, is_equation_in_text, line, line_ends,
    set_line_shape,
};
use super::object_inserts::{NewShape, connection_marks};
use super::{TextEditor, player};
use crate::view::ObjectMark;

/// How near the pointer has to be to a handle or a line, in pixels.
pub(super) const REACH: f64 = 5.0;

/// The outline and the handles of a selected object.
pub(super) fn mark(page: usize, placed: &PlacedObject) -> ObjectMark {
    let to_page = |(x, y): (f32, f32)| {
        let (x, y) = placed.to_page(x, y);
        (f64::from(x), f64::from(y))
    };
    let (w, h) = (placed.width, placed.height);
    let outline = match line(&placed.object) {
        _ if connection_spots(placed).is_some() => {
            let segments = match &placed.object.kind {
                ObjectKind::Shape(shape) => {
                    desk_model::flattened(&shape.outline(f64::from(w), f64::from(h)))
                }
                _ => Vec::new(),
            };
            let last = segments.last().map(|s| s.1);
            segments
                .iter()
                .map(|s| s.0)
                .chain(last)
                .map(|(x, y)| to_page((x as f32, y as f32)))
                .collect()
        }
        Some(_) => {
            let (a, b) = line_ends(placed);
            vec![to_page(a), to_page(b)]
        }
        // A sound has a ring.
        None if player::is_sound(&placed.object) => Vec::new(),
        None => [(0.0, 0.0), (w, 0.0), (w, h), (0.0, h)]
            .into_iter()
            .map(to_page)
            .collect(),
    };
    // The middle of a connection line is a control, as those of a shape.
    let (controls, handles): (Vec<_>, Vec<_>) = handles(placed)
        .into_iter()
        .partition(|(h, _)| *h == Handle::Bend && !placed.object.locked);
    let spots = |handles: Vec<(Handle, (f32, f32))>| {
        let spots = handles.into_iter();
        spots
            .map(|(_, (x, y))| (f64::from(x), f64::from(y)))
            .collect()
    };
    ObjectMark {
        page,
        closed: outline.len() > 2 && connection_spots(placed).is_none(),
        outline,
        handles: spots(handles),
        locked: placed.object.locked,
        holder: false,
        in_line: is_equation_in_text(&placed.object),
        points: false,
        master: placed.object.anchor.is_master(),
        arrows: Vec::new(),
        dots: Vec::new(),
        turn: None,
        controls: spots(controls),
        button: player::sound_button(placed),
    }
}

thread_local! {
    /// The page where an object was last pressed. An object of a master
    /// shows on several pages, and is found on that one when it is there.
    pub(super) static PRESSED_ON: std::cell::Cell<Option<usize>> = const { std::cell::Cell::new(None) };
}

/// An object inside a placed group, at any depth, as it shows.
pub(super) fn member(group: &PlacedObject, id: NodeId) -> Option<PlacedObject> {
    group.object.member(id)?;
    let mut members = group.members();
    let at = members
        .iter()
        .position(|m| m.object.id == id || m.object.member(id).is_some())?;
    let found = members.swap_remove(at);
    if found.object.id == id {
        Some(found)
    } else {
        member(&found, id)
    }
}

/// An object of a layout with its page, by identifier.
///
/// One inside a group is as it shows, turned and flipped with the group.
pub(super) fn find(layout: &DocumentLayout, id: NodeId) -> Option<(usize, Cow<'_, PlacedObject>)> {
    let on_page = |on: usize| {
        let objects = &layout.pages.get(on)?.objects;
        let own = objects.iter().find(|o| o.object.id == id);
        own.map(Cow::Borrowed)
            .or_else(|| objects.iter().find_map(|o| member(o, id)).map(Cow::Owned))
            .map(|placed| (on, placed))
    };
    PRESSED_ON
        .get()
        .and_then(on_page)
        .or_else(|| (0..layout.pages.len()).find_map(on_page))
}

/// Whether a point of a page is on a line of its text.
pub(super) fn on_text(layout: &DocumentLayout, page: usize, x: f32, y: f32) -> bool {
    layout.pages.get(page).is_some_and(|page| {
        page.lines.iter().any(|l| {
            let left = l.origin.0 + l.line.x;
            y >= l.top() && y <= l.bottom() && x >= left && x <= left + l.line.width
        })
    })
}

/// Which objects behind the text a press can select: those sent to the
/// background and those of the masters of the sections, each only once
/// the Arrange menu makes them selectable (OBJ-25, EST-21).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Selectable {
    /// Objects behind the text.
    pub background: bool,
    /// Objects of the masters.
    pub masters: bool,
}

impl Selectable {
    /// Whether a press can select an object.
    pub(super) fn allows(self, object: &Object) -> bool {
        if object.anchor.is_master() {
            self.masters
        } else if object.wrap == Wrap::Behind {
            self.background
        } else {
            true
        }
    }
}

/// The object a press on a page lands on: the frontmost under it, or one
/// behind the text that can be selected, where no text is.
pub(super) fn hit(
    layout: &DocumentLayout,
    page: usize,
    x: f32,
    y: f32,
    reach: f32,
    selectable: Selectable,
) -> Option<NodeId> {
    let objects = &layout.pages.get(page)?.objects;
    let index = object_at(objects, x, y, reach, false).or_else(|| {
        if on_text(layout, page, x, y) {
            return None;
        }
        objects
            .iter()
            .enumerate()
            .rev()
            .filter(|(_, o)| selectable.allows(&o.object))
            .find(|(_, o)| o.contains(x, y, reach))
            .map(|(i, _)| i)
    })?;
    Some(objects[index].object.id)
}

/// The object that a press on a page lands on, as [`hit`] finds it, or
/// one inside a group: the group that holds the selected objects, or the
/// one whose text has the cursor, gives its own, and a double click,
/// `deeper`, goes into one group more. A locked group is not entered
/// (B-124 AC-18).
pub(super) fn pressed(
    state: &super::State,
    (page, x, y): (usize, f32, f32),
    reach: f32,
    mut deeper: bool,
) -> Option<NodeId> {
    let id = hit(&state.layout, page, x, y, reach, state.selectable)?;
    let objects = &state.layout.pages.get(page)?.objects;
    let mut placed = Cow::Borrowed(objects.iter().find(|o| o.object.id == id)?);
    let entered = state.objects.first().copied().or(state.edited_box());
    while !placed.object.locked {
        let inside = |id| placed.object.member(id).is_some();
        if !entered.is_some_and(inside) && !std::mem::take(&mut deeper) {
            break;
        }
        let under = |m: &PlacedObject| m.contains(x, y, reach);
        let Some(member) = placed.members().into_iter().rev().find(under) else {
            break;
        };
        placed = Cow::Owned(member);
    }
    Some(placed.object.id)
}

/// The selected objects, or the group of the page that they are inside
/// of.
pub(super) fn on_the_page(state: &super::State) -> Vec<NodeId> {
    let first = state.objects.first();
    let group = first.and_then(|id| state.editor.document().objects().group_of(*id));
    group.map_or_else(|| state.objects.clone(), |group| vec![group.id])
}

/// The objects of `ids` that are together on the page or in one group,
/// from back to front. Of objects that are not together, those inside
/// groups give their group of the page.
fn together(objects: &desk_model::Objects, ids: &[NodeId]) -> Vec<NodeId> {
    let holder = |id: &NodeId| objects.holder_of(*id).map(|group| group.id);
    let first = ids.first().and_then(holder);
    if let Some(group) = first.and_then(|id| objects.get(id))
        && ids.iter().all(|id| holder(id) == first)
    {
        let members = group.members().iter().map(|m| m.id);
        return members.filter(|id| ids.contains(id)).collect();
    }
    let chosen = |o: &&Object| ids.iter().any(|id| o.id == *id || o.member(*id).is_some());
    objects.iter().filter(chosen).map(|o| o.id).collect()
}

/// Whether an object moves with the text, with a paragraph or in a line.
pub(super) fn moves_with_text(object: &Object) -> bool {
    matches!(object.anchor, Anchor::Paragraph(..) | Anchor::InText)
}

/// The frame of a placed object, from the top left corner of the paper.
pub(super) fn frame_of(placed: &PlacedObject) -> Frame {
    Frame::from_pt(
        f64::from(placed.x),
        f64::from(placed.y),
        f64::from(placed.width),
        f64::from(placed.height),
    )
}

/// An object given the place a drag left it in, with its anchor and
/// frame in the terms of the document.
pub(super) fn placed_object(
    original: &PlacedObject,
    from_page: usize,
    placement: &Placement,
) -> Object {
    let object = &original.object;
    // The frame of an object that moves with a paragraph is measured from
    // the paragraph, which the layout added to it.
    let shift_x = original.x - object.frame.x.to_pt() as f32;
    let shift_y = original.y - object.frame.y.to_pt() as f32;
    let frame = Frame::from_pt(
        f64::from(placement.x - shift_x),
        f64::from(placement.y - shift_y),
        f64::from(placement.width),
        f64::from(placement.height),
    );
    let mut changed = desk_model::reframed(object, frame);
    if placement.page != from_page {
        match object.anchor {
            Anchor::Page(_) => changed.anchor = Anchor::Page(placement.page as u32),
            // It goes to the page, where it takes another paragraph.
            Anchor::Paragraph(..) => {
                let (dx, dy) = (f64::from(shift_x), f64::from(shift_y));
                changed =
                    desk_model::translated(&changed, Length::from_pt(dx), Length::from_pt(dy));
                changed.anchor = Anchor::Page(placement.page as u32);
            }
            _ => {}
        }
    }
    changed.rotation = placement.rotation;
    if let Some(shape) = placement.line {
        set_line_shape(&mut changed, shape);
    }
    changed
}

/// The frame of an object of a size in the middle of a box, given by its
/// left, top, right and bottom, and never past the top or the left of the
/// page.
pub(super) fn centered_in((x0, y0, x1, y1): (f64, f64, f64, f64), (w, h): (f64, f64)) -> Frame {
    Frame::from_pt(
        ((x0 + x1 - w) / 2.0).max(0.0),
        ((y0 + y1 - h) / 2.0).max(0.0),
        w,
        h,
    )
}

impl TextEditor {
    /// The box around the objects of a page, in points, which may reach
    /// beyond the page (Zoom to Fit Content, B-027).
    pub fn objects_bounds(&self, page: usize) -> Option<(f64, f64, f64, f64)> {
        let state = self.state.borrow();
        let page_layout = state.layout.pages.get(page)?;
        crate::geometry::bounds(
            page_layout
                .objects
                .iter()
                .flat_map(|placed| mark(page, placed).outline),
        )
    }

    /// The objects selected, from back to front.
    pub fn selected_objects(&self) -> Vec<NodeId> {
        self.state.borrow().objects.clone()
    }

    /// What the pane shows for the objects selected when they are of
    /// different kinds (OBJ-30).
    pub fn different_kinds(&self) -> Option<crate::inspector::Context> {
        let state = self.state.borrow();
        let objects = state.editor.document().objects();
        let selected = state.objects.iter().filter_map(|&id| objects.get(id));
        crate::inspector::Context::of_different(selected)
    }

    /// Whether objects are selected, rather than text.
    pub fn has_selected_objects(&self) -> bool {
        !self.state.borrow().objects.is_empty()
    }

    /// Answers a right click: the object under the pointer is selected,
    /// unless it is among the objects selected already, and a click away
    /// from them goes back to the text, as in Pages. Whether an object is
    /// under the pointer (B-168 AC-12).
    pub fn select_object_at(&self, x: f64, y: f64) -> bool {
        // In the text of a box, a header or a note, the click stays in
        // that text, and in a cell when it is in that cell.
        if self.types_in_cell()
            && let Some((page, px, py)) = self.view.page_at(x, y)
            && !self.in_typed_cell(page, px as f32, py as f32)
        {
            self.close_cell_editor(true);
        }
        if self.story().is_some() {
            return false;
        }
        if let Some((page, px, py)) = self.view.page_at(x, y)
            && self.select_cell_at(page, px as f32, py as f32)
        {
            return true;
        }
        let hit_id = self.view.page_at(x, y).and_then(|(page, px, py)| {
            let state = self.state.borrow();
            let reach = (REACH / self.view.scale()) as f32;
            hit(
                &state.layout,
                page,
                px as f32,
                py as f32,
                reach,
                state.selectable,
            )
        });
        let selected = self.selected_objects();
        match hit_id {
            Some(id) if selected.contains(&id) => {}
            Some(id) => self.select_objects(vec![id]),
            None if !selected.is_empty() => self.select_objects(Vec::new()),
            None => {}
        }
        hit_id.is_some()
    }

    /// Selects objects, or none to go back to the text.
    pub fn select_objects(&self, ids: Vec<NodeId>) {
        let had_cells = self.selected_cells().is_some();
        {
            let mut state = self.state.borrow_mut();
            state.cells = None;
            let mut ids = together(state.editor.document().objects(), &ids);
            // The objects in the flow of Screen View are not selected
            // (PXV-01).
            if state.screen.is_some() {
                ids.clear();
            }
            state.objects = ids;
        }
        if had_cells {
            // The cells are not marked any more.
            self.show_selection();
        }
        self.show_objects();
        self.describe_table_or_chart();
        self.selection_changed();
    }

    /// Draws the outline and the handles of the selected objects, or of
    /// where a drag puts them.
    pub(super) fn show_objects(&self) {
        let scale = self.view.scale();
        let cells = self.sheet_cells().is_some();
        let (marks, mask, guides) = {
            let mut state = self.state.borrow_mut();
            let document = state.editor.document().clone();
            state
                .objects
                .retain(|id| document.objects().get(*id).is_some());
            let mut marks = Vec::new();
            let mut mask = None;
            let edited = state
                .points_edit
                .as_ref()
                .map(super::points::PointsEdit::shapes);
            let edited = edited.unwrap_or_default().to_vec();
            // The group that the selected objects are inside of.
            let holder = state.objects.first();
            let holder = holder.and_then(|id| document.objects().holder_of(*id));
            if let Some((page, group)) = holder.and_then(|group| find(&state.layout, group.id)) {
                marks.push(ObjectMark {
                    handles: Vec::new(),
                    holder: true,
                    ..mark(page, &group)
                });
            }
            match &state.object_drag {
                Some(drag) if drag.objects.len() == drag.preview.len() => {
                    for ((_, original), placement) in drag.objects.iter().zip(&drag.preview) {
                        marks.push(mark(placement.page, &placement.placed(original)));
                    }
                }
                // The table of a sheet has its reference tabs.
                _ if cells => {}
                _ => {
                    let typed = state.typed_cell().map(|visit| visit.cells().id);
                    for id in state.objects.iter().copied().chain(typed) {
                        if let Some((page, placed)) = find(&state.layout, id) {
                            let mut marked = mark(page, &placed);
                            if typed.is_some() {
                                marked.handles.clear();
                            }
                            // Its points show in place of its frame.
                            if edited.contains(&id) {
                                marked.points = true;
                                marked.handles.clear();
                                marks.push(marked);
                                continue;
                            }
                            // Its mask has the handles.
                            if let Some(edit) = state.mask_edit.as_ref().filter(|e| e.id == id) {
                                marked.points = true;
                                marked.handles.clear();
                                mask = Some(edit.mark(page, &placed));
                            }
                            if let Some(player) = &state.player {
                                marked.button = player.button(&placed);
                            }
                            // The arrows of a gallery selected alone, which
                            // step through it (W111).
                            if state.objects.len() == 1 && !placed.object.locked {
                                let steps = super::gallery::steps(&placed, scale);
                                let shown = placed.object.gallery().map(|g| g.shown_index());
                                marked.arrows = (steps.arrows.into_iter())
                                    .map(|(x, y, on)| ((f64::from(x), f64::from(y)), on))
                                    .collect();
                                marked.dots = (steps.dots.into_iter())
                                    .map(|(x, y, i)| {
                                        ((f64::from(x), f64::from(y)), Some(i) == shown)
                                    })
                                    .collect();
                                // The handle that turns a 3D object (W116).
                                marked.turn = super::model3d::model_handle(&placed)
                                    .map(|(x, y)| (f64::from(x), f64::from(y)));
                                // The controls of a shape (OBJ-11).
                                if state.story.is_none() {
                                    marked.controls.extend(
                                        super::shape_controls::shape_controls(&placed, scale)
                                            .into_iter()
                                            .map(|(.., (x, y))| (f64::from(x), f64::from(y))),
                                    );
                                }
                            }
                            marks.push(marked);
                        }
                    }
                    // The cell whose text is being edited has a frame too.
                    let cells = state.typed_cell().map(|visit| visit.cells());
                    if let Some(at) =
                        cells.and_then(|c| super::tables::cells_rect(&state.layout, c))
                    {
                        marks.push(ObjectMark {
                            page: at.page,
                            closed: true,
                            outline: vec![
                                (at.x0, at.y0),
                                (at.x1, at.y0),
                                (at.x1, at.y1),
                                (at.x0, at.y1),
                            ],
                            ..ObjectMark::default()
                        });
                    }
                    if state.connection_lines {
                        marks.extend(connection_marks(&document, &state.layout, &state.objects));
                    }
                }
            }
            (marks, mask, state.guides.clone())
        };
        // What is selected on another slide shows its slide (S001).
        if let Some(mark) = marks.first() {
            self.view.turn_to(mark.page);
        }
        self.view.set_object_marks(marks, guides);
        self.view.set_mask_mark(mask);
        self.show_reference_tabs();
        self.show_threads();
        self.show_link_badges();
        self.show_pins();
    }

    /// Which objects behind the text a press selects.
    pub fn selectable(&self) -> Selectable {
        self.state.borrow().selectable
    }

    /// Makes objects behind the text, or those of the masters, selectable
    /// or not, as the Arrange menu does (OBJ-25, EST-21). Those that are
    /// no longer selectable are no longer selected.
    pub fn set_selectable(&self, selectable: Selectable) {
        let ids = {
            let mut state = self.state.borrow_mut();
            state.selectable = selectable;
            let document = state.editor.document();
            state
                .objects
                .iter()
                .copied()
                .filter(|id| {
                    document
                        .objects()
                        .get(*id)
                        .is_some_and(|o| selectable.allows(o))
                })
                .collect::<Vec<_>>()
        };
        if ids != self.selected_objects() {
            self.select_objects(ids);
        }
    }

    /// Turns the title or the caption of the selected objects on or off,
    /// as the Style tab of Pages 15.4 does (W122).
    pub fn show_captions(&self, title: bool, shown: bool) {
        let name = if title { "Title" } else { "Caption" };
        self.arrange_objects(name, |edit, ids| {
            for &id in ids {
                if edit.document().objects().get(id).is_some_and(|o| !o.locked) {
                    edit.show_caption(id, title, shown)?;
                }
            }
            Ok(None)
        });
    }

    /// Whether the caption of the selected object shows.
    pub fn caption_shown(&self) -> bool {
        let info = self.object_info();
        info.is_some_and(|info| info.object.shown_caption(false).is_some())
    }

    /// Puts the titles of the selected objects below them, or above
    /// (W122).
    pub fn set_titles_below(&self, below: bool) {
        self.arrange_objects("Title Position", |edit, ids| {
            for &id in ids {
                if edit.document().objects().get(id).is_some_and(|o| !o.locked) {
                    edit.set_title_below(id, below)?;
                }
            }
            Ok(None)
        });
    }

    /// Masks the selected picture with a shape, as Mask with Shape of the
    /// Arrange menu does (OBJ-04): a picture not masked yet shows whole in
    /// the shape at first. Its mask then shows on the page.
    pub fn mask_picture(&self, shape: NewShape) {
        if !self.picture_selected() {
            return;
        }
        let shape = shape.shape().filter(|s| *s != desk_model::Shape::Rectangle);
        self.set_object("Mask with Shape", |object| {
            if object.picture.mask.is_none() {
                object.picture.mask = Some(crate::picture_pane::whole_mask(object.frame));
            }
            object.picture.mask_shape = shape;
        });
        if !self.editing_mask() {
            self.edit_mask();
        }
    }

    /// Whether one picture is selected.
    fn picture_selected(&self) -> bool {
        self.object_info()
            .is_some_and(|info| info.count == 1 && matches!(info.object.kind, ObjectKind::Image(_)))
    }

    /// Changes the first selected object as the inspectors ask: its frame
    /// on its page, in points, its rotation, its wrap and its margin.
    pub fn set_object(&self, name: &str, change: impl FnOnce(&mut Object)) {
        let Some(info) = self.object_info() else {
            return;
        };
        let mut change = Some(change);
        self.change_objects(name, &[info.object.id], |object, _| {
            if let Some(change) = change.take() {
                change(object);
            }
        });
    }

    /// Changes every selected object that is not locked, as one action:
    /// `change` gets each with its frame as placed on its page, in points,
    /// and frames it on the page too, as the Inspector measures them
    /// (OBJ-33).
    pub fn set_each_object(
        &self,
        name: &str,
        change: impl FnMut(&mut Object, (f64, f64, f64, f64)),
    ) {
        let ids = self.selected_objects();
        self.change_objects(name, &ids, change);
    }

    pub(super) fn change_objects(
        &self,
        name: &str,
        ids: &[NodeId],
        mut change: impl FnMut(&mut Object, (f64, f64, f64, f64)),
    ) {
        let originals: Vec<(Object, Option<PlacedObject>)> = {
            let state = self.state.borrow();
            let document = state.editor.document();
            ids.iter()
                .filter_map(|id| {
                    let object = document.objects().shown(*id)?;
                    let placed = find(&state.layout, *id).map(|(_, p)| p.into_owned());
                    Some((object, placed))
                })
                .collect()
        };
        if originals.is_empty() {
            return;
        }
        let moving = self.moving(ids);
        self.arrange_objects(name, |edit, _| {
            let mut moved = false;
            for (before, placed) in &originals {
                if before.locked {
                    continue;
                }
                let frame = placed.as_ref().map_or(
                    (
                        before.frame.x.to_pt(),
                        before.frame.y.to_pt(),
                        before.frame.width.to_pt(),
                        before.frame.height.to_pt(),
                    ),
                    |p| {
                        (
                            f64::from(p.x),
                            f64::from(p.y),
                            f64::from(p.width),
                            f64::from(p.height),
                        )
                    },
                );
                let mut object = before.clone();
                // The inspector shows the frame on the page; an object that
                // moves with a paragraph is measured from it.
                object.frame.x = Length::from_pt(frame.0);
                object.frame.y = Length::from_pt(frame.1);
                let on_page = object.frame;
                change(&mut object, frame);
                if object.frame == on_page {
                    object.frame = before.frame;
                } else {
                    let mut frame = object.frame;
                    frame.x = before.frame.x + (frame.x - on_page.x);
                    frame.y = before.frame.y + (frame.y - on_page.y);
                    let changed = Object {
                        frame: before.frame,
                        ..object.clone()
                    };
                    let reframed = desk_model::reframed(&changed, frame);
                    object.frame = reframed.frame;
                    object.kind = reframed.kind;
                    // A mask grows with the image, unless it changed too.
                    if object.picture.mask == before.picture.mask {
                        object.picture.mask = reframed.picture.mask;
                    }
                }
                refresh_contour(&mut object, before);
                super::tables::fit_tables(edit.document(), &mut object, before);
                let place = |o: &Object| (o.frame.x, o.frame.y);
                moved |= place(&object) != place(before);
                if object != *before {
                    edit.replace_shown(object)?;
                }
            }
            if moved {
                super::placement::follow_move(edit, &moving)?;
            }
            Ok(None)
        });
    }

    /// Whether an object is inside a group.
    pub(super) fn in_group(&self, id: NodeId) -> bool {
        let state = self.state.borrow();
        state.editor.document().objects().holder_of(id).is_some()
    }

    /// An object, as it shows on the page.
    pub(super) fn object_by_id(&self, id: NodeId) -> Object {
        self.state
            .borrow()
            .editor
            .document()
            .objects()
            .shown(id)
            .expect("a selected object is in the document")
    }
}

/// Traces again the contour that text wraps tightly around an object
/// whose shape, picture or size `before` changed (OBJ-17).
pub(crate) fn refresh_contour(object: &mut Object, before: &Object) {
    if object.contour.is_none() {
        return;
    }
    let changed = object.kind != before.kind
        || !object.picture.looks_like(&before.picture)
        || object.wrap_threshold != before.wrap_threshold
        || object.frame.width != before.frame.width
        || object.frame.height != before.frame.height;
    if changed {
        desk_render::trace_contour(object);
    }
}

#[cfg(test)]
mod tests {
    use desk_model::{Fill, Rgba, Shape};
    use gtk::gdk;

    use super::*;

    #[test]
    fn b124_ac18_ac19_an_object_inside_a_group_is_selected_and_changed() {
        use gdk::ModifierType as M;
        crate::with_gtk(|| {
            for document in [
                desk_model::Document::new_page_layout(),
                desk_model::Document::new_spreadsheet("Sheet", "Table"),
                desk_model::Document::new_presentation(),
            ] {
                let editor = TextEditor::new(&crate::view::DocumentView::new(), document);
                editor.select_all_objects();
                editor.delete_objects();
                let ids: Vec<NodeId> = [100.0, 220.0, 340.0, 100.0]
                    .into_iter()
                    .enumerate()
                    .map(|(i, x)| {
                        editor.insert_shape(NewShape::Rectangle);
                        let y = if i == 3 { 400.0 } else { 200.0 };
                        let frame = Frame::from_pt(x, y, 60.0, 40.0);
                        editor.set_object("Place", |o| o.frame = frame);
                        editor.selected_objects()[0]
                    })
                    .collect();
                let (a, b, c, outside) = (ids[0], ids[1], ids[2], ids[3]);
                editor.select_objects(vec![a, b, c]);
                editor.group_objects();
                let group = editor.selected_objects()[0];
                let selected = || editor.selected_objects();
                let shown = |id| {
                    let state = editor.state.borrow();
                    let (_, placed) = find(&state.layout, id).unwrap();
                    let (x, y) = placed.center();
                    (x.round(), y.round(), placed.object.rotation)
                };
                let press = |presses, id, modifiers| {
                    let (x, y, _) = shown(id);
                    let (x, y) = editor.view.to_area(0, x.into(), y.into()).unwrap();
                    let used = editor.press_object(presses, x, y, modifiers);
                    (used, x, y)
                };
                let click = |id, modifiers| {
                    assert!(press(1, id, modifiers).0);
                    editor.end_object_drag();
                };
                let none = M::empty();

                // A click selects the group and a double click the object
                // under it; then a click selects another of the group.
                click(b, none);
                assert_eq!(selected(), [group]);
                press(2, b, none);
                assert_eq!(selected(), [b]);
                assert_eq!(editor.object_info().unwrap().object.id, b);
                click(c, none);
                assert_eq!(selected(), [c]);
                // Shift adds one of the group, in the order of the group.
                click(a, M::SHIFT_MASK);
                assert_eq!(selected(), [a, c]);
                // With one outside, the group is what goes along.
                click(outside, M::SHIFT_MASK);
                assert_eq!(selected(), [group, outside]);
                // Tab goes around the group, and Escape out of it.
                press(1, outside, none);
                editor.end_object_drag();
                click(b, none);
                press(2, b, none);
                for next in [c, a, b] {
                    assert!(editor.object_key(gdk::Key::Tab, none));
                    assert_eq!(selected(), [next]);
                }
                // Its outline shows, without handles, under the object.
                {
                    let marks = editor.view.object_marks();
                    let handles: Vec<_> = marks.iter().map(|m| m.handles.len()).collect();
                    assert_eq!((handles, marks[0].holder), (vec![0, 8], true));
                }
                editor.object_key(gdk::Key::Escape, none);
                assert_eq!(selected(), []);
                press(2, b, none);
                editor.object_key(gdk::Key::Return, M::CONTROL_MASK);
                assert_eq!(selected(), [group]);

                // The group keeps the lock of its objects, which have an
                // order of their own.
                let mut state = crate::commands::State::default();
                press(2, b, none);
                editor.selected_object_state(&mut state);
                assert!(state.inside);
                use crate::commands::When;
                for when in [When::Unlocked, When::Objects, When::Group] {
                    assert!(!when.holds(&state), "{when:?}");
                }
                assert!(When::Forward.holds(&state) && When::Backward.holds(&state));

                // Turned with the group, it goes where it is dragged, and
                // the others stay.
                editor.select_objects(vec![group]);
                editor.arrange_objects("Rotate", |edit, ids| {
                    edit.rotate_objects(ids, 9_000).map(|()| None)
                });
                assert_eq!(shown(a), (250.0, 340.0, 9_000));
                let others = (shown(b), shown(c));
                press(2, a, none);
                assert_eq!(selected(), [a]);
                let (_, x, y) = press(1, a, none);
                let scale = editor.view.scale();
                editor.drag_objects(x + 90.0 * scale, y + 33.0 * scale, M::CONTROL_MASK);
                editor.end_object_drag();
                assert_eq!(shown(a), (340.0, 373.0, 9_000));
                assert_eq!((shown(b), shown(c)), others);
                assert_eq!(selected(), [a]);
                // The Inspector measures it as it shows.
                let info = editor.object_info().unwrap();
                assert!(info.inside);
                let rounded = |v: Option<f64>| v.map(f64::round);
                assert_eq!(rounded(info.measures.x), Some(320.0));
                assert_eq!(info.measures.rotation, Some(9_000));
                editor.set_object("Rotate", |o| o.rotation = 0);
                assert_eq!(shown(a), (340.0, 373.0, 0));
                assert_eq!((shown(b), shown(c)), others);
                editor.undo();
                editor.undo();

                // Deleted, it leaves the others, and the last is no group.
                editor.select_objects(vec![a, b]);
                editor.object_key(gdk::Key::Delete, none);
                assert_eq!(selected(), []);
                assert_eq!(editor.document().objects().len(), 2);
                assert_eq!(shown(c), others.1);
                editor.undo();

                // A locked group is not entered.
                editor.select_objects(vec![group]);
                editor.set_move_with_text(false);
                editor.lock_objects(true);
                press(2, b, none);
                assert_eq!(selected(), [group]);
            }
        });
    }

    #[test]
    fn b168_ac12_the_menu_keys_reach_the_window_with_objects_selected() {
        crate::with_gtk(|| {
            let editor = TextEditor::new(
                &crate::view::DocumentView::new(),
                desk_model::Document::new_word_processing(),
            );
            editor.insert_shape(NewShape::Star);
            assert!(editor.has_selected_objects());
            // The window opens the context menu with them, so the objects
            // leave them alone; other keys still do nothing.
            let none = gdk::ModifierType::empty();
            assert!(!editor.object_key(gdk::Key::Menu, none));
            assert!(!editor.object_key(gdk::Key::F10, gdk::ModifierType::SHIFT_MASK));
            assert!(editor.object_key(gdk::Key::a, none));
        });
    }

    #[test]
    fn obj_21_obj_25_presses_find_objects_but_behind_ones_only_off_the_text() {
        let mut editor = desk_model::Editor::new(desk_model::Document::new_word_processing());
        let start = editor.document().start();
        let (front, back) = editor
            .edit("Add", |e| {
                e.insert_text(start, "Some text at the top of the page.")?;
                // Filled, as shapes are inserted: an unfilled one is
                // found only on its outline.
                let fill = Some(Fill::Color(Rgba::rgb(0x6c, 0x9f, 0xd8)));
                let front = e.new_id();
                let mut ellipse = Object::new(
                    front,
                    Shape::Ellipse.into(),
                    Frame::from_pt(300.0, 400.0, 100.0, 50.0),
                );
                ellipse.style.fill = fill.clone();
                e.add_object(ellipse)?;
                let back = e.new_id();
                let mut behind = Object::new(
                    back,
                    Shape::Rectangle.into(),
                    Frame::from_pt(0.0, 0.0, 600.0, 800.0),
                );
                behind.style.fill = fill;
                behind.wrap = Wrap::Behind;
                e.insert_object(0, behind)?;
                Ok((front, back))
            })
            .unwrap();
        let layout = crate::lay_out(editor.document());
        let line = &layout.pages[0].lines[0];
        let (tx, ty) = (line.origin.0 + 5.0, (line.top() + line.bottom()) / 2.0);
        let all = Selectable {
            background: true,
            masters: true,
        };
        assert_eq!(hit(&layout, 0, 350.0, 420.0, 2.0, all), Some(front));
        assert_eq!(hit(&layout, 0, 10.0, 700.0, 2.0, all), Some(back));
        assert_eq!(hit(&layout, 0, tx, ty, 2.0, all), None);
        // Until background objects are made selectable (OBJ-25).
        let none = Selectable::default();
        assert_eq!(hit(&layout, 0, 350.0, 420.0, 2.0, none), Some(front));
        assert_eq!(hit(&layout, 0, 10.0, 700.0, 2.0, none), None);
    }
}

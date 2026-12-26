// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The commands of the Arrange menu on the selected objects: their order,
//! place, groups and lock (OBJ-24, OBJ-26).

use std::collections::HashSet;

use super::TextEditor;
use super::objects::{find, frame_of, moves_with_text, on_the_page};
use desk_layout::DocumentLayout;
use desk_model::{
    Anchor, Distribution, Edit, Frame, Layer, Length, ModelError, NodeId, ObjectAlignment,
};

/// The selected objects of each page, with every object of the page that
/// has a place in its order: those in the text have none. An object of a
/// section layout, which shows on many pages, counts on the first.
pub(super) fn orders(
    layout: &DocumentLayout,
    selected: &[NodeId],
) -> Vec<(Vec<NodeId>, HashSet<NodeId>)> {
    let mut left: HashSet<NodeId> = selected.iter().copied().collect();
    let mut pages = Vec::new();
    for page in &layout.pages {
        let placed = page
            .objects
            .iter()
            .filter(|o| o.object.anchor != Anchor::InText);
        let on_page: HashSet<NodeId> = placed.map(|o| o.object.id).collect();
        let chosen: Vec<NodeId> = on_page
            .iter()
            .copied()
            .filter(|id| left.remove(id))
            .collect();
        if !chosen.is_empty() {
            pages.push((chosen, on_page));
        }
        if left.is_empty() {
            break;
        }
    }
    pages
}

impl TextEditor {
    /// Changes the selected objects as one action of the history, and
    /// then selects those that `change` gives back, or keeps the
    /// selection when it gives none.
    pub fn arrange_objects(
        &self,
        name: &str,
        change: impl FnOnce(&mut Edit, &[NodeId]) -> Result<Option<Vec<NodeId>>, ModelError>,
    ) {
        let ids = self.selected_objects();
        if ids.is_empty() {
            return;
        }
        let selection = self.selection();
        let depth = self.state.borrow().editor.recorded();
        let result = self
            .state
            .borrow_mut()
            .editor
            .edit(name, |edit| change(edit, &ids));
        self.state.borrow_mut().typing = false;
        match result {
            Ok(selected) => {
                if self.state.borrow().editor.recorded() > depth {
                    self.state.borrow_mut().record(selection, selection);
                    if let Some(selected) = selected {
                        self.state.borrow_mut().objects = selected;
                    }
                    self.after_change(selection);
                }
            }
            Err(error) => gtk::glib::g_warning!("desk", "cannot arrange: {error}"),
        }
    }

    /// Moves the selected floating objects to the master of the section
    /// of their page, where they stay as they are and show on every page
    /// of the section (EST-21): "Move Objects to Section Master".
    pub fn move_objects_to_master(&self) {
        let placed: Vec<(NodeId, Anchor, Frame)> = {
            let state = self.state.borrow();
            on_the_page(&state)
                .iter()
                .filter_map(|&id| {
                    let (page, placed) = find(&state.layout, id)?;
                    let o = &placed.object;
                    if o.anchor == Anchor::InText || o.anchor.is_master() {
                        return None;
                    }
                    let section = state.layout.pages[page].section;
                    let key = state.layout.section_margins.get(section).copied().flatten();
                    // The master of the pages it is on: the first page of
                    // the section, its left pages or the others (EST-19).
                    let (place, _) = desk_layout::margin_of_page(
                        &state.layout,
                        page,
                        desk_model::MarginKind::Header,
                    );
                    Some((id, Anchor::Master(key, place.pages), frame_of(&placed)))
                })
                .collect()
        };
        self.move_objects("Move to Section Master", placed);
    }

    /// Moves the selected objects of a master to the page where they are
    /// selected, as floating objects of that page alone: "Move Objects to
    /// Page".
    pub fn move_objects_to_page(&self) {
        let placed: Vec<(NodeId, Anchor, Frame)> = {
            let state = self.state.borrow();
            on_the_page(&state)
                .iter()
                .filter_map(|&id| {
                    let (page, placed) = find(&state.layout, id)?;
                    placed
                        .object
                        .anchor
                        .is_master()
                        .then(|| (id, Anchor::Page(page as u32), frame_of(&placed)))
                })
                .collect()
        };
        self.move_objects("Move to Page", placed);
    }

    /// Gives objects another anchor, with the frame they have on the page,
    /// and keeps those selected that can still be.
    pub(super) fn move_objects(&self, name: &str, placed: Vec<(NodeId, Anchor, Frame)>) {
        if placed.is_empty() {
            return;
        }
        let selectable = self.selectable();
        let keep: Vec<NodeId> = placed
            .iter()
            .filter(|(_, anchor, _)| !anchor.is_master() || selectable.masters)
            .map(|(id, ..)| *id)
            .collect();
        self.arrange_objects(name, move |edit, _| {
            for (id, anchor, frame) in placed {
                edit.place_object(id, anchor, frame)?;
            }
            Ok(Some(keep))
        });
    }

    /// Puts the selected objects in the line of the text, or takes them
    /// out of it to float where they are drawn (OBJ-01). An object goes in
    /// the text where its top left corner is, or at the cursor when no
    /// text is there.
    pub fn set_objects_inline(&self, inline: bool) {
        if !inline {
            self.float_objects("Floating", true);
            return;
        }
        let mut targets = Vec::new();
        {
            let state = self.state.borrow();
            let document = state.editor.document();
            let cursor = super::at_spot(document, state.selection.ordered().0).ok();
            for id in self.selected_objects() {
                let Some((page, o)) = find(&state.layout, id) else {
                    continue;
                };
                if o.object.anchor == Anchor::InText {
                    continue;
                }
                let (x, y) = (f64::from(o.x), f64::from(o.y));
                let at = crate::text_nav::hit(&state.layout, page, x, y)
                    .and_then(|spot| super::at_spot(document, spot).ok())
                    .or(cursor);
                targets.extend(at.map(|at| (id, at)));
            }
        }
        if targets.is_empty() {
            return;
        }
        self.arrange_objects("Inline", |edit, _| {
            for (id, at) in targets {
                edit.put_object_in_text(id, at)?;
            }
            Ok(None)
        });
    }

    /// Takes the selected objects out of the lines of the text to float
    /// where they are drawn, moving with the text or, with those that move
    /// with it already, fixed on their page (OBJ-01).
    pub(super) fn float_objects(&self, name: &str, moves: bool) {
        let ids = self.selected_objects();
        let moving = if moves { Vec::new() } else { self.moving(&ids) };
        let in_text: Vec<(NodeId, usize, Length, Length)> = {
            let state = self.state.borrow();
            ids.iter()
                .filter_map(|&id| Some((id, find(&state.layout, id)?)))
                .filter(|(_, (_, o))| o.object.anchor == Anchor::InText)
                .map(|(id, (page, o))| {
                    let length = |v: f32| Length::from_pt(f64::from(v));
                    (id, page, length(o.x), length(o.y))
                })
                .collect()
        };
        if in_text.is_empty() && moving.is_empty() {
            return;
        }
        self.arrange_objects(name, |edit, _| {
            for &(id, page, x, y) in &in_text {
                let Some(object) = edit.document().objects().get(id) else {
                    continue;
                };
                let frame = Frame {
                    x,
                    y,
                    ..object.frame
                };
                edit.float_object(id, edit.document().anchor_on(page), frame)?;
            }
            // They stand where they were, which is not a move (W148).
            edit.untracked(|edit| {
                super::placement::fix_on_pages(edit, &moving)?;
                if moves {
                    let floating: Vec<NodeId> = in_text.iter().map(|o| o.0).collect();
                    super::placement::let_move(edit, &floating)?;
                }
                Ok(())
            })?;
            Ok(None)
        });
    }

    /// Moves the selected objects in front of others or behind them.
    pub fn layer_objects(&self, layer: Layer) {
        let name = match layer {
            Layer::Front => "Bring to Front",
            Layer::Forward => "Bring Forward",
            Layer::Backward => "Send Backward",
            Layer::Back => "Send to Back",
        };
        let pages = {
            let state = self.state.borrow();
            orders(&state.layout, &state.objects)
        };
        let inside = self
            .selected_objects()
            .first()
            .is_some_and(|&id| self.in_group(id));
        self.arrange_objects(name, |edit, ids| {
            if inside {
                edit.layer_objects(ids, |_| true, layer)?;
            }
            for (chosen, page) in &pages {
                edit.layer_objects(chosen, |o| page.contains(&o.id), layer)?;
            }
            Ok(None)
        });
    }

    /// Lines up the selected objects.
    pub fn align_objects(&self, alignment: ObjectAlignment) {
        self.arrange_on_pages("Align", |edit, ids| {
            edit.align_objects(ids, alignment).map(|()| None)
        });
    }

    /// Spreads the selected objects evenly.
    pub fn distribute_objects(&self, distribution: Distribution) {
        self.arrange_on_pages("Distribute", |edit, ids| {
            edit.distribute_objects(ids, distribution).map(|()| None)
        });
    }

    /// Groups the selected objects, and selects the group.
    pub fn group_objects(&self) {
        self.arrange_on_pages("Group", |edit, ids| {
            Ok(edit.group_objects(ids)?.map(|id| vec![id]))
        });
    }

    /// Combines the selected shapes into one, as Format > Shapes and
    /// Lines of Pages 15.4 does, and selects it (W113).
    pub fn combine_shapes(&self, how: desk_model::Combine) {
        let name = match how {
            desk_model::Combine::Unite => "Unite",
            desk_model::Combine::Intersect => "Intersect",
            desk_model::Combine::Subtract => "Subtract",
            desk_model::Combine::Exclude => "Exclude",
        };
        self.arrange_on_pages(name, |edit, ids| {
            Ok(edit.combine_shapes(ids, how)?.map(|id| vec![id]))
        });
    }

    /// Makes each selected shape of several parts into one shape for each
    /// part, and selects them (W113).
    pub fn break_apart_shapes(&self) {
        self.arrange_objects("Break Apart", |edit, ids| {
            let made = edit.break_apart_shapes(ids)?;
            Ok((!made.is_empty()).then_some(made))
        });
    }

    /// Breaks the selected groups into their objects, and selects them.
    pub fn ungroup_objects(&self) {
        self.arrange_objects("Ungroup", |edit, ids| Ok(Some(edit.ungroup_objects(ids)?)));
    }

    /// Locks the selected objects, or unlocks them. Those that move with
    /// the text are not locked, as in Pages.
    pub fn lock_objects(&self, locked: bool) {
        let name = if locked { "Lock" } else { "Unlock" };
        self.arrange_objects(name, |edit, ids| {
            let objects = edit.document().objects();
            let fixed = |id: &NodeId| !objects.get(*id).is_some_and(moves_with_text);
            let ids: Vec<NodeId> = (ids.iter().copied())
                .filter(|id| !locked || fixed(id))
                .collect();
            edit.lock_objects(&ids, locked).map(|()| None)
        });
    }

    /// Flips the selected objects left to right, or upside down.
    pub fn flip_objects(&self, horizontally: bool) {
        let name = if horizontally {
            "Flip Horizontally"
        } else {
            "Flip Vertically"
        };
        self.arrange_objects(name, |edit, ids| {
            edit.flip_objects(ids, horizontally).map(|()| None)
        });
    }

    /// Removes the selected objects, but the locked ones.
    pub fn delete_objects(&self) {
        self.arrange_objects("Delete", |edit, ids| {
            edit.delete_objects(ids)?;
            let left = ids
                .iter()
                .copied()
                .filter(|id| edit.document().objects().get(*id).is_some())
                .collect();
            Ok(Some(left))
        });
    }
}

#[cfg(test)]
mod tests {
    use super::super::object_inserts::NewShape;
    use desk_model::ObjectKind;

    use super::*;

    /// T171, S045.
    #[test]
    fn b124_t171_s045_the_order_is_that_of_the_page_the_sheet_or_the_slide() {
        crate::with_gtk(|| {
            let mut slides = desk_model::Editor::new(desk_model::Document::new_presentation());
            slides.edit("Add", |e| e.add_layout_page(0)).unwrap();
            for document in [
                desk_model::Document::new_word_processing(),
                desk_model::Document::new_spreadsheet("Sheet", "Table"),
                slides.document().clone(),
            ] {
                let two_slides = document.slides().is_some_and(|s| s.len() > 1);
                let editor = TextEditor::new(&crate::view::DocumentView::new(), document);
                let insert = |shape| {
                    editor.insert_shape(shape);
                    editor.selected_objects()[0]
                };
                let mut on_page = vec![insert(NewShape::Star), insert(NewShape::Ellipse)];
                if two_slides {
                    // In front in the document, on the other slide.
                    let far = insert(NewShape::Rectangle);
                    editor.set_object("Move", |o| o.anchor = Anchor::Page(1));
                    assert!(!on_page.contains(&far));
                }
                if editor.document().is_spreadsheet() {
                    // The table that a sheet starts with.
                    let objects = editor.document().objects().iter().map(|o| o.id).collect();
                    on_page = objects;
                }
                let state = |ids: &[NodeId]| {
                    editor.select_objects(ids.to_vec());
                    let mut state = crate::commands::State::default();
                    editor.selected_object_state(&mut state);
                    (state.front, state.back)
                };
                let (first, last) = (on_page[0], on_page[on_page.len() - 1]);
                assert_eq!(state(&[last]), (true, false));
                assert_eq!(state(&[first]), (false, true));
                // With every object of the page, none is passed.
                assert_eq!(state(&on_page), (true, true));
                state(&[first]);
                editor.layer_objects(Layer::Front);
                assert_eq!(state(&[first]), (true, false));
                // The order of the other slide stays.
                if two_slides {
                    let document = editor.document();
                    let order: Vec<Anchor> = document.objects().iter().map(|o| o.anchor).collect();
                    assert_eq!(*order.last().unwrap(), Anchor::Page(1));
                }
            }
        });
    }

    /// S110, S111, S112.
    #[test]
    fn b124_s110_s111_s112_objects_are_lined_up_spread_grouped_flipped_and_locked_on_every_surface()
    {
        crate::with_gtk(|| {
            for document in [
                desk_model::Document::new_word_processing(),
                desk_model::Document::new_spreadsheet("Sheet", "Table"),
                desk_model::Document::new_presentation(),
            ] {
                let editor = TextEditor::new(&crate::view::DocumentView::new(), document);
                let ids: Vec<NodeId> = [(10.0, 10.0), (30.0, 90.0), (200.0, 200.0)]
                    .into_iter()
                    .map(|(x, y)| {
                        editor.insert_shape(NewShape::Rectangle);
                        let frame = Frame::from_pt(x, y, 20.0, 40.0);
                        editor.set_object("Place", |o| o.frame = frame);
                        editor.selected_objects()[0]
                    })
                    .collect();
                let places = || -> Vec<(f64, f64)> {
                    let state = editor.state.borrow();
                    let round = |v: f32| (f64::from(v) * 100.0).round() / 100.0;
                    ids.iter()
                        .map(|&id| find(&state.layout, id).unwrap().1)
                        .map(|o| (round(o.x), round(o.y)))
                        .collect()
                };
                editor.select_objects(ids.clone());
                editor.distribute_objects(Distribution::Evenly);
                assert_eq!(places(), [(10.0, 10.0), (105.0, 105.0), (200.0, 200.0)]);
                editor.align_objects(ObjectAlignment::Left);
                assert_eq!(places(), [(10.0, 10.0), (10.0, 105.0), (10.0, 200.0)]);
                editor.group_objects();
                let group = editor.object_info().unwrap();
                assert!(matches!(group.object.kind, ObjectKind::Group(_)));
                assert_eq!(group.measures.height, Some(230.0));
                editor.flip_objects(true);
                assert!(editor.object_info().unwrap().object.flip_horizontal);
                editor.ungroup_objects();
                assert_eq!(editor.selected_objects().len(), 3);
                // A locked object stays where it is.
                editor.set_move_with_text(false);
                editor.lock_objects(true);
                editor.align_objects(ObjectAlignment::Top);
                assert_eq!(places()[2], (10.0, 200.0));
            }
        });
    }

    /// The order, Group and the copies of the objects of a group (D-154).
    #[test]
    fn b124_ac20_the_commands_act_among_the_objects_of_a_group() {
        use crate::commands::When;
        crate::with_gtk(|| {
            for document in [
                desk_model::Document::new_page_layout(),
                desk_model::Document::new_spreadsheet("Sheet", "Table"),
                desk_model::Document::new_presentation(),
            ] {
                let on_page = !document.is_spreadsheet() && !document.is_presentation();
                let editor = TextEditor::new(&crate::view::DocumentView::new(), document);
                editor.select_all_objects();
                editor.delete_objects();
                let ids: Vec<NodeId> = [100.0, 220.0, 340.0]
                    .into_iter()
                    .map(|x| {
                        editor.insert_shape(NewShape::Rectangle);
                        let frame = Frame::from_pt(x, 200.0, 60.0, 40.0);
                        editor.set_object("Place", |o| o.frame = frame);
                        editor.selected_objects()[0]
                    })
                    .collect();
                let [a, b, c] = ids[..] else { unreachable!() };
                editor.select_objects(ids.clone());
                editor.group_objects();
                let group = editor.selected_objects()[0];
                editor.set_object("Rotate", |o| o.rotation = 9_000);
                let members = |id| -> Vec<NodeId> {
                    let document = editor.document();
                    let group = document.objects().get(id).unwrap();
                    group.members().iter().map(|m| m.id).collect()
                };
                let shown = |id| {
                    let state = editor.state.borrow();
                    let (_, placed) = find(&state.layout, id).unwrap();
                    let (x, y) = placed.center();
                    (x.round(), y.round())
                };
                let holds = |when: When| {
                    let mut state = crate::commands::State::default();
                    editor.selected_object_state(&mut state);
                    when.holds(&state)
                };

                editor.select_objects(vec![a]);
                assert!(holds(When::Forward) && !holds(When::Backward));
                editor.layer_objects(Layer::Forward);
                assert_eq!(members(group), [b, a, c]);
                editor.layer_objects(Layer::Front);
                assert_eq!(members(group), [b, c, a]);
                assert!(!holds(When::Forward) && holds(When::Backward));
                editor.undo();
                editor.undo();
                assert_eq!(members(group), [a, b, c]);

                // Two of them make a group inside, and all three do not.
                editor.select_objects(ids.clone());
                assert!(!holds(When::Objects));
                let before = [a, b, c].map(shown);
                editor.select_objects(vec![a, c]);
                assert!(holds(When::Objects));
                editor.group_objects();
                let inner = editor.selected_objects()[0];
                assert_eq!(members(group), [b, inner]);
                assert_eq!(members(inner), [a, c]);
                assert_eq!([a, b, c].map(shown), before);
                assert!(holds(When::Group) && !holds(When::Unlocked));
                editor.ungroup_objects();
                assert_eq!(members(group), [b, a, c]);
                assert_eq!(editor.selected_objects(), [a, c]);
                assert_eq!([a, b, c].map(shown), before);
                editor.undo();
                editor.undo();

                // A copy goes on a page of a document, and stays in the
                // group on a sheet and on a slide.
                editor.select_objects(vec![b]);
                let at = shown(b);
                editor.duplicate_objects();
                let copy = editor.selected_objects()[0];
                assert_eq!(shown(copy), (at.0 + 10.0, at.1 + 10.0));
                let place = |on_page: bool, last: NodeId| {
                    let inside = members(group).last() == Some(&last);
                    assert_eq!((inside, members(group)[..3] == ids), (!on_page, true));
                    assert_eq!([a, b, c].map(shown), before);
                };
                place(on_page, copy);
                editor.undo();

                editor.select_objects(vec![b]);
                assert!(editor.copy_objects());
                assert!(editor.paste_objects(true));
                let copy = editor.selected_objects()[0];
                assert_eq!(shown(copy), (at.0 + 10.0, at.1 + 10.0));
                place(on_page, copy);
                editor.undo();
            }
        });
    }
}

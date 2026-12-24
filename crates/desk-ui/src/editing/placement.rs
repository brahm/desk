// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! What an object of a word processing document moves with: its page, as
//! Stay on Page says, or the text, as Move with Text says (OBJ-01, B-124).
//!
//! An object that moves with the text keeps its place from the paragraph
//! that starts nearest above it on its page. The commands that line up,
//! join or move objects put them on the page first, where one measure
//! holds for all, and give them their paragraphs again after.

use std::collections::HashSet;

use desk_layout::DocumentLayout;
use desk_model::{
    Anchor, Document, Edit, Length, ModelError, NodeId, Object, ObjectKind, Objects, Shape, Wrap,
};

use super::TextEditor;
use super::objects::find;
use super::player::is_sound;
use crate::view::PinMark;

/// How often the text is laid out until the objects stand where they were
/// put, as the text that goes around them moves the paragraphs.
const LAYOUTS: usize = 3;

/// How far from the top of an object the lines are that tell which column
/// it is in, in points.
const NEAR: f32 = 36.0;

/// How much of a line above the top of an object is not above it, in
/// points.
const BESIDE: f32 = 0.5;

/// How far off its place an object may be left, in points.
const CLOSE: f64 = 0.01;

/// An object that moves with the text, and the way from its paragraph to
/// the top left corner of its page.
#[derive(Clone, Copy, Debug)]
pub(super) struct Moving {
    pub id: NodeId,
    page: usize,
    across: Length,
    down: Length,
}

impl Moving {
    /// The object fixed on its page where it shows.
    pub fn on_page(&self, object: &Object) -> Object {
        let mut fixed = desk_model::translated(object, self.across, self.down);
        fixed.anchor = Anchor::Page(u32::try_from(self.page).unwrap_or(u32::MAX));
        fixed
    }
}

/// Whether the document has body text, which an object can move with.
pub(super) fn has_text(document: &Document) -> bool {
    !document.page_setup().is_page_layout() && document.sheets().is_none()
}

/// An object that is on its own, not in a group, which has the anchor of
/// all in it.
fn own(objects: &Objects, id: NodeId) -> Option<&Object> {
    objects.index_of(id).and_then(|_| objects.get(id))
}

/// The objects of `ids` with those that connection lines join them to,
/// one after another, and the lines. All have the same anchor, which a
/// line needs to follow what it joins.
fn with_joined(objects: &Objects, ids: &[NodeId]) -> Vec<NodeId> {
    let lines: Vec<(NodeId, Vec<NodeId>)> = objects
        .iter()
        .filter_map(|o| match &o.kind {
            ObjectKind::Shape(Shape::Connection(line)) => {
                let ends = [line.start, line.end].into_iter().flatten();
                Some((o.id, std::iter::once(o.id).chain(ends).collect()))
            }
            _ => None,
        })
        .collect();
    let mut all = ids.to_vec();
    let mut at = 0;
    while let Some(&id) = all.get(at) {
        at += 1;
        for (_, joined) in lines.iter().filter(|(_, joined)| joined.contains(&id)) {
            for &other in joined {
                if !all.contains(&other) {
                    all.push(other);
                }
            }
        }
    }
    all
}

/// The paragraph that an object with its top left corner at a point of a
/// page moves with, by its index, and where it starts on the page: the one
/// that starts nearest above the point in the column there, or else the
/// first one that starts on the page. None when none does.
fn paragraph_at(layout: &DocumentLayout, page: usize, x: f32, y: f32) -> Option<(usize, f32)> {
    let lines = &layout.pages.get(page)?.lines;
    let far = |top: f32, bottom: f32| {
        let away = (top - y).max(y - bottom).max(0.0);
        if away <= NEAR { 0.0 } else { away }
    };
    let column = lines
        .iter()
        .filter(|l| l.origin.0 <= x)
        .map(|l| (far(l.top(), l.bottom()), l.origin.0))
        .min_by(|a, b| a.0.total_cmp(&b.0).then(b.1.total_cmp(&a.1)))
        .map(|(_, left)| left);
    let starts = || lines.iter().filter(|l| l.index == 0);
    // One that starts where the object does is beside it, not above, as the
    // line under that of the cursor is beside a new object.
    let above = |l: &&desk_layout::PlacedLine| l.origin.1 + BESIDE < y;
    starts()
        .filter(above)
        .filter(|l| column.is_none_or(|left| (l.origin.0 - left).abs() < 0.5))
        .max_by(|a, b| a.origin.1.total_cmp(&b.origin.1))
        .or_else(|| starts().rfind(above))
        .or_else(|| starts().next())
        .map(|l| (l.paragraph, l.origin.1))
}

/// Puts objects that move with the text on their pages, where they show.
pub(super) fn fix_on_pages(edit: &mut Edit, moving: &[Moving]) -> Result<(), ModelError> {
    for m in moving {
        if let Some(object) = edit.document().objects().get(m.id)
            && matches!(object.anchor, Anchor::Paragraph(_))
        {
            let fixed = m.on_page(object);
            edit.replace_object(fixed)?;
        }
    }
    Ok(())
}

/// Makes the objects of `ids` that are fixed on a page move with the text,
/// standing where they are, with those joined to them. Objects joined by
/// lines move with one paragraph, that of the topmost. In a document with
/// no body text, and on a page where no paragraph starts, they stay on the
/// page.
pub(super) fn let_move(edit: &mut Edit, ids: &[NodeId]) -> Result<(), ModelError> {
    if !has_text(edit.document()) {
        return Ok(());
    }
    edit.follow_connections()?;
    let objects = edit.document().objects();
    // Those joined, on one page, with their frames on it.
    let mut together: Vec<Vec<Object>> = Vec::new();
    for &id in ids {
        if together.iter().flatten().any(|o| o.id == id) {
            continue;
        }
        let Some(page) = own(objects, id).map(|o| o.anchor) else {
            continue;
        };
        if !matches!(page, Anchor::Page(_)) {
            continue;
        }
        let joined: Vec<Object> = with_joined(objects, &[id])
            .into_iter()
            .filter_map(|id| own(objects, id).filter(|o| o.anchor == page).cloned())
            .collect();
        together.push(joined);
    }
    if together.is_empty() {
        return Ok(());
    }
    for _ in 0..LAYOUTS {
        let layout = crate::lay_out(edit.document());
        let mut changed = false;
        for objects in &together {
            let topmost = objects.iter().min_by_key(|o| o.frame.y);
            let Some((top, Anchor::Page(page))) = topmost.map(|o| (o, o.anchor)) else {
                continue;
            };
            let start = paragraph_at(
                &layout,
                page as usize,
                top.frame.x.to_pt() as f32,
                top.frame.y.to_pt() as f32,
            );
            let start = start.and_then(|(index, y)| {
                let paragraph = edit.document().body().get(index)?.id();
                Some((paragraph, Length::from_pt(f64::from(y))))
            });
            for on_page in objects {
                let object = start.map_or_else(
                    || on_page.clone(),
                    |(paragraph, y)| {
                        let mut object =
                            desk_model::translated(on_page, Length::ZERO, Length::ZERO - y);
                        object.anchor = Anchor::Paragraph(paragraph);
                        // The text goes under a sound, as in Pages 16.0
                        // (D-171).
                        if is_sound(&object) {
                            object.wrap = Wrap::Through;
                        }
                        object
                    },
                );
                let Some(now) = edit.document().objects().get(object.id) else {
                    continue;
                };
                let off = (now.frame.y - object.frame.y).to_pt().abs();
                if now.anchor != object.anchor || off >= CLOSE {
                    // The tracked change it is in may be another by now.
                    let moved = now.moved;
                    edit.replace_object(Object { moved, ..object })?;
                    changed = true;
                }
            }
        }
        if !changed {
            break;
        }
    }
    Ok(())
}

/// Gives a new object Text Wrap Automatic, as Pages does, in a document
/// with body text. A text box has the wrap of its default look, and what
/// was given another wrap keeps it.
pub(super) fn wrap_as_new(document: &Document, object: &mut Object) {
    if has_text(document)
        && object.wrap == Wrap::Both
        && !matches!(object.kind, ObjectKind::TextBox(_))
    {
        object.wrap = Wrap::Automatic;
    }
}

/// Adds a new object, which moves with the text where there is some.
pub(super) fn add_moving(edit: &mut Edit, mut object: Object) -> Result<(), ModelError> {
    let id = object.id;
    wrap_as_new(edit.document(), &mut object);
    edit.add_object(object)?;
    // Where it goes is part of adding it, not a move (W148).
    edit.untracked(|edit| let_move(edit, &[id]))
}

/// Gives objects that move with the text the paragraph above where they
/// are, after a change moved some of them.
pub(super) fn follow_move(edit: &mut Edit, moving: &[Moving]) -> Result<(), ModelError> {
    fix_on_pages(edit, moving)?;
    let ids: Vec<NodeId> = moving.iter().map(|m| m.id).collect();
    let_move(edit, &ids)
}

impl TextEditor {
    /// Which of some objects move with the text, not in its lines, and
    /// where they are, with those joined to them.
    pub(super) fn moving(&self, ids: &[NodeId]) -> Vec<Moving> {
        let state = self.state.borrow();
        let document = state.editor.document();
        if !has_text(document) {
            return Vec::new();
        }
        let objects = document.objects();
        let moves = |id: &NodeId| {
            own(objects, *id).is_some_and(|o| matches!(o.anchor, Anchor::Paragraph(_)))
        };
        // Nothing changes in a locked object.
        let free = |id: &NodeId| objects.get(*id).is_some_and(|o| !o.locked);
        let ids: Vec<NodeId> = ids.iter().copied().filter(free).collect();
        let ids: Vec<NodeId> = with_joined(objects, &ids)
            .into_iter()
            .filter(moves)
            .collect();
        if ids.is_empty() {
            return Vec::new();
        }
        // The pages of the document itself, not as Screen View or a
        // preview of a merge shows it.
        let own;
        let layout = if state.screen.is_some() || state.merge_preview.is_some() {
            own = crate::lay_out(document);
            &own
        } else {
            &state.layout
        };
        ids.into_iter()
            .filter_map(|id| {
                let (page, placed) = find(layout, id)?;
                let frame = objects.get(id)?.frame;
                Some(Moving {
                    id,
                    page,
                    across: Length::from_pt(f64::from(placed.x)) - frame.x,
                    down: Length::from_pt(f64::from(placed.y)) - frame.y,
                })
            })
            .collect()
    }

    /// Changes the selected objects as [`Self::arrange_objects`] does, with
    /// all of them measured from the corner of their page: for a command
    /// that lines them up or makes one of them.
    pub(super) fn arrange_on_pages(
        &self,
        name: &str,
        change: impl FnOnce(&mut Edit, &[NodeId]) -> Result<Option<Vec<NodeId>>, ModelError>,
    ) {
        let moving = self.moving(&self.selected_objects());
        self.arrange_objects(name, |edit, ids| {
            let before = edit.document().clone();
            fix_on_pages(edit, &moving)?;
            let made = change(edit, ids)?;
            if !moving.is_empty() {
                let ids = moving.iter().map(|m| m.id);
                let ids: Vec<NodeId> = ids.chain(made.iter().flatten().copied()).collect();
                let_move(edit, &ids)?;
                // One that moved nothing is not an action.
                if before.objects().iter().eq(edit.document().objects().iter()) {
                    edit.start_over(before);
                }
            }
            Ok(made)
        });
    }

    /// Changes the selected objects as [`Self::arrange_objects`] does, and
    /// gives those that move with the text the paragraph above where they
    /// are after it, with `others` that it joins to them: for a move.
    pub(super) fn arrange_moved(
        &self,
        name: &str,
        others: &[NodeId],
        change: impl FnOnce(&mut Edit, &[NodeId]) -> Result<Option<Vec<NodeId>>, ModelError>,
    ) {
        let moving = self.moving(&[&self.selected_objects()[..], others].concat());
        self.arrange_objects(name, |edit, ids| {
            let made = change(edit, ids)?;
            follow_move(edit, &moving)?;
            Ok(made)
        });
    }

    /// Makes the selected objects move with the text, or stay on their
    /// page, where they are (OBJ-01). One in a line of the text leaves it
    /// to stay on the page.
    pub fn set_move_with_text(&self, moves: bool) {
        if !moves {
            self.float_objects("Stay on Page", false);
            return;
        }
        self.arrange_objects("Move with Text", |edit, ids| {
            let free: Vec<NodeId> = (ids.iter().copied())
                .filter(|id| {
                    edit.document()
                        .objects()
                        .get(*id)
                        .is_some_and(|o| !o.locked)
                })
                .collect();
            edit.untracked(|edit| let_move(edit, &free))?;
            Ok(None)
        });
    }

    /// Shows a pin in the text where the paragraph starts that each
    /// selected object moves with.
    pub(super) fn show_pins(&self) {
        let pins = {
            let state = self.state.borrow();
            let document = state.editor.document();
            pins(document, &state.layout, &state.objects)
        };
        self.view.set_pins(pins);
    }
}

/// The pins of the objects of `ids` that move with the text.
fn pins(document: &Document, layout: &DocumentLayout, ids: &[NodeId]) -> Vec<PinMark> {
    let with = |&id: &NodeId| match document.objects().get(id)?.anchor {
        Anchor::Paragraph(paragraph) => document.body().index_of(paragraph),
        _ => None,
    };
    let paragraphs: HashSet<usize> = ids.iter().filter_map(with).collect();
    if paragraphs.is_empty() {
        return Vec::new();
    }
    let mut pins = Vec::new();
    for (page, placed) in layout.pages.iter().enumerate() {
        let starts = placed.lines.iter().filter(|l| l.index == 0);
        for line in starts.filter(|l| paragraphs.contains(&l.paragraph)) {
            let x = line.line.carets.first().map_or(line.line.x, |c| c.1);
            let at = (f64::from(line.origin.0 + x), f64::from(line.top()));
            pins.push(PinMark { page, at });
        }
    }
    pins
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::editing::object_inserts::NewShape;
    use crate::editing::{Selection, Spot};
    use desk_model::{Distribution, ObjectAlignment};

    /// An editor of a word processing document with some paragraphs.
    fn editor_with(text: &str) -> TextEditor {
        let editor = TextEditor::new(
            &crate::view::DocumentView::new(),
            Document::new_word_processing(),
        );
        editor.replace_selection("Typing", text);
        editor
    }

    /// Where an object shows: its page, and its left and its top there.
    fn place(editor: &TextEditor, id: NodeId) -> (usize, f64, f64) {
        let state = editor.state.borrow();
        let (page, placed) = find(&state.layout, id).unwrap();
        let round = |v: f32| (f64::from(v) * 10.0).round() / 10.0;
        (page, round(placed.x), round(placed.y))
    }

    fn anchor(editor: &TextEditor, id: NodeId) -> Anchor {
        editor.document().objects().get(id).unwrap().anchor
    }

    /// The paragraph that an object moves with, by its index.
    fn paragraph(editor: &TextEditor, id: NodeId) -> Option<usize> {
        match anchor(editor, id) {
            Anchor::Paragraph(p) => editor.document().body().index_of(p),
            _ => None,
        }
    }

    /// Where a paragraph starts on its page.
    fn start(editor: &TextEditor, paragraph: usize) -> f64 {
        let state = editor.state.borrow();
        let mut lines = state.layout.pages.iter().flat_map(|p| &p.lines);
        let line = lines.find(|l| l.paragraph == paragraph && l.index == 0);
        f64::from(line.unwrap().origin.1)
    }

    /// A shape of 80 by 40 points at a place of the page shown.
    fn shape_at(editor: &TextEditor, x: f64, y: f64) -> NodeId {
        editor.insert_shape(NewShape::Rectangle);
        editor.set_object("Place", |o| {
            o.frame = desk_model::Frame::from_pt(x, y, 80.0, 40.0);
        });
        editor.selected_objects()[0]
    }

    const TEN: &str = "one\ntwo\nthree\nfour\nfive\nsix\nseven\neight\nnine\nten";

    #[test]
    fn obj_01_b124_ac34_ac35_ac36_ac40_an_object_moves_with_the_paragraph_above_it() {
        crate::with_gtk(|| {
            let editor = editor_with(TEN);
            let y = start(&editor, 4) + 3.0;
            let shape = shape_at(&editor, 300.0, y);
            assert_eq!(paragraph(&editor, shape), Some(4));
            let wrap = |id| editor.document().objects().get(id).unwrap().wrap;
            assert_eq!(wrap(shape), Wrap::Automatic);
            let (page, x, top) = place(&editor, shape);
            assert_eq!((page, x), (0, 300.0));
            assert!((top - y).abs() < 0.2, "{top} {y}");

            // A new one goes under the line of the cursor, in the middle of
            // the page.
            editor.select(Selection::cursor(Spot::new(2, 1)));
            editor.insert_shape(NewShape::Rectangle);
            let new = editor.selected_objects()[0];
            let below = {
                let state = editor.state.borrow();
                let caret = crate::text_nav::caret(&state.layout, Spot::new(2, 1));
                caret.unwrap().bottom
            };
            let (_, x, top_of_new) = place(&editor, new);
            let width = editor.state.borrow().layout.setup.width.to_pt();
            assert!((x + 50.0 - width / 2.0).abs() < 0.2 && (top_of_new - below).abs() < 0.2);
            assert_eq!(paragraph(&editor, new), Some(2));
            editor.undo();

            // Text added above takes it along, and text below does not.
            let before = start(&editor, 4);
            editor.select(Selection::cursor(Spot::new(1, 0)));
            editor.replace_selection("Typing", "new\nnew\n");
            let down = start(&editor, 6) - before;
            assert!(down > 10.0);
            assert!((place(&editor, shape).2 - top - down).abs() < 0.2);
            editor.select(Selection::cursor(Spot::new(9, 0)));
            editor.replace_selection("Typing", "new\n");
            assert!((place(&editor, shape).2 - top - down).abs() < 0.2);

            // Backspace at its start joins the paragraph with the one before,
            // which it moves with from then on.
            editor.select(Selection::cursor(Spot::new(6, 0)));
            editor.delete(false, false);
            assert_eq!(paragraph(&editor, shape), Some(5));

            // The arrows and a value typed give it the paragraph there.
            editor.select_objects(vec![shape]);
            let y = start(&editor, 7) - 1.0;
            editor.set_object("Move", |o| o.frame.y = Length::from_pt(y));
            assert_eq!(paragraph(&editor, shape), Some(6));
            for _ in 0..2 {
                assert!(editor.object_key(gtk::gdk::Key::Down, gtk::gdk::ModifierType::empty()));
            }
            assert_eq!(paragraph(&editor, shape), Some(7));
            assert!((place(&editor, shape).2 - y - 2.0).abs() < 0.2);
            // Above the text, it moves with the first paragraph.
            editor.set_object("Move", |o| o.frame.y = Length::from_pt(10.0));
            assert_eq!(paragraph(&editor, shape), Some(0));
            assert_eq!(place(&editor, shape), (0, 300.0, 10.0));
        });
    }

    #[test]
    fn b124_ac43_w127_a_new_table_goes_in_the_line_and_a_new_chart_does_not() {
        crate::with_gtk(|| {
            let editor = editor_with(TEN);
            let last = || editor.document().objects().iter().last().unwrap().clone();
            editor.select(Selection::cursor(Spot::new(2, 5)));
            editor.insert_table();
            let table = last();
            assert_eq!(table.anchor, Anchor::InText);
            let marks = editor.document().object_marks();
            let third = editor.document().body().get(2).unwrap().id();
            let at = marks[&table.id];
            assert_eq!((at.paragraph, at.offset), (third, 5));
            // Its first cell under the header is ready to type in.
            assert!(editor.selected_cells().is_some());
            // With an object selected, one goes on the page beside it.
            editor.insert_table();
            let floating = last();
            assert!(matches!(floating.anchor, Anchor::Paragraph(_)));
            // Shift and a click do not add one in the line to the selection.
            editor.set_object("Move", |o| o.frame.y = Length::from_pt(400.0));
            let shift = gtk::gdk::ModifierType::SHIFT_MASK;
            for id in [table.id, floating.id, table.id] {
                let (page, x, y) = place(&editor, id);
                let (x, y) = editor.view.to_area(page, x + 9.0, y + 5.0).unwrap();
                assert!(editor.press_object(1, x, y, shift));
                editor.end_object_drag();
                assert_eq!(editor.selected_objects(), [id]);
            }
            editor.select(Selection::cursor(Spot::new(5, 0)));
            editor.insert_chart(desk_model::chart::ChartKind::Column);
            let chart = last();
            assert!(matches!(chart.anchor, Anchor::Paragraph(_)));
            assert_eq!(chart.wrap, Wrap::Automatic);
        });
    }

    #[test]
    fn b124_ac40_an_object_stays_where_it_is_when_all_its_paragraph_goes() {
        crate::with_gtk(|| {
            let editor = editor_with(TEN);
            let shape = shape_at(&editor, 300.0, start(&editor, 4) + 3.0);
            let before = place(&editor, shape);
            editor.select(Selection {
                anchor: Spot::new(4, 0),
                focus: Spot::new(5, 0),
            });
            editor.delete(false, false);
            assert_eq!(editor.document().body().get(4).unwrap().text(), "six");
            assert_eq!(paragraph(&editor, shape), Some(4));
            assert_eq!(place(&editor, shape), before);
        });
    }

    #[test]
    fn b124_ac36_an_object_the_text_goes_around_stands_where_it_is_put() {
        crate::with_gtk(|| {
            let editor = editor_with(TEN);
            for wrap in [Wrap::AboveAndBelow, Wrap::Both] {
                for y in [90.0, 130.0, 200.0, 74.0, 160.0] {
                    editor.select_objects(Vec::new());
                    let shape = shape_at(&editor, 72.0, 300.0);
                    editor.set_object("Text Wrap", |o| o.wrap = wrap);
                    editor.set_object("Move", |o| {
                        o.frame = desk_model::Frame::from_pt(72.0, y, 300.0, 60.0);
                    });
                    let (page, x, top) = place(&editor, shape);
                    assert_eq!((page, x), (0, 72.0));
                    assert!((top - y).abs() < 0.2, "{wrap:?}: {top} for {y}");
                    assert!(paragraph(&editor, shape).is_some());
                    editor.delete_objects();
                }
            }
        });
    }

    #[test]
    fn b257_pages_moved_copied_and_deleted_take_what_stays_on_them() {
        crate::with_gtk(|| {
            let editor = editor_with("one\ntwo\nthree");
            for paragraph in [1, 2] {
                editor.select(Selection::cursor(Spot::new(paragraph, 0)));
                editor.insert_break(crate::editing::BreakKind::Section);
            }
            let sections = || editor.page_sections();
            assert_eq!(sections(), [0, 1, 2]);
            editor.select(Selection::cursor(Spot::new(1, 0)));
            let shape = shape_at(&editor, 300.0, 200.0);
            editor.set_move_with_text(false);
            editor.set_object("Page", |o| o.anchor = Anchor::Page(1));
            assert_eq!(place(&editor, shape), (1, 300.0, 200.0));
            let on = || -> Vec<(usize, f64, f64)> {
                let ids: Vec<NodeId> = editor.document().objects().iter().map(|o| o.id).collect();
                let mut all: Vec<_> = ids.into_iter().map(|id| place(&editor, id)).collect();
                all.sort_by(|a, b| a.partial_cmp(b).unwrap());
                all
            };
            // The page before it is moved after it, and back.
            editor.move_sections(&[0], 2, false);
            assert_eq!(on(), [(0, 300.0, 200.0)]);
            editor.undo();
            assert_eq!(on(), [(1, 300.0, 200.0)]);
            editor.move_sections(&[1], 3, false);
            assert_eq!(on(), [(2, 300.0, 200.0)]);
            editor.undo();
            // Duplicate and Paste copy it with the page.
            editor.duplicate_sections(&[1]);
            assert_eq!(on(), [(1, 300.0, 200.0), (2, 300.0, 200.0)]);
            editor.copy_sections(&[2]);
            editor.paste_sections(0);
            assert_eq!(
                on(),
                [(0, 300.0, 200.0), (2, 300.0, 200.0), (3, 300.0, 200.0)]
            );
            // Deleted with the page, it comes back with it.
            editor.delete_page(2);
            assert_eq!(on(), [(0, 300.0, 200.0), (2, 300.0, 200.0)]);
            editor.undo();
            assert_eq!(on().len(), 3);
        });
    }

    #[test]
    fn w098_b124_ac33_ac38_ac39_placement_keeps_the_place_and_shows_a_pin() {
        crate::with_gtk(|| {
            let editor = editor_with(TEN);
            let y = start(&editor, 3) + 2.0;
            let shape = shape_at(&editor, 200.0, y);
            let at = place(&editor, shape);
            let pins = editor.view.pins();
            assert_eq!(pins.len(), 1);
            let top = start(&editor, 3);
            assert!((pins[0].at.1 - top).abs() < 0.5 && (pins[0].at.0 - 72.0).abs() < 1.0);
            // It is not locked while it moves with the text.
            editor.lock_objects(true);
            assert!(!editor.object_info().unwrap().all_locked);
            let holds = |command: &str| {
                let mut state = crate::commands::State::default();
                editor.selected_object_state(&mut state);
                crate::profile::tests::profile("Pages", crate::ContainerKind::Pages).rules()
                    [command]
                    .holds(&state)
            };
            assert!(!holds("lock"));

            editor.set_move_with_text(false);
            assert_eq!(anchor(&editor, shape), Anchor::Page(0));
            assert_eq!(place(&editor, shape), at);
            assert!(editor.view.pins().is_empty() && holds("lock"));
            // On the page, the text above does not move it.
            editor.select(Selection::cursor(Spot::new(0, 0)));
            editor.replace_selection("Typing", "new\n");
            assert_eq!(place(&editor, shape), at);
            editor.undo();
            // A second time it changes nothing.
            editor.select_objects(vec![shape]);
            let depth = editor.state.borrow().editor.recorded();
            editor.set_move_with_text(false);
            assert_eq!(editor.state.borrow().editor.recorded(), depth);
            editor.set_move_with_text(true);
            assert_eq!(paragraph(&editor, shape), Some(3));
            assert_eq!(place(&editor, shape), at);
            editor.undo();
            assert_eq!(anchor(&editor, shape), Anchor::Page(0));

            // From the line of the text it goes to the page, or floats.
            editor.select_objects(vec![shape]);
            editor.set_objects_inline(true);
            assert_eq!(anchor(&editor, shape), Anchor::InText);
            let shown = place(&editor, shape);
            editor.set_move_with_text(false);
            assert_eq!(anchor(&editor, shape), Anchor::Page(0));
            assert_eq!(place(&editor, shape), shown);
            editor.undo();
            editor.select_objects(vec![shape]);
            editor.set_objects_inline(false);
            assert!(paragraph(&editor, shape).is_some());

            // One on the page and one with the text differ.
            editor.set_move_with_text(false);
            let other = shape_at(&editor, 300.0, y);
            assert_eq!(editor.object_info().unwrap().with_text, Some(true));
            editor.select_objects(vec![shape, other]);
            assert_eq!(editor.object_info().unwrap().with_text, None);
            // Lock takes the one on the page alone.
            editor.lock_objects(true);
            let locked = |id| editor.document().objects().get(id).unwrap().locked;
            assert!(locked(shape) && !locked(other));
        });
    }

    #[test]
    fn b124_ac37_objects_of_several_paragraphs_are_measured_on_the_page() {
        crate::with_gtk(|| {
            let editor = editor_with(TEN);
            let ids = [(100.0, 1), (250.0, 4), (400.0, 7)].map(|(x, p)| {
                let y = start(&editor, p) + 1.0;
                shape_at(&editor, x, y)
            });
            let [a, b, c] = ids;
            assert_eq!(
                ids.map(|id| paragraph(&editor, id)),
                [Some(1), Some(4), Some(7)]
            );
            let top = place(&editor, a).2;
            editor.select_objects(ids.to_vec());
            editor.align_objects(ObjectAlignment::Top);
            assert_eq!(ids.map(|id| place(&editor, id).2), [top; 3]);
            assert_eq!(ids.map(|id| paragraph(&editor, id)), [Some(1); 3]);
            // Once lined up, nothing is left to do or to undo.
            let depth = editor.state.borrow().editor.recorded();
            editor.align_objects(ObjectAlignment::Top);
            assert_eq!(editor.state.borrow().editor.recorded(), depth);
            editor.undo();
            assert_eq!(paragraph(&editor, c), Some(7));
            editor.select_objects(ids.to_vec());
            editor.distribute_objects(Distribution::Vertically);

            // A line joins two of them, and all move with one paragraph.
            let places = [a, c].map(|id| place(&editor, id));
            editor.select_objects(vec![a, c]);
            editor.insert_connection(desk_model::ConnectionKind::Straight);
            let line = editor.selected_objects()[0];
            assert_ne!(line, a);
            assert_eq!([a, c, line].map(|id| paragraph(&editor, id)), [Some(1); 3]);
            assert_eq!([a, c].map(|id| place(&editor, id)), places);
            // The line follows the one that is moved.
            let before = place(&editor, line);
            editor.select_objects(vec![a]);
            editor.set_object("Move", |o| o.frame.y = o.frame.y + Length::from_points(150));
            assert!(place(&editor, line).2 > before.2);
            assert_eq!(anchor(&editor, line), anchor(&editor, a));
            assert_eq!(anchor(&editor, line), anchor(&editor, c));

            // A group is made of objects of two paragraphs.
            let shown = [a, b].map(|id| place(&editor, id));
            editor.select_objects(vec![a, b]);
            editor.group_objects();
            let group = editor.selected_objects()[0];
            assert!(paragraph(&editor, group).is_some());
            assert_eq!([a, b].map(|id| place(&editor, id)), shown);
        });
    }

    #[test]
    fn w148_b124_ac41_tracked_an_object_moved_is_in_one_change() {
        crate::with_gtk(|| {
            let editor = editor_with(TEN);
            editor.set_tracking(desk_model::Tracking::On);
            let y = start(&editor, 2) + 1.0;
            editor.insert_shape(NewShape::Rectangle);
            let shape = editor.selected_objects()[0];
            let moved = || editor.document().objects().get(shape).unwrap().moved;
            assert!(moved().is_none());
            let at = place(&editor, shape);
            editor.set_object("Move", |o| o.frame.y = Length::from_pt(y));
            let first = moved().expect("it moved");
            assert!(matches!(first.anchor, Anchor::Paragraph(_)));
            editor.set_object("Move", |o| o.frame.y = Length::from_pt(at.2));
            assert_eq!(place(&editor, shape), at);
            assert!(moved().is_none());
        });
    }

    #[test]
    fn b124_ac33_ac34_documents_with_no_body_text_have_no_placement() {
        crate::with_gtk(|| {
            for document in [
                Document::new_presentation(),
                Document::new_spreadsheet("Sheet", "Table"),
                Document::new_page_layout(),
            ] {
                let editor = TextEditor::new(&crate::view::DocumentView::new(), document);
                editor.insert_shape(NewShape::Rectangle);
                let shape = editor.selected_objects()[0];
                let before = anchor(&editor, shape);
                assert!(matches!(before, Anchor::Page(0) | Anchor::Sheet(_)));
                editor.set_move_with_text(true);
                assert_eq!(anchor(&editor, shape), before);
                assert!(editor.view.pins().is_empty());
            }
        });
    }

    #[test]
    fn b124_ac34_ac36_a_column_and_another_page_give_their_own_paragraph() {
        crate::with_gtk(|| {
            let editor = editor_with(&vec!["text"; 90].join("\n"));
            let pages = editor.state.borrow().layout.pages.len();
            assert!(pages > 1);
            editor.select(Selection::cursor(Spot::new(0, 0)));
            let shape = shape_at(&editor, 300.0, 200.0);
            // Moved to the second page by a drag, it is there.
            let (page, placed) = {
                let state = editor.state.borrow();
                let (page, placed) = find(&state.layout, shape).unwrap();
                (page, placed.into_owned())
            };
            assert_eq!(page, 0);
            let from = (placed.x + 5.0, placed.y + 5.0);
            let area = |page, x: f32, y: f32| {
                let to = editor.view.to_area(page, f64::from(x), f64::from(y));
                to.unwrap()
            };
            let none = gtk::gdk::ModifierType::empty();
            let ((x, y), (tx, ty)) = (area(0, from.0, from.1), area(1, from.0, from.1));
            assert!(editor.press_object(1, x, y, none));
            editor.drag_objects(tx, ty, none);
            editor.end_object_drag();
            let (page, x, y) = place(&editor, shape);
            assert_eq!(page, 1);
            assert!(
                (x - 300.0).abs() < 8.0 && (y - 200.0).abs() < 8.0,
                "{x} {y}"
            );
            let index = paragraph(&editor, shape).unwrap();
            assert!(start(&editor, index) <= y);
            assert!(y - start(&editor, index) < 30.0);

            // In two columns, the one that the object is in.
            let mut document = Document::new_word_processing();
            document
                .transact("Text", |edit| {
                    let at =
                        desk_model::Position::new(edit.document().body().get(0).unwrap().id(), 0);
                    edit.insert_text(at, &vec!["text"; 90].join("\n"))
                })
                .unwrap();
            let layout = |document: &Document| crate::lay_out(document);
            let mut lines = layout(&document);
            // The second half of the first page beside the first half.
            let page = &mut lines.pages[0].lines;
            let half = page.len() / 2;
            let down = page[half].origin.1 - page[0].origin.1;
            for line in &mut page[half..] {
                line.origin = (line.origin.0 + 250.0, line.origin.1 - down);
            }
            let y = page[half + 3].origin.1 + 2.0;
            let of = |x| paragraph_at(&lines, 0, x, y).unwrap().0;
            assert_eq!(of(400.0), half + 3);
            assert_eq!(of(100.0), 3);
            assert_eq!(of(10.0), half + 3, "left of both, the last above it");
        });
    }
}

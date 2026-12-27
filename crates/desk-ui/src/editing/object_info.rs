// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! What the Arrange and Style tabs of the Inspector show of the selected
//! objects (OBJ-27).

use desk_model::{ConnectionKind, Document, NodeId, Object, ObjectKind, ObjectStyleKind, Shape};

use super::TextEditor;
use super::object_order::orders;
use super::objects::{find, moves_with_text};

/// What the Metrics and Wrap inspectors show of the selected objects.
#[derive(Clone, Debug, PartialEq)]
pub struct ObjectInfo {
    /// The first selected object, as it shows on the page when it is
    /// inside a group, and else as the document has it. A line comes after
    /// the other objects, which have all that a line has and more.
    pub object: Object,
    /// All the selected objects, as they show on the page.
    pub objects: Vec<Object>,
    /// Its frame as placed on its page, in points.
    pub frame: (f64, f64, f64, f64),
    /// How many objects are selected.
    pub count: usize,
    /// Whether they are inside a group.
    pub inside: bool,
    /// Whether every selected object moves with a page, so that they can
    /// be grouped.
    pub same_anchor: bool,
    /// Whether they move with the text: none when some do and some stay on
    /// their page.
    pub with_text: Option<bool>,
    /// The object styles that the selected objects take.
    pub styles: ObjectStylesInfo,
    /// Whether every selected object is locked.
    pub all_locked: bool,
    /// Whether a selected object can be turned and flipped: a table, a
    /// chart, an image gallery and a sound stay upright, as in iWork.
    pub turns: bool,
    /// Whether some of the objects can be turned to an angle.
    pub rotates: bool,
    /// Whether the height of every selected object follows its text.
    pub grows: bool,
    /// Whether they are on pages of vertical text, which turn the text of
    /// their objects too (W071).
    pub on_vertical_pages: bool,
    /// The measures of the selected objects.
    pub measures: Measures,
}

/// What the Metrics group shows of the selected objects, in points and in
/// hundredths of a degree: none where they differ.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Measures {
    pub x: Option<f64>,
    pub y: Option<f64>,
    pub width: Option<f64>,
    pub height: Option<f64>,
    pub rotation: Option<i32>,
    /// Constrain Proportions.
    pub proportions: Option<bool>,
    /// Whether Constrain Proportions can change: not that of a table, nor of
    /// equations and 3D objects alone.
    pub chooses_proportions: bool,
    /// The way that the connection lines among them go, whichever way a
    /// corner turns.
    pub connection: Option<ConnectionKind>,
    /// How far from the objects they join the connection lines keep their
    /// starts and their ends.
    pub offsets: [Option<f64>; 2],
}

impl Measures {
    fn of(objects: &[(&Object, Bounds)]) -> Self {
        /// The value of all, or none when they differ.
        fn same<T: Copy>(
            mut values: impl Iterator<Item = T>,
            eq: impl Fn(T, T) -> bool,
        ) -> Option<T> {
            let first = values.next()?;
            values.all(|v| eq(first, v)).then_some(first)
        }
        // A thousandth of a point is what a length keeps.
        let length = |of: fn(&Bounds) -> f64| {
            same(objects.iter().map(|(_, b)| of(b)), |a, b| {
                (a - b).abs() < 0.001
            })
        };
        let lines = || {
            objects.iter().filter_map(|(o, _)| match &o.kind {
                ObjectKind::Shape(Shape::Connection(line)) => Some(line),
                _ => None,
            })
        };
        let is = |f: fn(&ObjectKind) -> bool| move |(o, _): &(&Object, Bounds)| f(&o.kind);
        Self {
            x: length(|b| b.0),
            y: length(|b| b.1),
            width: length(|b| b.2),
            height: length(|b| b.3),
            rotation: same(objects.iter().map(|(o, _)| o.angle()), |a, b| a == b),
            proportions: same(
                objects.iter().map(|(o, _)| o.keeps_proportions()),
                |a, b| a == b,
            ),
            chooses_proportions: !objects
                .iter()
                .any(is(|k| matches!(k, ObjectKind::Table(_))))
                && !objects.iter().all(is(|k| {
                    matches!(k, ObjectKind::Equation(_) | ObjectKind::Model(_))
                })),
            connection: same(lines().map(|line| line.kind.any_way()), |a, b| a == b),
            offsets: [
                same(lines().map(|line| line.start_offset.to_pt()), |a, b| a == b),
                same(lines().map(|line| line.end_offset.to_pt()), |a, b| a == b),
            ],
        }
    }
}

/// A frame: its left, its top, its width and its height, in points.
pub(super) type Bounds = (f64, f64, f64, f64);

/// The object styles of the kind of the first selected object that has
/// any, as the Inspector shows them (MOD-04).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ObjectStylesInfo {
    /// The styles of the kind, in order.
    pub styles: Vec<desk_model::ObjectStyle>,
    /// The default of the kind.
    pub default: Option<desk_model::StyleId>,
    /// The style that the object took, if it took one.
    pub current: Option<desk_model::StyleId>,
    /// Whether the object no longer looks as its style.
    pub modified: bool,
    /// Whether the selected objects took different styles.
    pub different: bool,
}

/// The first of some objects that object styles apply to, with its kind of
/// styles. A line comes after the others, as its styles are for lines alone.
pub(super) fn styled<'a>(
    document: &'a Document,
    ids: &[NodeId],
) -> Option<(&'a Object, ObjectStyleKind)> {
    ids.iter()
        .filter_map(|id| {
            let object = document.objects().get(*id)?;
            Some((object, ObjectStyleKind::of(&object.kind)?))
        })
        .min_by_key(|(_, kind)| *kind == ObjectStyleKind::Line)
}

impl ObjectStylesInfo {
    fn of(document: &Document, ids: &[NodeId]) -> Self {
        let Some((object, kind)) = styled(document, ids) else {
            return Self::default();
        };
        let styles = document.object_styles();
        let taken = |object| document.object_style_of(object).map(|(s, _)| s.id);
        let different = ids
            .iter()
            .filter_map(|id| document.objects().get(*id))
            .any(|o| ObjectStyleKind::of(&o.kind) == Some(kind) && taken(o) != taken(object));
        let current = document.object_style_of(object).filter(|_| !different);
        Self {
            different,
            styles: styles.of_kind(kind).cloned().collect(),
            default: styles.default_for(kind).map(|s| s.id),
            current: current.map(|(s, _)| s.id),
            modified: current.is_some_and(|(_, same)| !same),
        }
    }
}

impl TextEditor {
    /// What the rules of the commands read of the objects selected
    /// (B-168 AC-9): how many, of which kinds, and whether the order of
    /// the objects lets them pass others, as Arrange does.
    pub fn selected_object_state(&self, into: &mut crate::commands::State) {
        use desk_model::{Anchor, ObjectKind, Shape};
        let state = self.state.borrow();
        let objects = state.editor.document().objects();
        let selected: Vec<_> = state
            .objects
            .iter()
            .filter_map(|&id| objects.get(id))
            .collect();
        into.objects = selected.len();
        into.thread = self.thread_place().is_some();
        into.inside = selected
            .first()
            .is_some_and(|o| objects.holder_of(o.id).is_some());
        if selected.is_empty() {
            return;
        }
        for o in &selected {
            let count = |yes: bool| usize::from(yes);
            into.groups += count(matches!(o.kind, ObjectKind::Group(_)));
            into.locked += count(o.locked);
            into.flippable += count(o.kind.turns());
            into.styled += count(super::copied_looks::has_look(&o.kind));
            into.inline += count(!o.locked && o.anchor == Anchor::InText);
            into.with_text += count(!o.locked && moves_with_text(o));
            into.text_box |= selected.len() == 1 && matches!(o.kind, ObjectKind::TextBox(_));
            into.lines += count(ObjectStyleKind::of(&o.kind) == Some(ObjectStyleKind::Line));
            match &o.kind {
                ObjectKind::Shape(Shape::Connection(_)) => into.connections += count(!o.locked),
                ObjectKind::Shape(shape) if !shape.is_line() => {
                    into.shapes += 1;
                    into.compound += count(matches!(shape, Shape::Compound(p) if p.len() > 1));
                }
                ObjectKind::Image(_) => {
                    into.images += 1;
                    into.masked +=
                        count(o.picture.mask.is_some() || o.picture.mask_shape.is_some());
                    into.cleared +=
                        count(!o.picture.alpha.is_empty() || o.picture.alpha_kept.is_some());
                }
                ObjectKind::Media(media) => {
                    into.media += 1;
                    into.sounds += count(media.is_sound());
                }
                ObjectKind::Table(_) => into.tables += 1,
                ObjectKind::Chart(chart) => {
                    into.charts += 1;
                    let large = chart.cells.is_none() && !desk_model::has_chart_grid(chart);
                    into.large_charts += count(large);
                    into.chart_data += count(!o.locked);
                }
                ObjectKind::Equation(_) => into.equations += 1,
                _ => {}
            }
        }
        // Arrange moves the unlocked objects selected past the others,
        // but those in the text, which have no place in the order.
        // Each page has an order of its own (D-114), and each group.
        let (mut front, mut back) = (true, true);
        let mut passes = |order: Vec<bool>| {
            front &= !order.windows(2).any(|w| w[0] && !w[1]);
            back &= !order.windows(2).any(|w| !w[0] && w[1]);
        };
        if let Some(group) = objects.holder_of(selected[0].id) {
            let chosen = |o: &Object| !o.locked && state.objects.contains(&o.id);
            passes(group.members().iter().map(chosen).collect());
            into.entire = group.members().len() == selected.len();
        }
        for (chosen, page) in orders(&state.layout, &state.objects) {
            let order: Vec<bool> = objects
                .iter()
                .filter(|o| page.contains(&o.id))
                .map(|o| !o.locked && chosen.contains(&o.id))
                .collect();
            passes(order);
        }
        into.front = front;
        into.back = back;
    }

    /// What the inspectors show of the selected objects.
    pub fn object_info(&self) -> Option<ObjectInfo> {
        let objects = self.selected_objects();
        self.info_of(&objects)
    }

    /// The same, or that of the table while the text of a cell is edited: its
    /// tabs stay in the Inspector.
    pub(super) fn shown_info(&self) -> Option<ObjectInfo> {
        match self.shown_cells() {
            Some(cells) if self.types_in_cell() => self.info_of(&[cells.id]),
            _ => self.object_info(),
        }
    }

    fn info_of(&self, objects: &[NodeId]) -> Option<ObjectInfo> {
        let state = self.state.borrow();
        let first = *objects.first()?;
        let document = Self::main_document(&state);
        let shown: Vec<Object> = objects
            .iter()
            .filter_map(|id| document.objects().shown(*id))
            .collect();
        let object = shown
            .iter()
            .find(|o| !matches!(&o.kind, ObjectKind::Shape(shape) if shape.is_line()))
            .or(shown.first())?
            .clone();
        let placed = |object: &Object| {
            find(&state.layout, object.id).map_or(
                (
                    object.frame.x.to_pt(),
                    object.frame.y.to_pt(),
                    object.frame.width.to_pt(),
                    object.frame.height.to_pt(),
                ),
                |(_, p)| {
                    (
                        f64::from(p.x),
                        f64::from(p.y),
                        f64::from(p.width),
                        f64::from(p.height),
                    )
                },
            )
        };
        let frame = placed(&object);
        // X and Y are those of the box that holds the object as turned.
        let selected: Vec<(&Object, Bounds)> = shown
            .iter()
            .map(|o| {
                let (x, y, w, h) = placed(o);
                let (bx, by, _, _) = desk_model::bounding_box((x, y, w, h), o.rotation);
                (o, (bx, by, w, h))
            })
            .collect();
        let styles = ObjectStylesInfo::of(document, objects);
        let mut measures = Measures::of(&selected);
        // A mask changes with no proportions, as in Pages 16.0 (D-162).
        if state.mask_edit.as_ref().is_some_and(|edit| !edit.picture) {
            measures.proportions = Some(false);
            measures.chooses_proportions = false;
        }
        // Nor does a box whose height follows its text.
        let grows = selected.iter().all(|(o, _)| document.grows(o));
        if grows {
            measures.proportions = Some(false);
            measures.chooses_proportions = false;
        }
        Some(ObjectInfo {
            frame,
            count: objects.len(),
            inside: document.objects().holder_of(first).is_some(),
            same_anchor: selected.windows(2).all(|w| w[0].0.anchor == w[1].0.anchor),
            with_text: selected
                .windows(2)
                .all(|w| moves_with_text(w[0].0) == moves_with_text(w[1].0))
                .then(|| moves_with_text(&object)),
            all_locked: selected.iter().all(|(o, _)| o.locked),
            turns: selected.iter().any(|(o, _)| o.kind.turns()),
            rotates: selected.iter().any(|(o, _)| o.kind.rotates()),
            grows,
            on_vertical_pages: document.page_setup().turns_text(),
            measures,
            styles,
            object,
            objects: shown,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::super::object_inserts::NewShape;
    use desk_model::Length;

    use super::*;

    /// T171.
    #[test]
    fn b124_t171_the_measures_are_those_that_all_the_objects_share() {
        crate::with_gtk(|| {
            let editor = TextEditor::new(
                &crate::view::DocumentView::new(),
                desk_model::Document::new_word_processing(),
            );
            editor.insert_shape(NewShape::Star);
            let star = editor.selected_objects()[0];
            editor.insert_shape(NewShape::Ellipse);
            let both = vec![star, editor.selected_objects()[0]];
            editor.set_object("Size", |o| {
                o.frame.width = Length::from_points(200);
                o.keep_proportions = true;
            });
            editor.select_objects(both.clone());
            let info = editor.object_info().unwrap();
            let measures = info.measures;
            assert!(measures.height.is_some() && measures.width.is_none());
            assert_eq!(measures.rotation, Some(0));
            assert_eq!(measures.proportions, None);
            assert!(measures.chooses_proportions && info.turns && !info.all_locked);
            // One locked object is not all of them.
            editor.select_objects(vec![star]);
            editor.set_move_with_text(false);
            editor.lock_objects(true);
            assert!(editor.object_info().unwrap().all_locked);
            editor.select_objects(both);
            assert!(!editor.object_info().unwrap().all_locked);
            // A table has no proportions to keep, and stays upright.
            editor.insert_table();
            let table = editor.document().objects().iter().last().unwrap().id;
            editor.select_objects(vec![table]);
            let info = editor.object_info().unwrap();
            assert!(!info.measures.chooses_proportions && !info.turns);
        });
    }
}

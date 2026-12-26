// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The text boxes of a sheet and of a slide, as tall as their text (T132,
//! D-178).

use std::collections::BTreeMap;

use desk_layout::{DocumentLayout, PlacedObject};
use desk_model::{Editor, Frame, Length, NodeId, Object};

/// The height that the text of each box that grows takes, or the width for
/// vertical text, with the one that the box has.
pub(super) type Heights = BTreeMap<NodeId, (f32, f32)>;

/// The heights of the boxes that grow with their text on the pages of a
/// layout, those in groups too.
pub(super) fn heights(layout: &DocumentLayout) -> Heights {
    fn add(placed: &PlacedObject, heights: &mut Heights) {
        if let Some(text) = placed.depth_of_text() {
            heights.insert(placed.object.id, (text, placed.depth()));
        }
        for child in &placed.children {
            add(child, heights);
        }
    }
    let mut heights = Heights::new();
    for placed in layout.pages.iter().flat_map(|p| &p.objects) {
        add(placed, &mut heights);
    }
    heights
}

/// Gives the boxes that the last action changed the height of their text,
/// as part of that action, and says whether one changed. `before` has the
/// heights from before the action: a box whose text takes what it took
/// keeps its height, which in a file of another program may be another.
/// Undo and Redo bring the heights back by themselves.
pub(super) fn grow(editor: &mut Editor, before: &Heights, layout: &DocumentLayout) -> bool {
    let Some(name) = editor.joinable_name().map(str::to_owned) else {
        return false;
    };
    let grown: Vec<(NodeId, f32)> = heights(layout)
        .into_iter()
        .filter(|(id, now)| {
            let as_before = before
                .get(id)
                .is_some_and(|old| near(old.0, now.0) && near(old.1, now.1));
            !as_before && !near(now.0, now.1)
        })
        .map(|(id, (height, _))| (id, height))
        .collect();
    if grown.is_empty() {
        return false;
    }
    let result = editor.edit_continuing(name, |edit| {
        for (id, height) in grown {
            // Read again for each: another of its group may have moved it.
            if let Some(mut object) = edit.document().objects().shown(id) {
                // A new box stays in the middle of where it was put.
                let new = !before.contains_key(&id);
                object.frame = with_depth(&object, f64::from(height), new);
                edit.replace_shown(object)?;
            }
        }
        Ok(())
    });
    if let Err(error) = result {
        gtk::glib::g_warning!("desk", "cannot grow a text box: {error}");
        return false;
    }
    true
}

/// Whether two heights are the same, apart from how they are rounded.
fn near(a: f32, b: f32) -> bool {
    (a - b).abs() < 0.01
}

/// The frame of an object with another height, or another width for vertical
/// text: the corner where its text starts, the top left or the top right,
/// stays where it is on the page, as the object is turned, or its middle
/// does.
fn with_depth(object: &Object, depth: f64, from_middle: bool) -> Frame {
    let (mut width, mut height) = (object.frame.width.to_pt(), object.frame.height.to_pt());
    let vertical = object.text_box().is_some_and(|text| text.top_to_bottom);
    if vertical {
        width = depth;
    } else {
        height = depth;
    }
    let corner = match (from_middle, vertical) {
        (true, _) => (0.0, 0.0),
        (false, true) => (1.0, -1.0),
        (false, false) => (-1.0, -1.0),
    };
    resized(object, width, height, corner)
}

/// The frame of an object with another size. The point of it that stays
/// where it is on the page, as the object is turned, goes from -1 at the
/// left and the top to 1 at the right and the bottom.
pub(super) fn resized(object: &Object, width: f64, height: f64, stays: (f64, f64)) -> Frame {
    let mut frame = object.frame;
    let (dx, dy) = (
        (width - frame.width.to_pt()) / 2.0,
        (height - frame.height.to_pt()) / 2.0,
    );
    // The middle moves from the point that stays.
    let (across, down) = (-stays.0 * dx, -stays.1 * dy);
    let (sin, cos) = (f64::from(object.rotation) / 100.0).to_radians().sin_cos();
    frame.x = frame.x + Length::from_pt(across * cos + down * sin - dx);
    frame.y = frame.y + Length::from_pt(down * cos - across * sin - dy);
    frame.width = Length::from_pt(width);
    frame.height = Length::from_pt(height);
    frame
}

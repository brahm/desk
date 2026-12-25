// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The text boxes of a sheet and of a slide, as tall as their text and, until
//! their width is set, as wide (T132, D-178, D-208).

use std::collections::BTreeMap;

use desk_layout::{DocumentLayout, PlacedObject};
use desk_model::{Alignment, Document, Editor, Frame, Length, NodeId, Object, Story};

/// How the text of a box that grows fits it.
#[derive(Clone, Copy, Debug)]
pub(super) struct Fit {
    /// The height that the text takes in the width of the box and the height
    /// that the box has, or the widths for vertical text.
    depth: (f32, f32),
    /// The size of the text of a box as wide as it, and the width that the
    /// box has.
    wide: Option<((f32, f32), f32)>,
}

/// The fit of each box that grows.
pub(super) type Fits = BTreeMap<NodeId, Fit>;

/// The fits of the boxes that grow with their text on the pages of a layout,
/// those in groups too.
pub(super) fn fits(layout: &DocumentLayout) -> Fits {
    fn add(placed: &PlacedObject, fits: &mut Fits) {
        if let Some(depth) = placed.depth_of_text() {
            let fit = Fit {
                depth: (depth, placed.depth()),
                wide: placed.size_of_text().map(|size| (size, placed.width)),
            };
            fits.insert(placed.object.id, fit);
        }
        for child in &placed.children {
            add(child, fits);
        }
    }
    let mut fits = Fits::new();
    for placed in layout.pages.iter().flat_map(|p| &p.objects) {
        add(placed, &mut fits);
    }
    fits
}

/// Gives the boxes that the last action changed the size of their text, as
/// part of that action, and says whether one changed. `before` has the fits
/// from before the action: a box whose text takes what it took keeps its
/// size, which in a file of another program may be another. A box whose
/// width the action itself changed follows its text no more. Undo and Redo
/// bring the sizes back by themselves.
pub(super) fn grow(editor: &mut Editor, before: &Fits, layout: &DocumentLayout) -> bool {
    let Some(name) = editor.joinable_name().map(str::to_owned) else {
        return false;
    };
    let both = |a: (f32, f32), b: (f32, f32)| near(a.0, b.0) && near(a.1, b.1);
    let changes: Vec<(NodeId, Option<f32>, f32)> = fits(layout)
        .into_iter()
        .filter_map(|(id, now)| {
            let old = before.get(&id);
            let was = old.and_then(|old| old.wide);
            // The action set the width.
            if let (Some((_, was)), Some((_, is))) = (was, now.wide)
                && !near(was, is)
            {
                return Some((id, None, now.depth.0));
            }
            let as_before = old.is_some_and(|old| {
                let wide = was.zip(now.wide);
                both(old.depth, now.depth) && wide.is_none_or(|(a, b)| both(a.0, b.0))
            });
            let (width, depth) = match now.wide {
                Some((text, _)) => (Some(text.0), text.1),
                None => (None, now.depth.0),
            };
            let fits =
                near(depth, now.depth.1) && now.wide.is_none_or(|(text, is)| near(text.0, is));
            (!as_before && !fits).then_some((id, width, depth))
        })
        .collect();
    if changes.is_empty() {
        return false;
    }
    let result = editor.edit_continuing(name, |edit| {
        for (id, width, depth) in changes {
            // Read again for each: another of its group may have moved it.
            let Some(mut object) = edit.document().objects().shown(id) else {
                continue;
            };
            // A new box stays in the middle of where it was put.
            let stays = if before.contains_key(&id) {
                stays(edit.document(), &object, width.is_some())
            } else {
                (0.0, 0.0)
            };
            object.frame = with_size(&object, width, depth, stays);
            if let Some(text) = object.text_box_mut() {
                text.widens &= width.is_some();
            }
            edit.replace_shown(object)?;
        }
        Ok(())
    });
    if let Err(error) = result {
        gtk::glib::g_warning!("desk", "cannot grow a text box: {error}");
        return false;
    }
    true
}

/// Whether two sizes are the same, apart from how they are rounded.
fn near(a: f32, b: f32) -> bool {
    (a - b).abs() < 0.01
}

/// The point of a box that stays where it is when its text takes another
/// size, as [`resized`] has it. Down, it is the top on a sheet and the middle
/// on a slide, as in Numbers and Keynote 16.0. Across, for a box as wide as
/// its text, it is the side that its first paragraph is aligned to. Vertical
/// text keeps the top right corner, where it starts.
fn stays(document: &Document, object: &Object, widens: bool) -> (f64, f64) {
    if object.text_box().is_some_and(|text| text.top_to_bottom) {
        return (1.0, -1.0);
    }
    let story = document.story_paragraphs(Story::TextBox(object.id));
    let format = (story.first()).map(|first| {
        let styles = document.styles();
        styles.resolve_paragraph(first.style(), first.attrs())
    });
    let across = match format.map(|format| format.alignment) {
        Some(Alignment::Center) if widens => 0.0,
        Some(Alignment::Right) if widens => 1.0,
        _ => -1.0,
    };
    let down = if document.is_presentation() {
        0.0
    } else {
        -1.0
    };
    (across, down)
}

/// The frame of a box with the size of its text: another width, when there is
/// one, and another height, or for vertical text another width alone.
fn with_size(object: &Object, width: Option<f32>, depth: f32, stays: (f64, f64)) -> Frame {
    let (depth, frame) = (f64::from(depth), object.frame);
    let (w, h) = if object.text_box().is_some_and(|text| text.top_to_bottom) {
        (depth, frame.height.to_pt())
    } else {
        (width.map_or(frame.width.to_pt(), f64::from), depth)
    };
    resized(object, w, h, stays)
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

// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Objects pasted in cells (T082, T082-objects-in-cells): in Desk Tables and
//! Desk Slides they fill the cell as a picture, and what has text leaves
//! its text alone.

use desk_layout::PlacedObject;
use desk_model::table::Area;
use desk_model::{
    Anchor, Document, Editor, Fill, Frame, GraphicStyle, ImageFill, Object, ObjectKind, Picture,
    PictureSettings,
};
use gtk::cairo;
use gtk::prelude::WidgetExt;

use super::TextEditor;
use super::copies::CopiedObjects;
use super::object_inserts::picture_size;

/// The pixels of the longer side of a picture made of objects: no fewer than
/// the first, for a small object in a large cell, nor more than the second.
const PIXELS: (f64, f64) = (1024.0, 4096.0);
/// The most pixels for a point.
const MOST_SCALE: f64 = 8.0;
/// Room around the objects for what they draw out of their frames, such as a
/// shadow, in points.
const AROUND: f64 = 100.0;

/// The text of the objects that have some, one under the other.
pub(super) fn text_of(objects: &[Object]) -> Option<String> {
    let texts: Vec<String> = objects
        .iter()
        .map(|object| {
            let lines: Vec<_> = object.paragraphs().map(|p| p.text()).collect();
            lines.join("\n")
        })
        .filter(|text| !text.trim().is_empty())
        .collect();
    (!texts.is_empty()).then(|| texts.join("\n"))
}

/// The picture of the objects copied: that of an image which has no look of
/// its own, and the drawing of anything else.
fn picture_of(copied: &CopiedObjects) -> Option<Picture> {
    if let [object] = &copied.objects[..]
        && let ObjectKind::Image(picture) = &object.kind
        && object.rotation == 0
        && !object.flip_horizontal
        && !object.flip_vertical
        && object.style == GraphicStyle::default()
        && object.captions.is_none()
        && (PictureSettings {
            description: None,
            ..object.picture.clone()
        }) == PictureSettings::default()
    {
        return Some(picture.clone());
    }
    let mut editor = Editor::new(Document::new_page_layout());
    let placed: Vec<Object> = copied
        .objects
        .iter()
        .map(|object| Object {
            anchor: Anchor::Page(0),
            ..object.clone()
        })
        .chain(copied.nested.iter().cloned())
        .collect();
    let ids = editor
        .edit("Paste", |edit| {
            let objects = edit.adopt_object_styles(&copied.document, &placed)?;
            edit.add_copies(&objects)
        })
        .ok()?;
    let layout = crate::lay_out(editor.document());
    let drawn: Vec<&PlacedObject> = (layout.pages.iter())
        .flat_map(|page| &page.objects)
        .filter(|placed| ids.contains(&placed.object.id))
        .collect();
    drawing(&drawn)
}

/// The drawing of some objects as a picture, as large as the frames and what
/// is drawn out of them.
fn drawing(objects: &[&PlacedObject]) -> Option<Picture> {
    let frames = objects.iter().map(|placed| placed.bounds_with_captions());
    let (left, top, right, bottom) =
        frames.reduce(|a, b| (a.0.min(b.0), a.1.min(b.1), a.2.max(b.2), a.3.max(b.3)))?;
    let (left, top) = (f64::from(left), f64::from(top));
    let (width, height) = (f64::from(right) - left, f64::from(bottom) - top);
    let longest = width.max(height).max(1.0);
    let scale = (PIXELS.0 / longest).clamp(2.0, MOST_SCALE);
    let scale = scale.min(PIXELS.1 / (longest + 2.0 * AROUND));
    let pixels = |points: f64| ((points + 2.0 * AROUND) * scale).ceil() as i32;
    let mut surface =
        cairo::ImageSurface::create(cairo::Format::ARgb32, pixels(width), pixels(height)).ok()?;
    {
        let cr = cairo::Context::new(&surface).ok()?;
        cr.scale(scale, scale);
        cr.translate(AROUND - left, AROUND - top);
        let mut painter = desk_render::Painter::new().ok()?;
        for placed in objects {
            cr.save().ok()?;
            cr.translate(f64::from(placed.x), f64::from(placed.y));
            let list = desk_render::DisplayList::of_object(placed);
            painter.paint(&cr, &list).ok()?;
            cr.restore().ok()?;
        }
    }
    let frame = [
        (AROUND * scale).floor(),
        (AROUND * scale).floor(),
        ((AROUND + width) * scale).ceil(),
        ((AROUND + height) * scale).ceil(),
    ]
    .map(|side| side as usize);
    let [x0, y0, x1, y1] = inked(&mut surface, frame)?;
    let (width, height) = ((x1 - x0).max(1) as i32, (y1 - y0).max(1) as i32);
    let cut = cairo::ImageSurface::create(cairo::Format::ARgb32, width, height).ok()?;
    {
        let cr = cairo::Context::new(&cut).ok()?;
        cr.set_source_surface(&surface, -(x0 as f64), -(y0 as f64))
            .ok()?;
        cr.paint().ok()?;
    }
    let mut png = Vec::new();
    cut.write_to_png(&mut png).ok()?;
    Picture::from_png(png)
}

/// The box of the pixels drawn on a surface, and of `frame`: left, top, right
/// and bottom.
fn inked(surface: &mut cairo::ImageSurface, frame: [usize; 4]) -> Option<[usize; 4]> {
    let stride = usize::try_from(surface.stride()).ok()?;
    surface.flush();
    let data = surface.data().ok()?;
    let [mut x0, mut y0, mut x1, mut y1] = frame;
    for (y, line) in data.chunks(stride).enumerate() {
        // A pixel nobody drew is four zeros.
        let drawn = |pixel: &[u8]| pixel.iter().any(|&byte| byte != 0);
        let Some(first) = line.chunks(4).position(drawn) else {
            continue;
        };
        let last = line.chunks(4).rposition(drawn).unwrap_or(first);
        (x0, x1) = (x0.min(first), x1.max(last + 1));
        (y0, y1) = (y0.min(y), y1.max(y + 1));
    }
    Some([x0, y0, x1, y1])
}

impl TextEditor {
    /// Whether a cell takes an object in the lines of its text, as in Pages,
    /// and not as a picture that fills it, as in Numbers and Keynote.
    pub(super) fn cells_hold_objects(&self) -> bool {
        let document = self.document();
        !document.is_spreadsheet() && !document.is_presentation()
    }

    /// Pastes objects in the selected cells, or in the one whose text is
    /// edited. False when nothing of them goes in a cell.
    pub(super) fn put_in_cells(&self, copied: &CopiedObjects) -> bool {
        let table = |object: &Object| matches!(object.kind, ObjectKind::Table(_));
        if copied.objects.is_empty() || copied.objects.iter().any(table) {
            return false;
        }
        let typing = self.types_in_cell();
        let holds = self.cells_hold_objects();
        // In Pages an object keeps its text only where the cursor is.
        if !(holds && typing)
            && let Some(text) = text_of(&copied.objects)
        {
            if typing || self.edit_emptied_cell() {
                self.replace_selection("Paste", &text);
            }
            return true;
        }
        if holds {
            if !self.put_objects_in_cell(copied) {
                self.view.area().error_bell();
            }
            return true;
        }
        let Some(picture) = picture_of(copied) else {
            return false;
        };
        self.fill_cells_with(picture);
        true
    }

    /// Pastes a picture of another program in the selected cells.
    pub(super) fn paste_picture_in_cells(&self, picture: Picture) {
        if !self.cells_hold_objects() {
            self.fill_cells_with(picture);
            return;
        }
        let setup = self.state.borrow().layout.setup;
        let room = (setup.body_width().to_pt(), setup.body_height().to_pt());
        let (width, height) = picture_size(&picture, room);
        let mut document = self.document();
        let mut image = Object::new(
            document.new_id(),
            ObjectKind::Image(picture),
            Frame::from_pt(0.0, 0.0, width, height),
        );
        document.give_default_style(&mut image);
        self.put_objects_in_cell(&CopiedObjects {
            page: 0,
            objects: vec![image],
            moving: Vec::new(),
            nested: Vec::new(),
            document,
            from: std::rc::Weak::new(),
        });
    }

    /// Fills the selected cells with a picture, all of it in sight.
    fn fill_cells_with(&self, picture: Picture) {
        let areas = self.areas_to_change();
        self.change_table("Paste", |table, _| {
            for (row, col) in areas.iter().flat_map(Area::cells) {
                let fill = Fill::Image {
                    picture: picture.clone(),
                    mode: ImageFill::ScaleToFit,
                    tint: None,
                };
                table.set_cell_fill(row, col, Some(fill));
            }
        });
    }
}

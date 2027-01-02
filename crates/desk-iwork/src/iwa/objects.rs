// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: MPL-2.0

//! The objects of a document of the current Pages: those placed on the
//! pages, in the page group of the document (field 3: each page, field 1,
//! by its number from 0, field 1, with its objects, field 4), and those in
//! the line of the text, at the attachments of the text (type 2003: the
//! object, field 1).
//!
//! An object is placed by its geometry (field 1 of its placement): the
//! position (1) and size (2) as pairs of floats, the flags (3), of which
//! 4 turns it over left to right, and the angle in degrees (4). Pictures
//! (type 3005) name their file by its identifier in the list of the
//! files of the package (object 2, field 4: the identifier, 1, and the
//! name in `Data`, 4, or else 3); shapes (type 2011) have their outline
//! and their text; groups (type 3008) hold other objects, placed from
//! their top left corner. The field numbers are those that the import
//! filter of LibreOffice reads (D-011).

use std::collections::HashMap;

use super::text::Reader;
use crate::drawables::{Drawable, DrawableKind, Geometry, Place, ShapePath};
use crate::iwa::archive::Archive;
use crate::iwa::proto::{Message, Wire};
use crate::sf::Properties;

/// The types of the objects.
pub mod object {
    /// An object in the line of the text.
    pub const ATTACHMENT: u32 = 2003;
    /// A shape, or a text box.
    pub const SHAPE: u32 = 2011;
    /// A picture.
    pub const IMAGE: u32 = 3005;
    /// The mask of a picture.
    pub const MASK: u32 = 3006;
    /// A group of objects.
    pub const GROUP: u32 = 3008;
    /// A table.
    pub const TABLE: u32 = 6000;
}

/// How deep groups are read inside groups.
const MAX_GROUPS: usize = 8;

/// How many objects a document may have, counting each time a group
/// names one.
pub(super) const MAX_OBJECTS: usize = 100_000;

/// How deep the texts of objects are read inside the texts of objects.
const MAX_OBJECT_TEXTS: usize = 2;

/// The files of the package, by their identifier: the paths in it where
/// each may be, the first that the package has.
pub fn data_files(archive: &Archive, exists: &dyn Fn(&str) -> bool) -> HashMap<u64, String> {
    let mut files = HashMap::new();
    let Some((_, metadata)) = archive.get(2) else {
        return files;
    };
    for file in metadata.messages(4) {
        let Some(id) = file.uint(1) else { continue };
        let paths: Vec<String> = [4, 3]
            .into_iter()
            .filter_map(|n| file.string(n))
            .filter(|name| safe_name(name))
            .map(|name| format!("Data/{name}"))
            .collect();
        if let Some(path) = paths.iter().find(|p| exists(p)).or(paths.first()) {
            files.insert(id, path.clone());
        }
    }
    files
}

/// Whether the name of a file stays in the folder `Data`.
fn safe_name(name: &str) -> bool {
    !name.is_empty()
        && !name.starts_with('/')
        && !name.contains('\\')
        && name.split('/').all(|part| !part.is_empty() && part != "..")
}

/// A pair of floats (fields 1 and 2), as a position or a size.
fn pair(message: Option<Message<'_>>) -> Option<(f64, f64)> {
    let message = message?;
    let get = |n| {
        message
            .float(n)
            .map(f64::from)
            .filter(|v| v.is_finite())
            .unwrap_or(0.0)
    };
    Some((get(1), get(2)))
}

/// The geometry of an object, from its placement.
fn geometry(placement: Option<Message<'_>>) -> Geometry {
    let Some(g) = placement.and_then(|p| p.message(1)) else {
        return Geometry::default();
    };
    let size = pair(g.message(2)).unwrap_or_default();
    let size = (size.0.max(0.0), size.1.max(0.0));
    Geometry {
        natural: size,
        size,
        position: pair(g.message(1)).unwrap_or_default(),
        angle: g
            .float(4)
            .map(f64::from)
            .filter(|a| a.is_finite())
            .unwrap_or(0.0),
        flip_horizontal: g.uint(3).is_some_and(|f| f & 4 != 0),
        flip_vertical: false,
    }
}

/// The outline of a shape (field 3 of the shape): a point path (3), a
/// scalar path (4), a Bézier path (5), a callout (6, with the point of its
/// tail in 2, half the width of the tail in 3 and its corners in 4) or an
/// editable path (8).
fn path(path: Option<Message<'_>>) -> ShapePath {
    let Some(path) = path else {
        return ShapePath::Scalar {
            kind: 0,
            scalar: 0.0,
        };
    };
    let float = |m: Message<'_>, n| m.float(n).map(f64::from).filter(|v| v.is_finite());
    if let Some(point) = path.message(3) {
        let kind = match point.uint(1) {
            Some(100) => "star",
            Some(10) => "double",
            _ => "arrow",
        };
        return ShapePath::Point {
            kind: kind.into(),
            point: pair(point.message(2)).unwrap_or_default(),
        };
    }
    if let Some(scalar) = path.message(4) {
        return ShapePath::Scalar {
            kind: u32::try_from(scalar.uint(1).unwrap_or(0)).unwrap_or(0),
            scalar: float(scalar, 2).unwrap_or(0.0),
        };
    }
    if let Some(bezier) = path.message(5).and_then(|b| b.message(3)) {
        return bezier_path(bezier).map_or(ShapePath::Other("bezier".into()), ShapePath::Bezier);
    }
    if let Some(callout) = path.message(6) {
        return ShapePath::Callout {
            radius: float(callout, 4).unwrap_or(0.0),
            tip: pair(callout.message(2)).unwrap_or_default(),
            tail: float(callout, 3).unwrap_or(0.0),
        };
    }
    if let Some(points) = path.message(8).and_then(|e| e.message(1)) {
        return editable_path(points).map_or(ShapePath::Other("bezier".into()), ShapePath::Bezier);
    }
    ShapePath::Other(String::new())
}

/// The names that the files of the package had, by their paths in it: field 3
/// of each, beside the name that the package gives it.
pub(super) fn file_names(
    archive: &Archive,
    files: &HashMap<u64, String>,
) -> HashMap<String, String> {
    let metadata = archive.get(2).map(|(_, metadata)| metadata);
    let files = metadata
        .into_iter()
        .flat_map(|m| m.messages(4))
        .filter_map(|file| {
            let path = files.get(&file.uint(1)?)?;
            Some((path.clone(), file.string(3)?.to_owned()))
        });
    files.collect()
}

/// The points of an element of a path (field 2), each a pair.
fn points(element: Message<'_>) -> Vec<(f64, f64)> {
    element.messages(2).filter_map(|p| pair(Some(p))).collect()
}

/// A Bézier path (its elements, field 1: of type 1 a move, 2 a line, 4
/// a curve and 5 the close), in the words of the paths of Pages '09.
fn bezier_path(path: Message<'_>) -> Option<String> {
    let mut out = Vec::new();
    for element in path.messages(1) {
        let at = points(element);
        match (element.uint(1), at.as_slice()) {
            (Some(1), [p, ..]) => out.push(format!("M {} {}", p.0, p.1)),
            (Some(2), [p, ..]) if !out.is_empty() => out.push(format!("L {} {}", p.0, p.1)),
            (Some(4), [a, b, c, ..]) if !out.is_empty() => {
                out.push(format!("C {} {} {} {} {} {}", a.0, a.1, b.0, b.1, c.0, c.1))
            }
            (Some(5), _) if !out.is_empty() => out.push("Z".into()),
            _ => {}
        }
    }
    (!out.is_empty()).then(|| out.join(" "))
}

/// An editable path: its points (field 1), each with the control point
/// before it (1), itself (2) and the control point after it (3), and
/// whether it is closed (2).
fn editable_path(points: Message<'_>) -> Option<String> {
    let nodes: Vec<[(f64, f64); 3]> = points
        .messages(1)
        .filter_map(|p| {
            let at = pair(p.message(2))?;
            Some([
                pair(p.message(1)).unwrap_or(at),
                at,
                pair(p.message(3)).unwrap_or(at),
            ])
        })
        .collect();
    let [first, ..] = nodes.as_slice() else {
        return None;
    };
    if nodes.len() < 2 {
        return None;
    }
    let closed = points.bool(2).unwrap_or(false);
    let mut out = vec![format!("M {} {}", first[1].0, first[1].1)];
    let pairs = nodes
        .iter()
        .zip(nodes.iter().skip(1).chain(closed.then_some(first)));
    for (from, to) in pairs {
        if from[1] == from[2] && to[0] == to[1] {
            out.push(format!("L {} {}", to[1].0, to[1].1));
        } else {
            out.push(format!(
                "C {} {} {} {} {} {}",
                from[2].0, from[2].1, to[0].0, to[0].1, to[1].0, to[1].1
            ));
        }
    }
    if closed {
        out.push("Z".into());
    }
    Some(out.join(" "))
}

impl Reader<'_> {
    /// The objects placed on the pages, from the page group.
    pub(super) fn placed(&mut self, group: Message<'_>) -> Vec<Drawable> {
        let mut drawables = Vec::new();
        for page in group.messages(1) {
            let number = page
                .uint(1)
                .and_then(|n| u32::try_from(n).ok())
                .unwrap_or(0);
            for object in page.messages(4) {
                let drawable = object
                    .reference(1)
                    .and_then(|id| self.drawable(id, &Place::Page(number), &[]));
                match drawable {
                    Some(mut drawable) if !left_out(&drawable) => {
                        drawable.order = i32::try_from(drawables.len()).unwrap_or(i32::MAX);
                        drawables.push(drawable);
                    }
                    // The objects of a group were counted each.
                    Some(Drawable {
                        kind: DrawableKind::Group(_),
                        ..
                    }) => {}
                    _ => self.skip("drawables"),
                }
            }
        }
        drawables
    }

    /// The object of an attachment in the text, kept by the identifier
    /// of the attachment.
    pub(super) fn attached(&mut self, attachment: Message<'_>, id: u64) -> Option<String> {
        let drawable = self.drawable(attachment.reference(1)?, &Place::Page(0), &[])?;
        if left_out(&drawable) {
            return None;
        }
        let ident = super::text::style_ident(id);
        self.attachments.push((ident.clone(), drawable));
        Some(ident)
    }

    /// The text of an object, read as text of its own wherever the
    /// object is: in the body, a header or a note.
    pub(super) fn object_text(&mut self, id: u64) -> Vec<crate::text::Paragraph> {
        if self.in_object >= MAX_OBJECT_TEXTS {
            self.skip("drawables");
            return Vec::new();
        }
        let depth = self.depth;
        self.depth = depth.min(super::text::MAX_DEPTH - 1);
        self.in_object += 1;
        let text = self.text(id);
        self.in_object -= 1;
        self.depth = depth;
        text
    }

    /// An object, by its identifier, in the groups `within`: a group in
    /// itself is left out.
    fn drawable(&mut self, id: u64, place: &Place, within: &[u64]) -> Option<Drawable> {
        if within.contains(&id) || self.budget == 0 {
            return None;
        }
        self.budget -= 1;
        let (kind_of, message) = self.archive.get(id)?;
        let (geometry, kind) = match kind_of {
            object::IMAGE => {
                let mut geometry = geometry(message.message(1));
                if let Some(size) = pair(message.message(9)).or_else(|| pair(message.message(4)))
                    && size.0 > 0.0
                    && size.1 > 0.0
                {
                    geometry.natural = size;
                }
                let path = [15, 13, 11, 12]
                    .into_iter()
                    .filter_map(|n| message.reference(n))
                    .find_map(|data| self.files.get(&data).cloned());
                let Some(path) = path else {
                    return Some(other(geometry, place, "media"));
                };
                // The part of the picture that shows, placed as the
                // picture is.
                let mask = message
                    .reference(5)
                    .and_then(|m| self.archive.get_of(m, object::MASK))
                    .map(|m| {
                        let mut mask = self::geometry(m.message(1));
                        mask.position.0 += geometry.position.0;
                        mask.position.1 += geometry.position.1;
                        mask
                    });
                (
                    geometry,
                    DrawableKind::Image {
                        path,
                        mask,
                        mask_path: None,
                        adjust: Vec::new(),
                        traced: None,
                        alpha_mask: None,
                    },
                )
            }
            object::SHAPE => {
                let shape = message.message(1);
                let geometry = geometry(shape.and_then(|s| s.message(1)));
                let text = message
                    .reference(2)
                    .map(|t| self.object_text(t))
                    .unwrap_or_default();
                let text_box = !text.is_empty()
                    && shape.and_then(|s| s.message(3)).is_none_or(|p| {
                        matches!(
                            path(Some(p)),
                            ShapePath::Scalar {
                                kind: 0,
                                scalar: 0.0
                            }
                        )
                    });
                (
                    geometry,
                    DrawableKind::Shape {
                        path: path(shape.and_then(|s| s.message(3))),
                        text_box,
                        text,
                        next: None,
                    },
                )
            }
            object::GROUP if within.len() < MAX_GROUPS => {
                let geometry = geometry(message.message(1));
                let mut children = Vec::new();
                let within = [within, &[id]].concat();
                for child in message.messages(2).filter_map(|r| r.uint(1)) {
                    match self.drawable(child, place, &within) {
                        Some(child) if !left_out(&child) => children.push(child),
                        _ => self.skip("drawables"),
                    }
                }
                (geometry, DrawableKind::Group(children))
            }
            object::TABLE => (
                geometry(message.message(1)),
                match self.table(message) {
                    Some(table) => DrawableKind::Table(Box::new(table)),
                    None => DrawableKind::Other("tabular-info".into()),
                },
            ),
            // A group too deep, and the kinds that are not objects of
            // their own, are left out.
            object::GROUP | object::MASK | object::ATTACHMENT => return None,
            // An object of a kind the reader does not know that keeps a
            // USDZ file is a 3D object, placed as every object is.
            _ => {
                let placement = message.message(1).filter(|m| m.message(1).is_some())?;
                let path = self.usdz(message)?;
                // How it is turned (200 → 3): radians about its Y axis
                // (1), its X axis (2) and its Z axis (3), as Pages 15.4
                // saves them (B-093).
                let turn = message.message(200).and_then(|m| m.message(3));
                let degrees = |n| {
                    turn.and_then(|t| t.float(n))
                        .map_or(0.0, |r| f64::from(r).to_degrees())
                };
                let turn = (degrees(1), degrees(2), degrees(3));
                (
                    geometry(Some(placement)),
                    DrawableKind::Model { path, turn },
                )
            }
        };
        let style = match kind_of {
            object::IMAGE => message.reference(3),
            object::SHAPE => message.message(1).and_then(|s| s.reference(2)),
            _ => None,
        };
        let mut drawable = drawable(geometry, place, kind);
        (drawable.style, drawable.shadow) = self.look(style);
        // The Description of a picture or a 3D object, in its drawable
        // (1 → 8), which screen readers read (B-093).
        if matches!(
            drawable.kind,
            DrawableKind::Image { .. } | DrawableKind::Model { .. }
        ) {
            drawable.description = message
                .message(1)
                .and_then(|d| d.string(8))
                .map(str::trim)
                .filter(|d| !d.is_empty())
                .map(|d| d.chars().take(MAX_DESCRIPTION).collect());
        }
        Some(drawable)
    }
}

impl Reader<'_> {
    /// The path of the USDZ file that an object keeps: a reference to a
    /// file of the package (a message whose field 1 is its identifier,
    /// and not that of an object), in the fields of the object or in
    /// their messages, a few levels down, the nearest first.
    fn usdz(&self, message: Message<'_>) -> Option<String> {
        let mut queue = std::collections::VecDeque::from([(message, 0)]);
        let mut visited = 0;
        while let Some((message, depth)) = queue.pop_front() {
            for (_, wire) in message.fields() {
                visited += 1;
                if visited > MAX_FIELDS {
                    return None;
                }
                let Wire::Bytes(bytes) = wire else { continue };
                let inner = Message::new(bytes);
                if let Some(path) = inner
                    .uint(1)
                    .filter(|id| self.archive.get(*id).is_none())
                    .and_then(|id| self.files.get(&id))
                    .filter(|p| p.to_ascii_lowercase().ends_with(".usdz"))
                {
                    return Some(path.clone());
                }
                if depth < MAX_FIELD_DEPTH {
                    queue.push_back((inner, depth + 1));
                }
            }
        }
        None
    }
}

/// The longest description of an object that is read, in characters.
const MAX_DESCRIPTION: usize = 10_000;

/// How deep the fields of an object are looked into for its file.
const MAX_FIELD_DEPTH: usize = 3;

/// How many fields of an object are looked at, at most, for its file.
const MAX_FIELDS: usize = 4096;

/// An object of this kind, with what Pages '09 takes when its style says
/// nothing.
fn drawable(geometry: Geometry, place: &Place, kind: DrawableKind) -> Drawable {
    Drawable {
        id: None,
        place: place.clone(),
        order: 0,
        geometry,
        kind,
        style: Properties::default(),
        wrap: None,
        locked: false,
        shadow: None,
        reflection: None,
        text_layout: None,
        description: None,
    }
}

/// An object that the reader does not read yet.
fn other(geometry: Geometry, place: &Place, element: &str) -> Drawable {
    drawable(geometry, place, DrawableKind::Other(element.into()))
}

/// Whether an object, or all that a group holds, is left out.
fn left_out(drawable: &Drawable) -> bool {
    match &drawable.kind {
        DrawableKind::Other(_) => true,
        DrawableKind::Group(objects) => objects.iter().all(left_out),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::iwa::archive::write_archive;
    use crate::iwa::proto::Writer;

    fn point(x: f32, y: f32) -> Writer {
        Writer::new().float(1, x).float(2, y)
    }

    #[test]
    fn files_stay_in_their_folder() {
        let file = |id, name: &str| Writer::new().uint(1, id).string(4, name);
        let metadata = Writer::new()
            .message(4, &file(1, "a.png"))
            .message(4, &file(2, "../b.png"))
            .message(4, &file(3, "/etc/c"))
            .message(
                4,
                &Writer::new()
                    .uint(1, 4)
                    .string(4, "x.png")
                    .string(3, "d.png"),
            );
        let mut archive = Archive::new();
        archive
            .add(&write_archive(&[(2, 11006, metadata)]))
            .unwrap();
        let files = data_files(&archive, &|p| p == "Data/d.png");
        assert_eq!(files.get(&1).map(String::as_str), Some("Data/a.png"));
        assert!(!files.contains_key(&2));
        assert!(!files.contains_key(&3));
        // The name that the package has.
        assert_eq!(files.get(&4).map(String::as_str), Some("Data/d.png"));
        // The one that the file had, when the package gives it another.
        let files = data_files(&archive, &|p| p == "Data/x.png");
        assert_eq!(files.get(&4).map(String::as_str), Some("Data/x.png"));
        let names = file_names(&archive, &files);
        assert_eq!(names.get("Data/x.png").map(String::as_str), Some("d.png"));
        assert_eq!(names.len(), 1);
    }

    /// B-284: the tail of a balloon, by the numbers that LibreOffice reads.
    #[test]
    fn b_284_the_tail_of_a_balloon_is_read() {
        let callout = Writer::new()
            .message(1, &point(100.0, 90.0))
            .message(2, &point(-20.0, 100.0))
            .float(3, 10.0)
            .float(4, 46.0);
        let bytes = Writer::new().message(6, &callout).finish();
        let read = path(Some(Message::new(&bytes)));
        let expected = ShapePath::Callout {
            radius: 46.0,
            tip: (-20.0, 100.0),
            tail: 10.0,
        };
        assert_eq!(read, expected);
    }

    #[test]
    fn paths_are_written_as_those_of_pages_09() {
        let element = |kind: u64, points: &[Writer]| {
            points
                .iter()
                .fold(Writer::new().uint(1, kind), |e, p| e.message(2, p))
        };
        let bezier = Writer::new()
            .message(1, &element(1, &[point(0.0, 0.0)]))
            .message(1, &element(2, &[point(10.0, 0.0)]))
            .message(
                1,
                &element(4, &[point(10.0, 5.0), point(5.0, 10.0), point(0.0, 10.0)]),
            )
            .message(1, &element(5, &[]));
        let bytes = bezier.finish();
        assert_eq!(
            bezier_path(Message::new(&bytes)).as_deref(),
            Some("M 0 0 L 10 0 C 10 5 5 10 0 10 Z")
        );
        let node = |at: Writer| Writer::new().message(2, &at);
        let editable = Writer::new()
            .message(1, &node(point(0.0, 0.0)))
            .message(1, &node(point(4.0, 0.0)))
            .message(1, &node(point(4.0, 3.0)))
            .bool(2, true);
        let bytes = editable.finish();
        assert_eq!(
            editable_path(Message::new(&bytes)).as_deref(),
            Some("M 0 0 L 4 0 L 4 3 L 0 0 Z")
        );
    }
}

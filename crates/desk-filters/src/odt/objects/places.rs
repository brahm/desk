// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Where objects stand, and where changes moved them from.

use desk_model::{Anchor, Document, Frame, Length, NodeId, Object, Op, Paragraph, Pin};
use desk_odf as odf;

use super::shapes::connector_line;
use crate::FilterError;
use crate::odt::formats::odf_length;

/// The rotation of a group, in hundredths of a degree, and whether it is
/// flipped across and down, as `desk:turn` says them.
pub(super) fn group_turn(value: &str) -> Option<(i32, bool, bool)> {
    let mut parts = value.split_whitespace();
    let degrees: f64 = parts.next()?.parse().ok()?;
    let ways: Vec<&str> = parts.collect();
    degrees.is_finite().then(|| {
        (
            (degrees.rem_euclid(360.0) * 100.0).round() as i32,
            ways.contains(&"horizontal"),
            ways.contains(&"vertical"),
        )
    })
}

/// The frame and rotation of an object, as it says them: its position
/// and size, or the box of a line, and the rotation and translation of
/// its transform, about its corner.
pub(super) fn placement(object: &odf::DrawObject) -> (f64, f64, f64, f64, i32) {
    if let Some((frame, _)) = connector_line(object) {
        return (
            frame.x.to_pt(),
            frame.y.to_pt(),
            frame.width.to_pt(),
            frame.height.to_pt(),
            0,
        );
    }
    if let odf::DrawKind::Line { x1, y1, x2, y2 } = &object.kind {
        return (
            x1.0.min(x2.0),
            y1.0.min(y2.0),
            (x2.0 - x1.0).abs(),
            (y2.0 - y1.0).abs(),
            0,
        );
    }
    let w = object.width.map_or(0.0, |l| l.0).max(0.0);
    let h = object.height.map_or(0.0, |l| l.0).max(0.0);
    let (mut x, mut y) = (object.x.map_or(0.0, |l| l.0), object.y.map_or(0.0, |l| l.0));
    let mut rotation = 0;
    if let Some(transform) = &object.transform {
        let (angle, tx, ty) = odf::parse_transform(transform);
        // The center of the frame, turned about its corner and moved.
        let (sin, cos) = angle.sin_cos();
        let cx = w / 2.0 * cos + h / 2.0 * sin + tx.0;
        let cy = -w / 2.0 * sin + h / 2.0 * cos + ty.0;
        x = cx - w / 2.0;
        y = cy - h / 2.0;
        rotation = (angle.to_degrees() * 100.0).round() as i32 % 36_000;
    }
    (x, y, w, h, rotation)
}

/// `desk:pin` of an object that moves with the text: the offset of its pin
/// in the paragraph, in characters, and how far the line of the pin was
/// from the top of the paragraph (B-313). None for a pin at the start.
pub(super) fn pin_of(document: &Document, anchor: Anchor) -> Option<String> {
    let Anchor::Paragraph(id, pin) = anchor else {
        return None;
    };
    if pin == Pin::START {
        return None;
    }
    let text = document.paragraph(id).ok()?.text();
    let before = text
        .char_indices()
        .take_while(|(at, _)| *at < pin.at as usize);
    Some(format!(
        "{} {}",
        before.count(),
        odf::Length(pin.down.to_pt())
    ))
}

/// The pin that `desk:pin` says in the text of a paragraph. None when it
/// cannot be read.
pub(in crate::odt) fn parse_pin(value: &str, text: &str) -> Option<Pin> {
    let mut words = value.split_whitespace();
    let at: usize = words.next()?.parse().ok()?;
    let down = Length::from_pt(odf::Length::parse(words.next()?)?.0);
    let end = text.char_indices().nth(at).map_or(text.len(), |(i, _)| i);
    (words.next().is_none() && down >= Length::ZERO).then(|| Pin {
        at: u32::try_from(end).unwrap_or(u32::MAX),
        down,
    })
}

/// Pins the objects that move with the text where their `desk:pin` says,
/// once the body has the text that deletions took (B-313).
pub(in crate::odt) fn import_pins(
    document: &mut Document,
    pins: &[(NodeId, &str)],
) -> Result<(), FilterError> {
    for &(id, value) in pins {
        let Some(mut object) = document.objects().get(id).cloned() else {
            continue;
        };
        if let Anchor::Paragraph(paragraph, pin) = &mut object.anchor
            && let Ok(text) = document.paragraph(*paragraph).map(Paragraph::text)
            && let Some(read) = parse_pin(value, &text)
        {
            *pin = read;
            document.apply(Op::ReplaceObject { object })?;
        }
    }
    Ok(())
}

/// `desk:moved-from` of an object that a tracked change moved, with
/// the change named `c` and its identifier, which the region written for
/// it replaces (see `changes::export_all`): `page` and the page from 1,
/// or `paragraph` and the index of the paragraph in the body from 0, and
/// the frame, in points, as Desk keeps it (W148, REV-01), and then the
/// `desk:pin` it had, if any (B-313). None when the paragraph it moved with
/// is not in the body.
pub(super) fn moved_from(document: &Document, moved: &desk_model::Moved) -> Option<String> {
    let anchor = match moved.anchor {
        Anchor::Page(page) => format!("page {}", page + 1),
        Anchor::Paragraph(id, _) => {
            let index = document.body().iter().position(|p| p.id() == id)?;
            format!("paragraph {index}")
        }
        Anchor::InText | Anchor::Master(..) | Anchor::Sheet(_) => return None,
    };
    let f = moved.frame;
    let pin = pin_of(document, moved.anchor).map_or_else(String::new, |pin| format!(" {pin}"));
    Some(format!(
        "c{} {anchor} {} {} {} {}{pin}",
        moved.change.get(),
        odf::Length(f.x.to_pt()),
        odf::Length(f.y.to_pt()),
        odf::Length(f.width.to_pt()),
        odf::Length(f.height.to_pt()),
    ))
}

/// What `desk:moved-from` says: the name of the region of the change,
/// what the object moved with (a page from 0 or the index of a paragraph
/// of the body), the frame, and the `desk:pin` it had, empty when it had
/// none. None when it cannot be read.
pub(in crate::odt) fn parse_moved_from(
    value: &str,
) -> Option<(&str, Result<u32, usize>, Frame, String)> {
    let mut words = value.split_whitespace();
    let region = words.next()?;
    let anchor = match (words.next()?, words.next()?.parse::<u64>().ok()?) {
        ("page", page) if page > 0 => Ok(u32::try_from(page - 1).ok()?),
        ("paragraph", index) => Err(usize::try_from(index).ok()?),
        _ => return None,
    };
    let mut next = || odf::Length::parse(words.next()?).map(|l| Length::from_pt(l.0));
    let (x, y, width, height) = (next()?, next()?, next()?, next()?);
    let pin: Vec<&str> = words.collect();
    if width < Length::ZERO || height < Length::ZERO {
        return None;
    }
    Some((
        region,
        anchor,
        Frame {
            x,
            y,
            width,
            height,
        },
        pin.join(" "),
    ))
}

/// Where the corner of an object is, which a turned one says in its
/// transform alone.
pub(super) fn corner(
    object: &Object,
    drawn: &odf::DrawObject,
) -> (Option<odf::Length>, Option<odf::Length>) {
    let turned = drawn.transform.is_some();
    let frame = |l: Length| turned.then(|| odf_length(l));
    (
        drawn.x.or_else(|| frame(object.frame.x)),
        drawn.y.or_else(|| frame(object.frame.y)),
    )
}

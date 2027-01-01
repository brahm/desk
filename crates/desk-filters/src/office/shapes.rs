// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The shapes and the text boxes of DrawingML (W170, W172).

use desk_model::{
    BorderStyle, Field, Fill, LineEnd, Object, ObjectKind, Shape, TextBox, VerticalAlignment,
};
use desk_odf as odf;
use desk_ooxml as w;

use super::units;

/// A shape or a text box as a shape of ODF, with its fill and outline and
/// with `text`, its own text (W170); none for a shape of a geometry of its
/// own without text, which is not read. One with text keeps it in a text
/// box.
pub(crate) fn read(
    shape: &w::Shape,
    text: Vec<odf::Paragraph>,
    size: (odf::Length, odf::Length),
) -> Option<(odf::DrawObject, odf::GraphicProperties)> {
    let custom_geometry = shape.geometry.is_empty();
    if custom_geometry && text.is_empty() {
        return None;
    }
    let in_box = shape.text_box || custom_geometry;
    let (kind, text) = if in_box {
        let paragraphs = if text.is_empty() {
            vec![odf::Paragraph::default()]
        } else {
            text
        };
        (
            odf::DrawKind::TextBox {
                paragraphs,
                chain_next: None,
                thread: false,
            },
            Vec::new(),
        )
    } else {
        (preset(shape, size), text)
    };
    let mut graphic = look(shape, matches!(kind, odf::DrawKind::Line { .. }));
    if custom_geometry {
        graphic.fill = Some("none".to_owned());
        graphic.fill_color = None;
        graphic.stroke = Some("none".to_owned());
    }
    let mut object = odf::DrawObject::new(kind);
    object.text = text;
    Some((object, graphic))
}

/// The shape of ODF of a preset shape. One that Desk has no near one for
/// is a rectangle.
fn preset(shape: &w::Shape, (width, height): (odf::Length, odf::Length)) -> odf::DrawKind {
    let adjust = |name: &str| {
        shape
            .adjust
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, v)| *v as f64)
    };
    let custom = |name: &str| odf::DrawKind::CustomShape {
        shape: name.to_owned(),
        view_box: None,
        path: None,
        desk_shape: None,
    };
    match shape.geometry.as_str() {
        "rect" => odf::DrawKind::Rect {
            corner_radius: None,
        },
        // The corners of Word: by default a sixth of the shorter
        // side.
        "roundRect" => odf::DrawKind::Rect {
            corner_radius: Some(odf::Length(
                width.0.min(height.0) * adjust("adj").unwrap_or(16_667.0).clamp(0.0, 50_000.0)
                    / 100_000.0,
            )),
        },
        "ellipse" => odf::DrawKind::Ellipse,
        "line" | "straightConnector1" => {
            let rising = shape.flip_horizontal != shape.flip_vertical;
            let (y1, y2) = if rising {
                (height, odf::Length(0.0))
            } else {
                (odf::Length(0.0), height)
            };
            odf::DrawKind::Line {
                x1: odf::Length(0.0),
                y1,
                x2: width,
                y2,
            }
        }
        "triangle" => custom("isosceles-triangle"),
        "rtTriangle" => custom("right-triangle"),
        "diamond" => custom("diamond"),
        "pentagon" | "hexagon" | "octagon" => custom(&shape.geometry),
        // The inner radius of a star of Word, in parts of 50 000
        // of the outer, as Desk keeps it in parts of 10 000.
        "star4" | "star5" | "star6" | "star8" | "star12" | "star24" => {
            let points = &shape.geometry[4..];
            let default = match points {
                "4" => 12_500.0,
                "5" => 19_098.0,
                "6" => 28_868.0,
                _ => 37_500.0,
            };
            let inner = adjust("adj").unwrap_or(default).clamp(0.0, 50_000.0) / 5.0;
            odf::DrawKind::CustomShape {
                shape: shape.geometry.clone(),
                view_box: None,
                path: None,
                desk_shape: Some(format!("star {points} {}", inner.round())),
            }
        }
        "rightArrow" => custom("right-arrow"),
        "leftRightArrow" => custom("left-right-arrow"),
        "wedgeRectCallout" => custom("rectangular-callout"),
        "wedgeRoundRectCallout" | "wedgeEllipseCallout" => custom("round-rectangular-callout"),
        _ => odf::DrawKind::Rect {
            corner_radius: None,
        },
    }
}

/// The fill, the outline and the room around the text of a shape, or of a
/// `line`, which has no text.
fn look(shape: &w::Shape, line: bool) -> odf::GraphicProperties {
    let fill = shape.fill.map(units::color);
    let mut graphic = odf::GraphicProperties {
        fill: Some(if fill.is_some() { "solid" } else { "none" }.to_owned()),
        fill_color: fill,
        ..odf::GraphicProperties::default()
    };
    match shape.line {
        Some((rgb, width)) => {
            graphic.stroke = Some("solid".to_owned());
            graphic.stroke_color = Some(units::color(rgb));
            graphic.stroke_width = Some(units::length(width));
        }
        None => graphic.stroke = Some("none".to_owned()),
    }
    if !line {
        // Desk has one inset for every side: that of Word on average.
        let (l, t, r, b) = shape.insets;
        graphic.padding = Some(units::length((l + t + r + b) / 4));
        graphic.textarea_vertical_align = Some(
            match shape.anchor {
                w::TextAnchor::Top => "top",
                w::TextAnchor::Middle => "middle",
                w::TextAnchor::Bottom => "bottom",
            }
            .to_owned(),
        );
        graphic.writing_mode = shape.vertical.then_some(odf::WritingMode::TbRl);
    }
    graphic
}

/// How far a shape is turned in ODF, in radians: DrawingML turns
/// clockwise, ODF the other way.
pub(crate) fn rotation(shape: &w::Shape) -> f64 {
    -(shape.rotation as f64 / 60_000.0).to_radians()
}

/// Puts an object of a size at `x`, `y`, turned about its center: by the
/// corner, moved so that the center stays, or a line by its ends.
pub(crate) fn place(
    object: &mut odf::DrawObject,
    size: (odf::Length, odf::Length),
    rotation: f64,
    (x, y): (odf::Length, odf::Length),
) {
    if let odf::DrawKind::Line { x1, y1, x2, y2 } = &mut object.kind {
        let (cx, cy) = (size.0.0 / 2.0, size.1.0 / 2.0);
        let (sin, cos) = (-rotation).sin_cos();
        for (px, py) in [(x1, y1), (x2, y2)] {
            let (dx, dy) = (px.0 - cx, py.0 - cy);
            px.0 = x.0 + cx + dx * cos - dy * sin;
            py.0 = y.0 + cy + dx * sin + dy * cos;
        }
    } else if rotation != 0.0 {
        let (w, h) = (size.0.0, size.1.0);
        let (sin, cos) = rotation.sin_cos();
        let (cx, cy) = (x.0 + w / 2.0, y.0 + h / 2.0);
        let tx = cx - (w / 2.0 * cos + h / 2.0 * sin);
        let ty = cy - (-w / 2.0 * sin + h / 2.0 * cos);
        object.transform = Some(format!(
            "rotate ({rotation}) translate ({} {})",
            odf::Length(tx),
            odf::Length(ty)
        ));
    } else {
        object.x = Some(x);
        object.y = Some(y);
    }
}

/// An object as a shape or a text box of Office, without its text, and
/// that text, when Office can show it so: a shape it has, filled with a
/// color or not, with a solid outline or none, no effects, and text in
/// one column with no objects in it (W172). Others go as pictures, which
/// show them as they are: arrows and callouts too, whose heads and tails
/// Office draws otherwise.
pub(crate) fn write(object: &Object) -> Option<(w::Shape, Option<&TextBox>)> {
    let style = &object.style;
    if style.shadow.is_some()
        || style.reflection.is_some()
        || style.frame.is_some()
        || style.opacity != 100
    {
        return None;
    }
    let fill = match &style.fill {
        None => None,
        Some(Fill::Color(c)) if c.a == 255 => Some(units::rgb(*c)),
        Some(_) => return None,
    };
    let line = match &style.stroke {
        None => None,
        Some(s)
            if s.style == BorderStyle::Solid
                && s.start == LineEnd::None
                && s.end == LineEnd::None
                && s.color.a == 255 =>
        {
            Some((units::rgb(s.color), units::emu(s.width)))
        }
        Some(_) => return None,
    };
    let mut flip_vertical = object.flip_vertical;
    let mut adjust = Vec::new();
    let size = object.frame.width.to_pt().min(object.frame.height.to_pt());
    let (geometry, text_box, text) = match &object.kind {
        ObjectKind::TextBox(text) => ("rect", true, Some(text)),
        ObjectKind::Shape(shape) => {
            let geometry = match shape {
                Shape::Rectangle => "rect",
                Shape::RoundedRectangle { radius } => {
                    // The corners, in parts of 100 000 of the shorter
                    // side.
                    let part = if size > 0.0 {
                        (radius.to_pt() / size * 100_000.0).round() as i64
                    } else {
                        0
                    };
                    adjust.push(("adj".to_owned(), part.clamp(0, 50_000)));
                    "roundRect"
                }
                Shape::Ellipse => "ellipse",
                Shape::Line { rising } => {
                    flip_vertical ^= *rising;
                    "line"
                }
                Shape::Star { points, inner } => {
                    // The inner radius, in parts of 50 000 of the
                    // outer.
                    adjust.push(("adj".to_owned(), i64::from(*inner).clamp(0, 10_000) * 5));
                    match points {
                        4 => "star4",
                        5 => "star5",
                        6 => "star6",
                        8 => "star8",
                        12 => "star12",
                        24 => "star24",
                        _ => return None,
                    }
                }
                Shape::RegularPolygon { sides: 5 } => "pentagon",
                Shape::RegularPolygon { sides: 6 } => "hexagon",
                Shape::RegularPolygon { sides: 8 } => "octagon",
                shape if *shape == Shape::triangle() => "triangle",
                _ => return None,
            };
            if geometry == "line" && object.text.is_some() {
                return None;
            }
            (geometry, false, object.text.as_ref())
        }
        _ => return None,
    };
    // Text in columns or going on in another box, or with objects in
    // it, which a shape of Office does not hold as Desk has them.
    if let Some(text) = text
        && (text.columns.count > 1
            || text.next.is_some()
            || text.thread
            || text.paragraphs.iter().any(|p| {
                p.runs()
                    .any(|r| matches!(r.attrs.field, Some(Some(Field::ObjectMark { .. }))))
            }))
    {
        return None;
    }
    let inset = text.map_or(0, |t| units::emu(t.inset));
    let shape = w::Shape {
        geometry: geometry.to_owned(),
        adjust,
        text_box,
        fill,
        line,
        // Desk turns counterclockwise in hundredths of a degree.
        rotation: (-i64::from(object.rotation) * 600).rem_euclid(21_600_000),
        flip_horizontal: object.flip_horizontal,
        flip_vertical,
        insets: (inset, inset, inset, inset),
        anchor: match text.map(|t| t.vertical) {
            Some(VerticalAlignment::Middle) => w::TextAnchor::Middle,
            Some(VerticalAlignment::Bottom) => w::TextAnchor::Bottom,
            _ => w::TextAnchor::Top,
        },
        vertical: text.is_some_and(|t| t.top_to_bottom),
        text: Vec::new(),
    };
    Some((shape, text))
}

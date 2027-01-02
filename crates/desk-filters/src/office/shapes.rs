// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The shapes and the text boxes of DrawingML (W170, W172).

use desk_model::{
    Balloon, BorderStyle, Field, Fill, Frame, Length, LineEnd, Object, ObjectKind, Shape, TextBox,
    VerticalAlignment,
};
use desk_odf as odf;
use desk_ooxml as w;

use super::units;

/// A shape or a text box as a shape of ODF, with its fill and outline and
/// with `text`, its own text (W170); none for a shape of a geometry of its
/// own without text, which is not read. One with text keeps it in a text
/// box. The frame that comes with it is from the corner of the one that the
/// file gives, of `size`: that of a callout goes as far as its tail.
pub(crate) fn read(
    shape: &w::Shape,
    text: Vec<odf::Paragraph>,
    size: (odf::Length, odf::Length),
) -> Option<(odf::DrawObject, odf::GraphicProperties, Frame)> {
    let custom_geometry = shape.geometry.is_empty();
    if custom_geometry && text.is_empty() {
        return None;
    }
    let in_box = shape.text_box || custom_geometry;
    let mut frame = Frame::from_pt(0.0, 0.0, size.0.0, size.1.0);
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
    } else if let Some(balloon) = balloon(shape, size) {
        let ((x, y, width, height), balloon) = balloon.framed();
        let part = Frame::from_pt(x, y, width, height);
        frame = turned(part, frame, rotation(shape));
        (crate::odt::parametric_shape(&balloon, width, height), text)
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
    // The tail of a balloon is where the flips put it.
    let drawn = matches!(object.kind, odf::DrawKind::CustomShape { .. });
    if drawn && !shape.geometry.starts_with("wedge") {
        let flips = [
            (shape.flip_horizontal, "horizontal"),
            (shape.flip_vertical, "vertical"),
        ];
        let flips = flips
            .into_iter()
            .filter_map(|(on, name)| on.then_some(name));
        let flips = flips.collect::<Vec<_>>().join(" ");
        graphic.mirror = Some(flips).filter(|flips| !flips.is_empty());
    }
    object.text = text;
    Some((object, graphic, frame))
}

/// Where `part` of an object goes for it to be turned about its own middle, and
/// not about that of `whole`, by an angle in radians counterclockwise.
fn turned(part: Frame, whole: Frame, angle: f64) -> Frame {
    let middle = |f: Frame| {
        let (x, y) = (f.x.to_pt(), f.y.to_pt());
        (x + f.width.to_pt() / 2.0, y + f.height.to_pt() / 2.0)
    };
    let ((x, y), (cx, cy)) = (middle(part), middle(whole));
    let (sin, cos) = angle.sin_cos();
    let (dx, dy) = (x - cx, y - cy);
    let (moved_x, moved_y) = (dx * cos + dy * sin, dy * cos - dx * sin);
    Frame {
        x: part.x + Length::from_pt(moved_x - dx),
        y: part.y + Length::from_pt(moved_y - dy),
        ..part
    }
}

/// The balloon that a callout of Office is, in points from the corner of its
/// body. Its point is told from the middle of the body, in parts of 100 000 of
/// its sides, and its tail is a quarter of the side that it comes out of.
fn balloon(shape: &w::Shape, (width, height): (odf::Length, odf::Length)) -> Option<Balloon> {
    let (width, height) = (width.0, height.0);
    let part = |name, default| {
        let part = adjust(shape, name).unwrap_or(default);
        part.clamp(-1_000_000.0, 1_000_000.0) / 100_000.0
    };
    let short = width.min(height);
    let radius = match shape.geometry.as_str() {
        "wedgeRectCallout" => 0.0,
        "wedgeRoundRectCallout" => short * part("adj3", 16_667.0).clamp(0.0, 0.5),
        // The nearest to an oval that a balloon is.
        "wedgeEllipseCallout" => short / 2.0,
        _ => return None,
    };
    let flipped = |on: bool, part: f64| if on { -part } else { part };
    let x = flipped(shape.flip_horizontal, part("adj1", -20_833.0));
    let y = flipped(shape.flip_vertical, part("adj2", 62_500.0));
    Some(Balloon {
        radius,
        body: (0.0, 0.0, width, height),
        tip: (width * (0.5 + x), height * (0.5 + y)),
        base: if x.abs() > y.abs() { height } else { width } / 4.0,
    })
}

/// A setting of a preset shape.
fn adjust(shape: &w::Shape, name: &str) -> Option<f64> {
    let (_, value) = shape.adjust.iter().find(|(n, _)| n == name)?;
    Some(*value as f64)
}

/// The shape of ODF of a preset shape. One that Desk has no near one for
/// is a rectangle.
fn preset(shape: &w::Shape, (width, height): (odf::Length, odf::Length)) -> odf::DrawKind {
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
                width.0.min(height.0)
                    * adjust(shape, "adj")
                        .unwrap_or(16_667.0)
                        .clamp(0.0, 50_000.0)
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
            let inner = adjust(shape, "adj").unwrap_or(default).clamp(0.0, 50_000.0) / 5.0;
            odf::DrawKind::CustomShape {
                shape: shape.geometry.clone(),
                view_box: None,
                path: None,
                desk_shape: Some(format!("star {points} {}", inner.round())),
            }
        }
        "rightArrow" => custom("right-arrow"),
        "leftRightArrow" => custom("left-right-arrow"),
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
/// show them as they are: arrows too, whose heads Office draws otherwise.
/// The frame is the one that Office has for it, which leaves out the tail of
/// a balloon. The tail is as wide as Office makes it (B-284).
pub(crate) fn write(object: &Object) -> Option<(w::Shape, Option<&TextBox>, Frame)> {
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
    let mut flip_horizontal = object.flip_horizontal;
    let mut frame = object.frame;
    let size = frame.width.to_pt().min(frame.height.to_pt());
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
                Shape::Balloon { .. } => {
                    let (width, height) = (frame.width.to_pt(), frame.height.to_pt());
                    let mut balloon = Balloon::of(shape, width, height)?;
                    let (x, y, w, h) = balloon.body;
                    // Its tail is on the other side, and its text is not turned.
                    if std::mem::take(&mut flip_horizontal) {
                        balloon.body.0 = width - x - w;
                        balloon.tip.0 = width - balloon.tip.0;
                    }
                    if std::mem::take(&mut flip_vertical) {
                        balloon.body.1 = height - y - h;
                        balloon.tip.1 = height - balloon.tip.1;
                    }
                    let (x, y, ..) = balloon.body;
                    let body = Frame::from_pt(frame.x.to_pt() + x, frame.y.to_pt() + y, w, h);
                    frame = turned(body, frame, f64::from(object.rotation).to_radians() / 100.0);
                    let mut set = |name: &str, v: f64, side: f64| {
                        let part = (v / side.max(1.0) * 100_000.0).round() as i64;
                        adjust.push((name.to_owned(), part));
                    };
                    let (corner, side) = (balloon.corner(), w.min(h));
                    // Office draws the tail to a point in the body too.
                    if balloon.base_end().is_none() {
                        set("adj", corner, side);
                        "roundRect"
                    } else {
                        set("adj1", balloon.tip.0 - x - w / 2.0, w);
                        set("adj2", balloon.tip.1 - y - h / 2.0, h);
                        set("adj3", corner, side);
                        "wedgeRoundRectCallout"
                    }
                }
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
        flip_horizontal,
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
    Some((shape, text, frame))
}

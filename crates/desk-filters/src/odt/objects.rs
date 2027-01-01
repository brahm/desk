// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The floating objects of a document to and from ODF drawing objects
//! (OBJ-01, OBJ-08, OBJ-13, OBJ-17).
//!
//! An object fixed on a page is a drawing object anchored to that page,
//! measured from the corner of the paper; one that moves with a paragraph
//! is anchored to it, measured from the left of the text and the top of
//! the paragraph. An object in the text is anchored `as-char` where its
//! mark is, standing on the baseline.

use std::collections::{HashMap, HashSet};
use std::hash::{BuildHasher, Hasher};
use std::sync::Arc;

use desk_model::table::Content;
use desk_model::{
    Anchor, BorderStyle, ConnectionKind, Document, FIELD_CHARACTER, Field, Fill, Frame, ImageFill,
    Length, Media, Model3d, NodeId, Object, ObjectKind, Op, POLYGON_SCALE, PageSetup, PageTemplate,
    PageTemplates, ParaAttrs, Paragraph, PathSegment, Pin, Placeholder, PlaceholderKind, Repeat,
    RichText, Shape, Stroke, TextBox, VerticalAlignment, Wrap,
};
use desk_odf as odf;

use super::{
    FilterError, Source, char_attrs, export_spans, length, odf_color, odf_length,
    odf_paragraph_properties, para_attrs, paragraph_properties, rgba, text_properties,
};

pub(super) use crate::picture::OBJECT_MAX_SIDE as MAX_SIDE;

/// The graphic properties of a style, with those of its parents under
/// them.
fn graphic(source: &Source<'_>, name: Option<&str>) -> odf::GraphicProperties {
    let mut chain = Vec::new();
    let mut next = name.map(str::to_owned);
    while let Some(name) = next.take() {
        if chain.len() > 16 {
            break;
        }
        let Some(style) = source.style(odf::Family::Graphic, &name) else {
            break;
        };
        if !chain.is_empty() && style.properties.graphic.object_style.is_some() {
            // An object style of Desk is only a name for the object: its
            // own style says the whole look.
            break;
        }
        let mut graphic = style.properties.graphic.clone();
        // LibreOffice Draw and Impress say it with the paragraphs alone.
        let of_text = style.properties.paragraph.writing_mode;
        let of_text = of_text.filter(|mode| *mode == odf::WritingMode::TbRl);
        graphic.writing_mode = graphic.writing_mode.or(of_text);
        chain.push(graphic);
        next.clone_from(&style.parent);
    }
    let mut out = odf::GraphicProperties::default();
    for g in chain.into_iter().rev() {
        macro_rules! over {
            ($($field:ident),*) => { $( if g.$field.is_some() { out.$field = g.$field; } )* };
        }
        over!(
            fill,
            fill_color,
            stroke,
            stroke_color,
            stroke_width,
            stroke_dash,
            stroke_style,
            fill_gradient_name,
            fill_image_name,
            repeat,
            fill_image_mode,
            fill_image_width,
            fill_image_height,
            clip,
            luminance,
            contrast,
            mask,
            mask_shape,
            image_adjust,
            image_sharpness,
            image_levels,
            image_tone,
            image_enhance,
            gamma,
            instant_alpha,
            alpha_kept,
            marker_start,
            marker_start_width,
            marker_end,
            marker_end_width,
            shadow,
            shadow_offset_x,
            shadow_offset_y,
            shadow_color,
            shadow_opacity,
            shadow_blur,
            shadow_kind,
            shadow_perspective,
            shadow_curvature,
            reflection,
            picture_frame,
            picture_frame_scale,
            master_pages,
            fill_tint,
            fill_tint_opacity,
            opacity,
            wrap,
            wrap_contour,
            wrap_threshold,
            run_through,
            margin,
            padding,
            protect,
            mirror,
            horizontal_pos,
            horizontal_rel,
            vertical_pos,
            vertical_rel,
            textarea_vertical_align,
            writing_mode,
            auto_grow_height,
            auto_grow_width,
            columns
        );
    }
    out
}

/// A gradient of ODF as Desk fills with it (OBJ-09, OBJ-41): along a
/// line from one color to the other; the colors of an advanced gradient
/// of Desk; a radial gradient out from its center, as the other round and
/// square ones are taken; or an axial one as a line that turns back.
pub(super) fn model_gradient(gradient: &odf::Gradient) -> Fill {
    use desk_model::{Gradient, GradientStop};
    // ODF turns its gradient counterclockwise from going down; Desk
    // measures the way it goes counterclockwise from going right.
    let angle = (((gradient.angle + 270.0) * 100.0).round() as i64).rem_euclid(36000) as i32;
    let start = gradient.start_color.map_or(desk_model::Rgba::BLACK, rgba);
    let end = gradient.end_color.map_or(desk_model::Rgba::WHITE, rgba);
    let radial = matches!(
        gradient.style.as_str(),
        "radial" | "ellipsoid" | "square" | "rectangular"
    );
    let center = radial.then(|| {
        let (cx, cy) = gradient.center.unwrap_or((50.0, 50.0));
        let part = |v: f64| (v * 10.0).round().clamp(0.0, 1000.0) as u16;
        (part(cx), part(cy))
    });
    let mut stops: Vec<GradientStop> = gradient
        .stops
        .iter()
        .map(|stop| {
            let mut color = stop.color.map_or(desk_model::Rgba::BLACK, rgba);
            if let Some(opacity) = stop.opacity {
                color.a = (opacity * 2.55).round().clamp(0.0, 255.0) as u8;
            }
            GradientStop {
                blend: stop
                    .blend
                    .map_or(500, |b| (b * 1000.0).round().clamp(0.0, 1000.0) as u16),
                ..GradientStop::new((stop.offset * 1000.0).round() as u16, color)
            }
        })
        .collect();
    if stops.len() < 2 {
        stops = match (radial, gradient.style.as_str()) {
            // The end color of ODF is in the middle of these.
            (true, _) => vec![GradientStop::new(0, end), GradientStop::new(1000, start)],
            (false, "axial") => vec![
                GradientStop::new(0, start),
                GradientStop::new(500, end),
                GradientStop::new(1000, start),
            ],
            _ => {
                return Fill::Gradient {
                    from: start,
                    to: end,
                    angle,
                };
            }
        };
    }
    Fill::Advanced(Gradient {
        stops,
        angle,
        center,
    })
}

/// The gradient of ODF that fills as Desk does, without its name.
pub(super) fn odf_gradient(
    from: desk_model::Rgba,
    to: desk_model::Rgba,
    angle: i32,
) -> odf::Gradient {
    odf::Gradient {
        name: String::new(),
        style: "linear".into(),
        start_color: Some(odf_color(from)),
        end_color: Some(odf_color(to)),
        angle: (f64::from(angle) / 100.0 - 270.0).rem_euclid(360.0),
        border: Some(0.0),
        center: None,
        stops: Vec::new(),
    }
}

/// The gradient of ODF for an advanced gradient of Desk, without its
/// name: its first and last colors as ODF has them, for the other apps,
/// and all of them in `desk:gradient-stop` (OBJ-41).
pub(super) fn odf_advanced_gradient(gradient: &desk_model::Gradient) -> odf::Gradient {
    let mut stops = gradient.stops.clone();
    stops.sort_by_key(|s| s.at);
    let first = stops.first().map_or(desk_model::Rgba::BLACK, |s| s.color);
    let last = stops.last().map_or(desk_model::Rgba::WHITE, |s| s.color);
    let mut out = odf_gradient(first, last, gradient.angle);
    if let Some((cx, cy)) = gradient.center {
        out.style = "radial".into();
        // The start color of ODF is outside, and the end color in the
        // middle.
        out.start_color = Some(odf_color(last));
        out.end_color = Some(odf_color(first));
        out.center = Some((f64::from(cx) / 10.0, f64::from(cy) / 10.0));
    }
    out.stops = stops
        .iter()
        .map(|stop| odf::GradientStop {
            offset: f64::from(stop.at) / 1000.0,
            color: Some(odf_color(stop.color)),
            opacity: (stop.color.a != 255).then(|| f64::from(stop.color.a) / 2.55),
            blend: (stop.blend != 500).then(|| f64::from(stop.blend) / 1000.0),
        })
        .collect();
    out
}

/// The end of a line that a marker of ODF draws, by its name, as near as
/// Desk has one (OBJ-10).
fn line_end(marker: Option<&str>) -> desk_model::LineEnd {
    use desk_model::LineEnd;
    // Names in styles write a space as `_20_`.
    let Some(name) = marker
        .map(|n| n.replace("_20_", " ").to_lowercase())
        .filter(|n| !n.is_empty())
    else {
        return LineEnd::None;
    };
    let has = |parts: &[&str]| parts.iter().any(|part| name.contains(part));
    let open = has(&["open", "unfilled"]);
    if has(&["circle"]) {
        if open {
            LineEnd::OpenCircle
        } else {
            LineEnd::Circle
        }
    } else if open && has(&["square", "diamond"]) {
        LineEnd::OpenSquare
    } else if has(&["diamond", "square 45"]) {
        LineEnd::Diamond
    } else if has(&["square"]) {
        LineEnd::Square
    } else if has(&["reversed"]) {
        LineEnd::ReversedArrow
    } else if has(&["notched", "concave"]) {
        LineEnd::NotchedArrow
    } else if open || has(&["line arrow"]) {
        LineEnd::OpenArrow
    } else if has(&["bar", "dimension", "short"]) && !has(&["arrow"]) {
        LineEnd::Bar
    } else {
        LineEnd::Arrow
    }
}

/// The marker that Desk writes for an end of a line, with its shape.
fn marker(end: desk_model::LineEnd) -> Option<odf::Marker> {
    use desk_model::LineEnd;
    let (name, view_box, d) = match end {
        LineEnd::None => return None,
        LineEnd::Arrow => ("Arrow", "0 0 20 30", "M10 0l-10 30h20z"),
        LineEnd::Circle => (
            "Circle",
            "0 0 20 20",
            "M0 10a10 10 0 1 0 20 0a10 10 0 1 0-20 0z",
        ),
        LineEnd::Diamond => ("Diamond", "0 0 20 20", "M10 0l10 10-10 10-10-10z"),
        LineEnd::OpenArrow => (
            "Open_20_Arrow",
            "0 0 20 20",
            "M10 0l10 18-3 2-7-13-7 13-3-2z",
        ),
        LineEnd::NotchedArrow => ("Notched_20_Arrow", "0 0 20 30", "M10 0l-10 30 10-9 10 9z"),
        LineEnd::Square => ("Square", "0 0 20 20", "M0 0h20v20h-20z"),
        LineEnd::OpenSquare => (
            "Open_20_Square",
            "0 0 20 20",
            "M0 0h20v20h-20zM4 4v12h12v-12z",
        ),
        LineEnd::OpenCircle => (
            "Open_20_Circle",
            "0 0 20 20",
            "M0 10a10 10 0 1 0 20 0a10 10 0 1 0-20 0zM4 10a6 6 0 1 1 12 0a6 6 0 1 1-12 0z",
        ),
        LineEnd::ReversedArrow => ("Reversed_20_Arrow", "0 0 20 30", "M0 0h20l-10 30z"),
        LineEnd::Bar => ("Bar", "0 0 20 4", "M0 0h20v4h-20z"),
    };
    Some(odf::Marker {
        name: name.into(),
        view_box: view_box.into(),
        d: d.into(),
    })
}

/// The dash that Desk writes for the pattern of a line; none for a solid
/// line and for that of a brush.
fn stroke_dash(style: BorderStyle) -> Option<odf::StrokeDash> {
    let name = match style {
        BorderStyle::Solid | BorderStyle::Artistic(_) => return None,
        BorderStyle::Dotted => "Square_20_Dots",
        BorderStyle::Dashed => "Dashes",
        BorderStyle::LongDashed => "Long_20_Dashes",
        BorderStyle::RoundDots => "Round_20_Dots",
    };
    let dashes = style.dashes(1.0);
    let (&dash, &gap) = (dashes.first()?, dashes.get(1)?);
    Some(odf::StrokeDash {
        name: name.into(),
        round: style.is_round(),
        // One with no length given is a dot, as wide as the line. Round
        // ends make a dot of next to nothing, as LibreOffice writes it.
        length: (dash != 1.0).then_some(odf::DashLength::Widths(dash.max(0.01))),
        distance: Some(odf::DashLength::Widths(gap)),
    })
}

/// The pattern of a line `width` wide from its dash, as near as Desk has
/// one (OBJ-35).
fn dash_style(dash: &odf::StrokeDash, width: Length) -> BorderStyle {
    let widths = match dash.length {
        None => 1.0,
        Some(odf::DashLength::Widths(widths)) => widths,
        Some(odf::DashLength::Length(long)) => length(long).to_pt() / width.to_pt().max(0.1),
    };
    BorderStyle::like_dashes(&[widths], dash.round)
}

/// The shadow of an object from the properties of its graphic style
/// (OBJ-11): its offset as a distance and a direction, in whole degrees
/// and tenths of a point.
fn model_shadow(g: &odf::GraphicProperties) -> desk_model::ObjectShadow {
    let default = desk_model::ObjectShadow::default();
    let (dx, dy) = match (g.shadow_offset_x, g.shadow_offset_y) {
        (None, None) => default.offset_xy(),
        (x, y) => (
            x.map_or(0.0, |x| length(x).to_pt()),
            y.map_or(0.0, |y| length(y).to_pt()),
        ),
    };
    let offset = ((dx.hypot(dy) * 10.0).round() / 10.0).min(1000.0);
    let angle = if offset > 0.0 {
        ((-dy).atan2(dx).to_degrees().round() as i32).rem_euclid(360) * 100
    } else {
        default.angle
    };
    desk_model::ObjectShadow {
        color: g.shadow_color.map_or(desk_model::Rgba::BLACK, rgba),
        angle,
        offset: Length::from_pt(offset),
        blur: g.shadow_blur.map_or(Length::ZERO, |b| {
            Length::from_pt((length(b).to_pt() * 10.0).round() / 10.0)
        }),
        opacity: g
            .shadow_opacity
            .map_or(100, |o| o.round().clamp(0.0, 100.0) as u8),
        kind: match g.shadow_kind.as_deref() {
            Some("contact") => desk_model::ShadowKind::Contact {
                perspective: g
                    .shadow_perspective
                    .map_or(1000, |p| (p * 100.0).round().clamp(0.0, 9000.0) as i32),
            },
            Some("curved") => desk_model::ShadowKind::Curved {
                curvature: g
                    .shadow_curvature
                    .map_or(-12, |c| c.round().clamp(-100.0, 100.0) as i32),
            },
            _ => desk_model::ShadowKind::Drop,
        },
    }
}

/// The size of a picture as other programs take it when it says none: a
/// pixel to three quarters of a point, at 96 pixels an inch.
fn natural_size(picture: &desk_model::Picture) -> (f64, f64) {
    (
        f64::from(picture.width()) * 0.75,
        f64::from(picture.height()) * 0.75,
    )
}

/// How a picture is masked and adjusted, as ODF writes it: `fo:clip`,
/// `draw:luminance` and `draw:contrast` for other programs, and the
/// `desk:` attributes that keep it exactly (OBJ-04, OBJ-06, OBJ-07).
fn odf_picture_settings(
    g: &mut odf::GraphicProperties,
    object: &Object,
    picture: &desk_model::Picture,
) {
    let settings = &object.picture;
    if let Some(mask) = settings.mask {
        let (w, h) = (mask.width.to_pt(), mask.height.to_pt());
        if w > 0.0 && h > 0.0 {
            let (nw, nh) = natural_size(picture);
            let (fw, fh) = (object.frame.width.to_pt(), object.frame.height.to_pt());
            let (x, y) = (-mask.x.to_pt(), -mask.y.to_pt());
            let cut = |part: f64, whole: f64, natural: f64| {
                odf_length(Length::from_pt((part / whole * natural).max(0.0)))
            };
            g.clip = Some(format!(
                "rect({}, {}, {}, {})",
                cut(y, h, nh),
                cut(w - x - fw, w, nw),
                cut(h - y - fh, h, nh),
                cut(x, w, nw),
            ));
            g.mask = Some(format!(
                "{} {} {} {}",
                odf_length(mask.x),
                odf_length(mask.y),
                odf_length(mask.width),
                odf_length(mask.height)
            ));
            g.mask_shape = settings.mask_shape.as_ref().and_then(mask_shape_text);
        }
    }
    if !settings.alpha.is_empty() {
        let seeds: Vec<String> = settings
            .alpha
            .iter()
            .map(|s| format!("{} {} {}", s.x, s.y, s.tolerance))
            .collect();
        g.instant_alpha = Some(seeds.join(", "));
    }
    if let Some(kept) = &settings.alpha_kept {
        let polygons: Vec<String> = kept
            .iter()
            .map(|polygon| {
                let points: Vec<String> = polygon.iter().map(|(x, y)| format!("{x} {y}")).collect();
                points.join(" ")
            })
            .collect();
        g.alpha_kept = Some(polygons.join("; "));
    }
    let a = settings.adjust;
    if !a.is_none() {
        if a.brightness != 0 {
            g.luminance = Some(f64::from(a.brightness));
        }
        if a.contrast != 0 {
            g.contrast = Some(f64::from(a.contrast));
        }
        g.image_adjust = Some(format!(
            "{} {} {} {} {} {}",
            a.brightness, a.contrast, a.saturation, a.exposure, a.temperature, a.tint
        ));
        // In attributes of their own, so that older versions of Desk
        // still read the six others (W110).
        if a.sharpness != 0 {
            g.image_sharpness = Some(a.sharpness.to_string());
        }
        if (a.black, a.white) != (0, 255) {
            g.image_levels = Some(format!("{} {}", a.black, a.white));
        }
        if a.gamma() != 1.0 {
            g.gamma = Some((f64::from(a.gamma()) * 1e4).round() / 100.0);
        }
        if (a.highlights, a.shadows, a.denoise) != (0, 0, 0) {
            g.image_tone = Some(format!("{} {} {}", a.highlights, a.shadows, a.denoise));
        }
        g.image_enhance = a.enhance.map(|(e, s)| format!("{e} {s}"));
    }
}

/// The `desk:mask-shape` of the shape of a mask (OBJ-04).
fn mask_shape_text(shape: &Shape) -> Option<String> {
    use desk_model::PathSegment;
    Some(match shape {
        Shape::Rectangle | Shape::Line { .. } | Shape::Connection(_) => return None,
        Shape::Ellipse => "ellipse".into(),
        Shape::RoundedRectangle { radius } => format!("rounded {}", radius.to_pt()),
        Shape::Polygon(points) => {
            let numbers: Vec<String> = points.iter().map(|(x, y)| format!("{x} {y}")).collect();
            format!("points {}", numbers.join(" "))
        }
        Shape::Path { .. } | Shape::Compound(_) => {
            let s = f64::from(POLYGON_SCALE);
            let n = |v: f64| format!("{}", v.round() as i64);
            let path: Vec<String> = shape
                .outline(s, s)
                .into_iter()
                .map(|segment| match segment {
                    PathSegment::Move(x, y) => format!("M {} {}", n(x), n(y)),
                    PathSegment::Line(x, y) => format!("L {} {}", n(x), n(y)),
                    PathSegment::Curve(ax, ay, bx, by, cx, cy) => format!(
                        "C {} {} {} {} {} {}",
                        n(ax),
                        n(ay),
                        n(bx),
                        n(by),
                        n(cx),
                        n(cy)
                    ),
                    PathSegment::Close => "Z".to_owned(),
                })
                .collect();
            format!("outline {}", path.join(" "))
        }
        other => match parametric_shape(other, 1.0, 1.0) {
            odf::DrawKind::CustomShape {
                desk_shape: Some(settings),
                ..
            } if !settings.is_empty() => settings,
            _ => return None,
        },
    })
}

/// The shape of a mask from its `desk:mask-shape` (OBJ-04).
fn mask_shape_of(text: &str) -> Option<Shape> {
    let text = text.trim();
    if text == "ellipse" {
        return Some(Shape::Ellipse);
    }
    if let Some(radius) = text.strip_prefix("rounded ") {
        let radius: f64 = radius.trim().parse().ok()?;
        return radius.is_finite().then(|| Shape::RoundedRectangle {
            radius: Length::from_pt(radius.clamp(0.0, 10_000.0)),
        });
    }
    if let Some(numbers) = text.strip_prefix("points ") {
        let numbers: Vec<i32> = numbers
            .split_whitespace()
            .map(str::parse)
            .collect::<Result<_, _>>()
            .ok()?;
        let s = POLYGON_SCALE;
        let points: Vec<(i32, i32)> = numbers
            .as_chunks::<2>()
            .0
            .iter()
            .map(|&[x, y]| (x.clamp(-s, 2 * s), y.clamp(-s, 2 * s)))
            .collect();
        return (points.len() >= 3).then(|| Shape::Polygon(points.into()));
    }
    if let Some(path) = text.strip_prefix("outline ") {
        let s = f64::from(POLYGON_SCALE);
        return path_shape(path, Some((0.0, 0.0, s, s)));
    }
    desk_shape_of(text)
}

/// How a picture is masked and adjusted, from the properties of its style.
fn model_picture_settings(
    g: &odf::GraphicProperties,
    picture: &desk_model::Picture,
    frame: Frame,
) -> desk_model::PictureSettings {
    let mut settings = desk_model::PictureSettings::default();
    let lengths = |value: &str| -> Option<Vec<f64>> {
        value
            .split(|c: char| c.is_whitespace() || c == ',')
            .filter(|s| !s.is_empty())
            .map(|s| odf::Length::parse(s).map(|l| length(l).to_pt()))
            .collect()
    };
    let mask = g.mask.as_deref().and_then(lengths).filter(|v| v.len() == 4);
    if let Some(m) = mask {
        if m[2] > 0.0 && m[3] > 0.0 && m.iter().all(|v| v.abs() < 1e5) {
            settings.mask = Some(Frame::from_pt(m[0], m[1], m[2], m[3]));
            settings.mask_shape = g.mask_shape.as_deref().and_then(mask_shape_of);
        }
    } else if let Some(clip) = g
        .clip
        .as_deref()
        .and_then(|c| c.trim().strip_prefix("rect(")?.strip_suffix(')'))
        .and_then(lengths)
        .filter(|v| v.len() == 4)
    {
        // What is cut from the picture at its own size, top, right,
        // bottom and left; the frame shows the rest.
        let (nw, nh) = natural_size(picture);
        let (top, right, bottom, left) = (clip[0], clip[1], clip[2], clip[3]);
        let (shown_w, shown_h) = (nw - left - right, nh - top - bottom);
        if shown_w > 0.0 && shown_h > 0.0 && clip.iter().any(|v| *v > 0.0) {
            let (sx, sy) = (
                frame.width.to_pt() / shown_w,
                frame.height.to_pt() / shown_h,
            );
            settings.mask = Some(Frame::from_pt(-left * sx, -top * sy, nw * sx, nh * sy));
        }
    }
    if let Some(value) = g.instant_alpha.as_deref() {
        let scale = desk_model::AlphaSeed::SCALE;
        settings.alpha = value
            .split(',')
            .filter_map(|seed| {
                let numbers: Vec<u16> = seed
                    .split_whitespace()
                    .map(|n| n.parse().ok())
                    .collect::<Option<_>>()?;
                let &[x, y, tolerance] = numbers.as_slice() else {
                    return None;
                };
                Some(desk_model::AlphaSeed {
                    x: x.min(scale),
                    y: y.min(scale),
                    tolerance: tolerance.min(100) as u8,
                })
            })
            // Against hostile files.
            .take(256)
            .collect();
    }
    if let Some(value) = g.alpha_kept.as_deref() {
        settings.alpha_kept = alpha_kept(value);
    }
    let unit = |v: f64| v.round().clamp(-100.0, 100.0) as i8;
    let numbers: Option<Vec<f64>> = g.image_adjust.as_deref().and_then(|v| {
        v.split_whitespace()
            .map(|n| n.parse::<f64>().ok().filter(|n| n.is_finite()))
            .collect()
    });
    match numbers.as_deref() {
        Some(
            &[
                brightness,
                contrast,
                saturation,
                exposure,
                temperature,
                tint,
            ],
        ) => {
            settings.adjust = desk_model::Adjustments {
                brightness: unit(brightness),
                contrast: unit(contrast),
                saturation: unit(saturation),
                exposure: unit(exposure),
                temperature: unit(temperature),
                tint: unit(tint),
                ..desk_model::Adjustments::default()
            };
        }
        _ => {
            settings.adjust.brightness = g.luminance.map_or(0, unit);
            settings.adjust.contrast = g.contrast.map_or(0, unit);
        }
    }
    let number = |v: &str| v.parse::<f64>().ok().filter(|n| n.is_finite());
    if let Some(sharpness) = g.image_sharpness.as_deref().and_then(number) {
        settings.adjust.sharpness = unit(sharpness);
    }
    let levels: Option<Vec<f64>> = g
        .image_levels
        .as_deref()
        .and_then(|v| v.split_whitespace().map(number).collect());
    if let Some(&[black, white]) = levels.as_deref() {
        // A black of 255 leaves no room for white: the most is 254, and
        // white is above it.
        let black = black.round().clamp(0.0, 254.0) as u8;
        let white = white.round().clamp(0.0, 255.0) as u8;
        settings.adjust.black = black;
        settings.adjust.white = white.max(black + 1);
    }
    // The middle is where the gamma has it between the two others.
    settings
        .adjust
        .set_gamma(g.gamma.map_or(1.0, |gamma| (gamma / 100.0) as f32));
    let tone: Option<Vec<f64>> = g
        .image_tone
        .as_deref()
        .and_then(|v| v.split_whitespace().map(number).collect());
    if let Some(&[highlights, shadows, denoise]) = tone.as_deref() {
        let part = |v: f64| v.round().clamp(0.0, 100.0) as u8;
        settings.adjust.highlights = part(highlights);
        settings.adjust.shadows = part(shadows);
        settings.adjust.denoise = part(denoise);
    }
    let enhance: Option<Vec<f64>> = g
        .image_enhance
        .as_deref()
        .and_then(|v| v.split_whitespace().map(number).collect());
    if let Some(&[exposure, saturation]) = enhance.as_deref() {
        settings.adjust.enhance = Some((unit(exposure), unit(saturation)));
    }
    settings
}

/// A shape of Desk that ODF has no element for, as a custom shape that
/// other programs draw by its path, with its settings for Desk (OBJ-11).
fn parametric_shape(shape: &Shape, w: f64, h: f64) -> odf::DrawKind {
    use desk_model::PathSegment;
    // The path in the unit of the frame, so that its points come back on
    // the same place however many times the file is saved.
    let n = |v: f64| format!("{}", (v * 1000.0).round() as i64);
    let path: Vec<String> = shape
        .outline(w, h)
        .into_iter()
        .map(|segment| match segment {
            PathSegment::Move(x, y) => format!("M {} {}", n(x), n(y)),
            PathSegment::Line(x, y) => format!("L {} {}", n(x), n(y)),
            PathSegment::Curve(ax, ay, bx, by, cx, cy) => format!(
                "C {} {} {} {} {} {}",
                n(ax),
                n(ay),
                n(bx),
                n(by),
                n(cx),
                n(cy)
            ),
            PathSegment::Close => "Z".to_owned(),
        })
        .chain(["N".to_owned()])
        .collect();
    let settings = match *shape {
        Shape::Star { points, inner } => format!("star {points} {inner}"),
        Shape::RegularPolygon { sides } => format!("polygon {sides}"),
        Shape::Arrow { double, head, tail } => {
            format!(
                "{} {head} {tail}",
                if double { "double-arrow" } else { "arrow" }
            )
        }
        Shape::Balloon {
            radius,
            body: (left, top, right, bottom),
            tip: (x, y),
            base,
        } => {
            let radius = radius.to_pt();
            format!("balloon {radius} {left} {top} {right} {bottom} {x} {y} {base}")
        }
        Shape::Path { closed, .. } => {
            format!("path {}", if closed { "closed" } else { "open" })
        }
        // docs/odf-extensions.md: desk:shape (W113).
        Shape::Compound(_) => "path compound".to_owned(),
        _ => String::new(),
    };
    odf::DrawKind::CustomShape {
        shape: "non-primitive".into(),
        view_box: Some((0.0, 0.0, (w * 1000.0).round(), (h * 1000.0).round())),
        path: Some(path.join(" ")),
        desk_shape: Some(settings),
    }
}

/// A piece of a path: a command or a number.
#[derive(Clone, Copy, Debug, PartialEq)]
enum PathToken {
    Command(char),
    Number(f64),
}

/// The commands and the numbers of a path. A sign or a second point starts
/// another number, and nothing has to stand between a number and a command:
/// `M0 0L10-5.5.5Z` is `M 0 0 L 10 -5.5 .5 Z`. None when there is anything
/// else in it, such as an equation.
fn path_tokens(path: &str) -> Option<Vec<PathToken>> {
    let bytes = path.as_bytes();
    let mut tokens = Vec::new();
    let mut i = 0;
    while let Some(&byte) = bytes.get(i) {
        match byte {
            b',' => i += 1,
            _ if byte.is_ascii_whitespace() => i += 1,
            _ if byte.is_ascii_alphabetic() => {
                tokens.push(PathToken::Command(char::from(byte)));
                i += 1;
            }
            _ => {
                let start = i;
                let digits = |mut i: usize| {
                    while bytes.get(i).is_some_and(u8::is_ascii_digit) {
                        i += 1;
                    }
                    i
                };
                let sign = |i: usize| i + usize::from(matches!(bytes.get(i), Some(b'+' | b'-')));
                i = digits(sign(i));
                if bytes.get(i) == Some(&b'.') {
                    i = digits(i + 1);
                }
                if matches!(bytes.get(i), Some(b'e' | b'E')) {
                    let power = sign(i + 1);
                    // An `e` with no digits is no power.
                    if digits(power) > power {
                        i = digits(power);
                    }
                }
                let number: f64 = path.get(start..i)?.parse().ok()?;
                if !number.is_finite() {
                    return None;
                }
                tokens.push(PathToken::Number(number));
            }
        }
    }
    Some(tokens)
}

/// A shape drawn with the pen from a `draw:enhanced-path` in the units
/// of its view box, or none when the path is not one of plain numbers in
/// `M`, `L`, `C` and `Z`, or has fewer than two points (OBJ-09).
pub(crate) fn path_shape(path: &str, view_box: Option<(f64, f64, f64, f64)>) -> Option<Shape> {
    let tokens = path_tokens(path)?;
    let mut flat: Vec<(char, Vec<f64>)> = Vec::new();
    let mut i = 0;
    while i < tokens.len() {
        let PathToken::Command(command) = tokens[i] else {
            return None;
        };
        i += 1;
        let count = match command {
            'M' | 'L' => 2,
            'C' => 6,
            'Z' | 'N' | 'F' | 'S' => 0,
            _ => return None,
        };
        // A command repeats while numbers follow it.
        loop {
            let values: Vec<f64> = tokens
                .get(i..i + count)?
                .iter()
                .map(|token| match token {
                    PathToken::Number(number) => Some(*number),
                    PathToken::Command(_) => None,
                })
                .collect::<Option<_>>()?;
            i += count;
            flat.push((command, values));
            if count == 0 || !matches!(tokens.get(i), Some(PathToken::Number(_))) {
                break;
            }
        }
    }
    // The view box, or the box of the points.
    let all = || {
        flat.iter()
            .flat_map(|(_, v)| v.as_chunks::<2>().0.iter().copied())
    };
    let (x0, y0, w, h) = view_box.unwrap_or_else(|| {
        let (mut x0, mut y0, mut x1, mut y1) = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
        for [x, y] in all() {
            (x0, y0, x1, y1) = (x0.min(x), y0.min(y), x1.max(x), y1.max(y));
        }
        (x0, y0, x1 - x0, y1 - y0)
    });
    let scale = f64::from(POLYGON_SCALE);
    let at = |x: f64, y: f64| {
        let part = |v: f64, origin: f64, size: f64| {
            if size > 0.0 {
                ((v - origin) / size * scale).round() as i32
            } else {
                0
            }
        };
        (part(x, x0, w), part(y, y0, h))
    };
    // Each part, with whether it is closed.
    let mut parts: Vec<(Vec<desk_model::PathPoint>, bool)> = vec![(Vec::new(), false)];
    for (command, v) in &flat {
        // A part drawn on after it closed starts again where it started.
        if *command != 'M'
            && *command != 'Z'
            && let Some((points, true)) = parts.last()
        {
            let start = points
                .first()
                .map(|p| desk_model::PathPoint::corner(p.at.0, p.at.1));
            parts.push((start.into_iter().collect(), false));
        }
        if parts.len() > desk_model::MAX_SHAPE_PARTS {
            break;
        }
        let (points, closed) = parts.last_mut()?;
        match command {
            'M' if !points.is_empty() => {
                // Another part starts (W113).
                let (x, y) = at(v[0], v[1]);
                parts.push((vec![desk_model::PathPoint::corner(x, y)], false));
            }
            'M' | 'L' => {
                let (x, y) = at(v[0], v[1]);
                points.push(desk_model::PathPoint::corner(x, y));
            }
            'C' => {
                // A handle on its point is no handle: a corner.
                let handle = |p: (i32, i32), of: (i32, i32)| (p != of).then_some(p);
                let last = points.last_mut()?;
                last.after = handle(at(v[0], v[1]), last.at);
                let to = at(v[4], v[5]);
                points.push(desk_model::PathPoint {
                    at: to,
                    before: handle(at(v[2], v[3]), to),
                    after: None,
                });
            }
            'Z' => *closed = true,
            _ => {}
        }
    }
    for (points, closed) in &mut parts {
        // A closed path that ends where it starts ends on its first point.
        if *closed
            && points.len() > 1
            && points.first().map(|p| p.at) == points.last().map(|p| p.at)
        {
            let last = points.pop()?;
            if let Some(first) = points.first_mut() {
                first.before = last.before;
            }
        }
    }
    parts.retain(|(points, _)| points.len() >= 2);
    // One part is a shape drawn with the pen.
    if parts.len() > 1 {
        return Some(Shape::Compound(
            parts
                .into_iter()
                .take(desk_model::MAX_SHAPE_PARTS)
                .map(|(points, closed)| desk_model::PathPart {
                    points: points.into(),
                    closed,
                })
                .collect(),
        ));
    }
    let (points, closed) = parts.into_iter().next()?;
    Some(Shape::Path {
        points: points.into(),
        closed,
    })
}

/// The shape that `desk:shape` gives, or none when it is not one.
fn desk_shape_of(settings: &str) -> Option<Shape> {
    let mut words = settings.split_whitespace();
    let kind = words.next()?;
    let numbers: Vec<f64> = words.map(str::parse).collect::<Result<_, _>>().ok()?;
    let count = |v: f64| v.clamp(3.0, f64::from(desk_model::MAX_SHAPE_SIDES)) as u8;
    let part = |v: f64| v.clamp(0.0, f64::from(POLYGON_SCALE)) as u16;
    let balloon =
        |radius: f64, [left, top, right, bottom]: [f64; 4], tip: (f64, f64), base| Shape::Balloon {
            radius: Length::from_pt(radius.clamp(0.0, 10_000.0)),
            body: (part(left), part(top), part(right), part(bottom)),
            tip: (part(tip.0), part(tip.1)),
            base: part(base),
        };
    Some(match (kind, &numbers[..]) {
        ("star", &[points, inner]) => Shape::Star {
            points: count(points),
            inner: part(inner),
        },
        ("polygon", &[sides]) => Shape::RegularPolygon {
            sides: count(sides),
        },
        ("arrow" | "double-arrow", &[head, tail]) => Shape::Arrow {
            double: kind == "double-arrow",
            head: part(head),
            tail: part(tail),
        },
        // As Desk wrote it before B-114: the tail below, a sixth of the
        // width wide.
        ("balloon", &[radius, bottom, x]) => balloon(
            radius,
            [0.0, 0.0, f64::from(POLYGON_SCALE), bottom],
            (x, f64::from(POLYGON_SCALE)),
            1_667.0,
        ),
        ("balloon", &[radius, left, top, right, bottom, x, y, base]) => {
            balloon(radius, [left, top, right, bottom], (x, y), base)
        }
        _ => return None,
    })
}

/// A predefined shape of other programs, as near as Desk has one.
fn custom_shape(shape: &str) -> Shape {
    let s = POLYGON_SCALE;
    let polygon = |points: &[(i32, i32)]| Shape::Polygon(Arc::from(points));
    match shape {
        "ellipse" | "circle" => Shape::Ellipse,
        "round-rectangle" | "round-square" => Shape::RoundedRectangle {
            radius: Length::from_points(9),
        },
        "isosceles-triangle" => Shape::triangle(),
        "star4" | "star5" | "star6" | "star8" | "star12" | "star24" => Shape::Star {
            points: shape[4..].parse().unwrap_or(5),
            inner: if shape == "star5" { 3_820 } else { 5_000 },
        },
        "octagon" => Shape::RegularPolygon { sides: 8 },
        "right-arrow" => Shape::arrow(false),
        "left-right-arrow" => Shape::arrow(true),
        "round-rectangular-callout" => Shape::balloon(true),
        "rectangular-callout" => Shape::balloon(false),
        "right-triangle" => polygon(&[(0, 0), (s, s), (0, s)]),
        "diamond" => polygon(&[(s / 2, 0), (s, s / 2), (s / 2, s), (0, s / 2)]),
        "pentagon" => polygon(&[(s / 2, 0), (s, 3_820), (8_090, s), (1_910, s), (0, 3_820)]),
        "hexagon" => polygon(&[
            (2_500, 0),
            (7_500, 0),
            (s, s / 2),
            (7_500, s),
            (2_500, s),
            (0, s / 2),
        ]),
        _ => Shape::Rectangle,
    }
}

/// The size and the place that a file gives a picture of a gallery.
fn gallery_place(image: &odf::GalleryImage) -> desk_model::ImagePlace {
    let whole = desk_model::ImagePlace::default();
    let most = f64::from(desk_model::ImagePlace::MOST);
    let part =
        |at: Option<f64>| (at.unwrap_or(0.0).clamp(-1_000.0, 1_000.0) * 100.0).round() as i32;
    desk_model::ImagePlace {
        scale: image
            .scale
            .map_or(whole.scale, |scale| scale.round().clamp(0.0, most) as u16),
        x: part(image.x),
        y: part(image.y),
    }
}

/// Reads a paragraph of the text of an object, whose lists start again as
/// the restarts of its text say.
pub(super) type ReadParagraph<'a> = dyn FnMut(
        &mut Document,
        &odf::Paragraph,
        &mut super::ListRestarts,
    ) -> Result<Paragraph, FilterError>
    + 'a;

/// The paragraphs of a text of an object, with its lists (S092).
fn story(
    document: &mut Document,
    text: &[odf::Paragraph],
    paragraph: &mut ReadParagraph<'_>,
) -> Result<Vec<Paragraph>, FilterError> {
    let mut restarts = super::ListRestarts::default();
    text.iter()
        .map(|p| paragraph(document, p, &mut restarts))
        .collect()
}

/// The kind of an object, or none when Desk cannot hold it, as a picture
/// that it cannot read.
fn kind(
    source: &Source<'_>,
    document: &mut Document,
    object: &odf::DrawObject,
    paragraph: &mut ReadParagraph<'_>,
    padding: Option<odf::Length>,
    setup: &PageSetup,
    depth: usize,
) -> Result<Option<ObjectKind>, FilterError> {
    Ok(Some(match &object.kind {
        odf::DrawKind::Rect { corner_radius } => ObjectKind::Shape(match corner_radius {
            Some(r) if r.0 > 0.0 => Shape::RoundedRectangle { radius: length(*r) },
            _ => Shape::Rectangle,
        }),
        odf::DrawKind::Ellipse => ObjectKind::Shape(Shape::Ellipse),
        odf::DrawKind::Line { x1, y1, x2, y2 } => {
            let (left, right) = if x1.0 <= x2.0 {
                ((x1, y1), (x2, y2))
            } else {
                ((x2, y2), (x1, y1))
            };
            ObjectKind::Shape(Shape::Line {
                rising: left.1.0 > right.1.0,
            })
        }
        odf::DrawKind::Connector { .. } => {
            let Some((_, line)) = connector_line(object) else {
                return Ok(None);
            };
            ObjectKind::Shape(Shape::Connection(line))
        }
        odf::DrawKind::Polygon { points, view_box } => {
            let (x, y, w, h) = view_box.unwrap_or_else(|| {
                let xs = points.iter().map(|p| p.0);
                let ys = points.iter().map(|p| p.1);
                let (x0, x1) = (
                    xs.clone().fold(f64::MAX, f64::min),
                    xs.fold(f64::MIN, f64::max),
                );
                let (y0, y1) = (
                    ys.clone().fold(f64::MAX, f64::min),
                    ys.fold(f64::MIN, f64::max),
                );
                (x0, y0, x1 - x0, y1 - y0)
            });
            let scale = f64::from(POLYGON_SCALE);
            let points: Vec<(i32, i32)> = points
                .iter()
                .map(|&(px, py)| {
                    let at = |v: f64, origin: f64, size: f64| {
                        if size > 0.0 {
                            ((v - origin) / size * scale).round() as i32
                        } else {
                            0
                        }
                    };
                    (at(px, x, w), at(py, y, h))
                })
                .collect();
            if points.len() < 3 {
                return Ok(None);
            }
            ObjectKind::Shape(Shape::Polygon(Arc::from(points)))
        }
        odf::DrawKind::CustomShape {
            shape,
            desk_shape,
            view_box,
            path,
        } => {
            let drawn = || path.as_deref().and_then(|p| path_shape(p, *view_box));
            ObjectKind::Shape(match desk_shape.as_deref() {
                Some(s) if s.starts_with("path") => drawn().unwrap_or(Shape::Rectangle),
                Some(s) => desk_shape_of(s).unwrap_or_else(|| custom_shape(shape)),
                // A shape that other programs drew by its path.
                None if shape == "non-primitive" => drawn().unwrap_or(Shape::Rectangle),
                None => custom_shape(shape),
            })
        }
        odf::DrawKind::Image {
            href,
            fallback,
            file_name,
            ..
        } => {
            let read = |href: &str| {
                let (path, bytes) = source.file(href)?;
                crate::picture::picture_of(path, bytes, MAX_SIDE)
            };
            // The second picture stands for the first when Desk cannot
            // read that one (W108).
            let Some(mut picture) = read(href).or_else(|| fallback.as_deref().and_then(read))
            else {
                return Ok(None);
            };
            picture.name = file_name.as_deref().and_then(desk_model::file_name);
            if let Some(fallback) = fallback {
                for path in [href, fallback] {
                    crate::picture::note_stands_for(path, &picture);
                }
            }
            ObjectKind::Image(picture)
        }
        odf::DrawKind::Gallery {
            shown,
            each_caption,
            images,
            ..
        } => {
            // docs/odf-extensions.md: desk:gallery (W111).
            let mut built = Vec::with_capacity(images.len());
            // The picture shown among those Desk reads: the first when it
            // cannot read that one.
            let mut kept_shown = 0;
            for (at, image) in images.iter().enumerate() {
                let Some(mut picture) = source
                    .file(&image.href)
                    .and_then(|(p, bytes)| crate::picture::picture_of(p, bytes, MAX_SIDE))
                else {
                    continue;
                };
                picture.name = image.file_name.as_deref().and_then(desk_model::file_name);
                let caption = story(document, &image.caption, paragraph)?;
                if at == *shown {
                    kept_shown = built.len();
                }
                built.push(desk_model::GalleryImage {
                    picture,
                    description: image.description.clone(),
                    caption: Arc::from(caption),
                    place: gallery_place(image),
                });
            }
            let gallery = desk_model::Gallery {
                shown: kept_shown,
                images: Arc::from(built),
                each_caption: *each_caption,
            };
            ObjectKind::Gallery(Arc::new(gallery))
        }
        odf::DrawKind::Media {
            href,
            params,
            poster,
            start,
            stop,
            poster_time,
            repeat,
            duration,
            description,
            file_name,
            ..
        } => {
            let file = |href: &str| source.file(href).map(|(_, bytes)| bytes);
            // A 3D model is kept as a movie is, of its own media type
            // (W116).
            if let Some(mut model) = file(href).and_then(Model3d::from_bytes) {
                let param = |name: &str| {
                    params
                        .iter()
                        .find(|(n, _)| n.eq_ignore_ascii_case(name))
                        .and_then(|(_, v)| v.trim().parse::<f64>().ok())
                        .filter(|v| v.is_finite())
                        .map_or(0, |v| (v * 100.0).round().clamp(-1e6, 1e6) as i32)
                };
                model = model
                    .turned(param("Yaw"), param("Pitch"))
                    .rolled(param("Roll"));
                model.description = description.as_deref().map(Arc::from);
                model.name = file_name.as_deref().and_then(desk_model::file_name);
                return Ok(Some(ObjectKind::Model(model)));
            }
            let Some(mut media) = file(href).and_then(Media::from_bytes) else {
                if file(href).is_some() {
                    crate::picture::note_unread(href);
                }
                return Ok(None);
            };
            media.poster = poster.as_deref().and_then(|path| {
                file(path).and_then(|bytes| crate::picture::picture_of(path, bytes, MAX_SIDE))
            });
            let param = |name: &str| {
                params
                    .iter()
                    .find(|(n, _)| n.eq_ignore_ascii_case(name))
                    .map(|(_, v)| v.as_str())
            };
            let millis = |seconds: &Option<String>| {
                seconds
                    .as_deref()
                    .and_then(|s| s.trim().parse::<f64>().ok())
                    .filter(|s| s.is_finite() && *s >= 0.0)
                    .map(|s| (s * 1000.0).round().min(f64::from(u32::MAX)) as u32)
            };
            media.start = millis(start).unwrap_or(0);
            media.stop = millis(stop);
            media.poster_time = millis(poster_time).unwrap_or(0);
            media.duration = millis(duration);
            media.repeat = match (repeat.as_deref(), param("Loop")) {
                (Some("loop"), _) => Repeat::Loop,
                (Some("back-and-forth"), _) => Repeat::BackAndForth,
                (Some(_), _) => Repeat::None,
                (None, Some("true")) => Repeat::Loop,
                _ => Repeat::None,
            };
            // Other programs keep the volume in decibels.
            let decibels = param("VolumeDB").and_then(|v| v.trim().parse::<f64>().ok());
            media.volume = match (param("Mute"), decibels) {
                (Some("true"), _) => 0,
                (_, Some(db)) if db.is_finite() => {
                    (10f64.powf(db / 20.0) * 100.0).round().clamp(0.0, 100.0) as u8
                }
                _ => 100,
            };
            media.description = description.as_deref().map(Arc::from);
            media.name = file_name.as_deref().and_then(desk_model::file_name);
            ObjectKind::Media(media)
        }
        odf::DrawKind::TextBox {
            paragraphs, thread, ..
        } => {
            let mut built = story(document, paragraphs, paragraph)?;
            // The objects in its lines (W106).
            import_text_objects(
                source,
                document,
                paragraphs,
                &mut built,
                paragraph,
                depth + 1,
            )?;
            if built.is_empty() {
                let style = document.styles().default_paragraph();
                built.push(Paragraph::new(document.new_id(), style));
            }
            ObjectKind::TextBox(TextBox {
                thread: *thread,
                ..TextBox::new(Arc::from(built), padding.map_or(Length::ZERO, length))
            })
        }
        odf::DrawKind::Table(table) => {
            let mut built = super::tables::import_table(source, table);
            let styles = document.table_styles();
            let style = table
                .template
                .as_deref()
                .and_then(|name| styles.by_name(name));
            built.follows = style.map(|style| style.id.nonzero());
            // The other programs write the height of every row of a sheet
            // or a slide, also of those that grow.
            if table.desk.is_none() && !document.is_presentation() && !document.is_spreadsheet() {
                built.options.fixed_rows = super::tables::keeps_heights(source, table);
            }
            super::comments::import_cell_comments(document, &mut built, table)?;
            import_cell_texts(source, document, &mut built, table, paragraph)?;
            import_cell_objects(source, document, &mut built, table, paragraph, depth)?;
            ObjectKind::Table(Arc::new(built))
        }
        odf::DrawKind::Object { href, desk, latex } => {
            // An equation (W104).
            if let Some(mathml) = source.formula(href) {
                return Ok(Some(ObjectKind::Equation(Arc::new(desk_model::Equation {
                    mathml: mathml.into(),
                    latex: latex.as_deref().map(Arc::from),
                }))));
            }
            let chart = source.chart(href);
            match super::tables::import_chart(desk.as_deref(), chart) {
                Some(mut chart) => {
                    chart.read_pictures(|at| {
                        let image = source.fill_image(&chart_picture(href, at))?;
                        super::tables::picture_at(source, &image.href)
                    });
                    ObjectKind::Chart(Arc::new(chart))
                }
                None => return Ok(None),
            }
        }
        odf::DrawKind::Group(objects) => {
            let mut children = Vec::new();
            // The shapes by id, which the connectors beside them join.
            let mut shapes: HashMap<&str, NodeId> = HashMap::new();
            if depth < 16 {
                for child in objects {
                    if let Some(object) =
                        import_one(source, document, child, None, setup, paragraph, depth + 1)?
                    {
                        let child = captioned_inner(child).unwrap_or(child);
                        if let Some(id) = &child.id {
                            shapes.insert(id, object.id);
                        }
                        children.push((child, object));
                    }
                }
            }
            if children.is_empty() {
                return Ok(None);
            }
            join_connectors(&mut children, &shapes);
            ObjectKind::Group(children.into_iter().map(|(_, object)| object).collect())
        }
    }))
}

/// The line of a connector, as it joins nothing yet, with its frame, or
/// none for another object.
fn connector_line(object: &odf::DrawObject) -> Option<(Frame, desk_model::Connection)> {
    let odf::DrawKind::Connector {
        x1,
        y1,
        x2,
        y2,
        line_type,
        bend,
        slide,
        offsets,
        path,
        ..
    } = &object.kind
    else {
        return None;
    };
    let (from, to) = ((x1.0, y1.0), (x2.0, y2.0));
    let mut line = desk_model::Connection {
        bend: bend.map_or(Length::ZERO, length),
        slide: slide.map_or(Length::ZERO, length),
        start_offset: offsets[0].map_or(Length::ZERO, length).max(Length::ZERO),
        end_offset: offsets[1].map_or(Length::ZERO, length).max(Length::ZERO),
        ..desk_model::Connection::default()
    };
    match line_type.as_deref() {
        Some("curve") => line.kind = ConnectionKind::Curved,
        // What ODF takes a connector for when it says no type.
        None | Some("standard") => {
            let turn = path.as_deref().and_then(|p| corner_turn(p, from, to));
            line = match turn {
                Some((down, Turns::Three(pulled))) => desk_model::Connection {
                    kind: ConnectionKind::Corner { down },
                    bend: bend.map_or(Length::from_pt(pulled), length),
                    ..line
                },
                Some((down, Turns::Four(first, last))) => desk_model::Connection {
                    kind: ConnectionKind::Corner { down },
                    outs: Some((Length::from_pt(first), Length::from_pt(last))),
                    ..line
                },
                None => line.of_kind(ConnectionKind::Corner { down: false }, from, to),
            };
        }
        _ => (line.bend, line.slide) = (Length::ZERO, Length::ZERO),
    }
    Some(line.between(from, to))
}

/// Where the path of a connector with corners turns, in points to the right
/// or down the page.
enum Turns {
    /// How far from halfway between its ends it turns for the first time.
    Three(f64),
    /// Of a path in four pieces, how far from its start it turns for the
    /// first time, and from its end for the last one.
    Four(f64, f64),
}

/// Whether the path of a connector with corners leaves its start going down
/// the page, and where it turns. None for a path of anything but straight
/// pieces.
fn corner_turn(path: &str, from: (f64, f64), to: (f64, f64)) -> Option<(bool, Turns)> {
    let mut tokens = path_tokens(path)?.into_iter().peekable();
    let mut points: Vec<(f64, f64)> = Vec::new();
    while let Some(token) = tokens.next() {
        let PathToken::Command(command) = token else {
            return None;
        };
        while let Some(PathToken::Number(first)) = tokens.peek().copied() {
            tokens.next();
            let (x, y) = points.last().copied().unwrap_or_default();
            let (dx, dy) = if command.is_ascii_lowercase() {
                (x, y)
            } else {
                (0.0, 0.0)
            };
            points.push(match command.to_ascii_uppercase() {
                'H' => (dx + first, y),
                'V' => (x, dy + first),
                'M' | 'L' => {
                    let Some(PathToken::Number(second)) = tokens.next() else {
                        return None;
                    };
                    (dx + first, dy + second)
                }
                _ => return None,
            });
        }
    }
    let (&start, &end) = (points.first()?, points.last()?);
    let turn = *points.iter().find(|p| **p != start)?;
    let down = (turn.1 - start.1).abs() > (turn.0 - start.0).abs();
    // The units of the path, by the longer side of it.
    let (width, height) = (end.0 - start.0, end.1 - start.1);
    let unit = if width.abs() > height.abs() {
        (to.0 - from.0) / width
    } else {
        (to.1 - from.1) / height
    };
    points.dedup();
    let along = |(x, y): (f64, f64), down: bool| if down { y } else { x };
    let turns = |at: usize, down| along(points[at], down) == along(points[at + 1], down);
    if points.len() == 5 && turns(0, !down) && turns(1, down) && turns(2, !down) && turns(3, down) {
        let first = (along(turn, down) - along(start, down)) * unit;
        let last = (along(points[3], !down) - along(end, !down)) * unit;
        let finite = first.is_finite() && last.is_finite();
        return finite.then_some((down, Turns::Four(first, last)));
    }
    let halfway = (along(start, down) + along(end, down)) / 2.0;
    let pulled = (along(turn, down) - halfway) * unit;
    // A path is in whole units, a hundredth of a point or of a millimetre
    // long: a turn as near halfway as that is halfway.
    let pulled = if pulled.abs() < 0.03 { 0.0 } else { pulled };
    pulled.is_finite().then_some((down, Turns::Three(pulled)))
}

/// The rotation of a group, in hundredths of a degree, and whether it is
/// flipped across and down, as `desk:turn` says them.
fn group_turn(value: &str) -> Option<(i32, bool, bool)> {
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
fn placement(object: &odf::DrawObject) -> (f64, f64, f64, f64, i32) {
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

/// The object styles of a file of Desk, as graphic styles that name the
/// kind of object they are for (MOD-04). They take the place of those of
/// the document; a style of the library keeps its identifier. A file with
/// none leaves the document with its own.
fn import_object_styles(source: &Source<'_>, document: &mut Document) -> Result<(), FilterError> {
    let mut styles = desk_model::ObjectStyles::default();
    let mut defaults = Vec::new();
    for style in source
        .styles
        .iter()
        .filter(|s| s.family == odf::Family::Graphic)
    {
        let g = &style.properties.graphic;
        let Some(kind) = g
            .object_style
            .as_deref()
            .and_then(desk_model::ObjectStyleKind::from_name)
        else {
            continue;
        };
        let name = style.shown_name();
        if styles.by_name(kind, name).is_some() {
            continue;
        }
        let id = match document.object_styles().by_name(kind, name) {
            Some(own) if styles.get(own.id).is_none() => own.id,
            _ => document.new_id(),
        };
        styles.insert(desk_model::ObjectStyle {
            id,
            name: name.into(),
            kind,
            graphic: model_look(source, g),
            text: (kind.has_text() && g.padding.is_some())
                .then(|| object_text(source, document, style).into()),
        });
        if g.default_object_style == Some(true) {
            defaults.push(id);
            if kind == desk_model::ObjectStyleKind::TextBox && g.wrap.is_some() {
                styles.set_text_box_wrap(model_wrap(g, by_desk(source)));
            }
        }
    }
    if styles.is_empty() {
        return Ok(());
    }
    // A file of a Desk with no movie styles keeps those of the library.
    for kind in desk_model::ObjectStyleKind::ALL {
        if styles.default_for(kind).is_none() {
            for style in document.object_styles().of_kind(kind) {
                styles.insert(style.clone());
            }
        }
    }
    for id in defaults {
        styles.set_default(id);
    }
    document.apply(desk_model::Op::SetObjectStyles { styles })?;
    Ok(())
}

/// How an object style of a file of Desk sets the text of a shape or a text
/// box (PXV-10, B-300).
fn object_text(
    source: &Source<'_>,
    document: &Document,
    style: &odf::Style,
) -> desk_model::ObjectText {
    let g = &style.properties.graphic;
    let paragraph_style = g.text_box_paragraph_style.as_deref().and_then(|name| {
        let shown = source
            .styles
            .iter()
            .find(|s| s.family == odf::Family::Paragraph && s.name == name)
            .map_or(name, odf::Style::shown_name);
        document
            .styles()
            .by_name(desk_model::StyleFamily::Paragraph, shown)
            .map(desk_model::Style::id)
    });
    let text = &style.properties.text;
    desk_model::ObjectText {
        inset: g.padding.map_or(Length::ZERO, length),
        vertical: match g.textarea_vertical_align.as_deref() {
            Some("middle") => VerticalAlignment::Middle,
            Some("bottom") => VerticalAlignment::Bottom,
            _ => VerticalAlignment::Top,
        },
        paragraph_style,
        paragraph: para_attrs(&style.properties.paragraph, text),
        character: char_attrs(source, text, 12.0),
    }
}

/// Whether Desk wrote the document, whose `dynamic` wrap is Automatic.
fn by_desk(source: &Source<'_>) -> bool {
    source
        .meta
        .generator
        .as_deref()
        .is_some_and(|g| g.starts_with("Desk/"))
}

/// How the body goes around an object, from its graphic properties. The
/// `dynamic` wrap is Automatic in a document of Desk, and on both sides
/// in another, whose Optimal wrap chooses by the room beside it and not
/// by its width as Automatic does (B-085).
fn model_wrap(g: &odf::GraphicProperties, desk: bool) -> Wrap {
    match (g.wrap.as_deref(), g.run_through.as_deref()) {
        (Some("none"), _) => Wrap::AboveAndBelow,
        (Some("left"), _) => Wrap::Left,
        (Some("right"), _) => Wrap::Right,
        (Some("biggest"), _) => Wrap::Largest,
        // The wrap of ODF that chooses its sides, as Automatic (B-085).
        (Some("dynamic"), _) if desk => Wrap::Automatic,
        (Some("run-through"), Some("background")) => Wrap::Behind,
        (Some("run-through"), _) => Wrap::Through,
        _ => Wrap::Both,
    }
}

/// The wrap of an object as ODF writes it, and whether the object is in
/// front of or behind the text it runs through.
fn odf_wrap(wrap: Wrap) -> (&'static str, Option<&'static str>) {
    match wrap {
        Wrap::Both => ("parallel", None),
        Wrap::Largest => ("biggest", None),
        Wrap::Left => ("left", None),
        Wrap::Right => ("right", None),
        Wrap::AboveAndBelow => ("none", None),
        Wrap::Through => ("run-through", Some("foreground")),
        Wrap::Behind => ("run-through", Some("background")),
        Wrap::Automatic => ("dynamic", None),
    }
}

/// The object style that an object of a file of Desk took: the parent of
/// its graphic style, by its kind and name.
fn object_style_of(
    source: &Source<'_>,
    document: &Document,
    name: Option<&str>,
) -> Option<desk_model::StyleId> {
    let find = |name: &str| source.style(odf::Family::Graphic, name);
    let own = find(name?)?;
    let style = match own.properties.graphic.object_style {
        Some(_) => own,
        None => find(own.parent.as_deref()?)?,
    };
    let kind =
        desk_model::ObjectStyleKind::from_name(style.properties.graphic.object_style.as_deref()?)?;
    document
        .object_styles()
        .by_name(kind, style.shown_name())
        .map(|s| s.id)
}

/// The picture of a `draw:fill-image` of the package, by its name.
pub(super) fn fill_picture(source: &Source<'_>, name: &str) -> Option<desk_model::Picture> {
    let image = source.fill_image(name)?;
    let (path, bytes) = source.file(&image.href)?;
    crate::picture::picture_of(path, bytes, MAX_SIDE)
}

/// The percent of its own size that a picture is repeated at, whole and
/// from 1 to 1000: 100 when a file does not say it.
pub(super) fn percent_of_tile(percent: Option<f64>) -> u16 {
    percent.unwrap_or(100.0).round().clamp(1.0, 1000.0) as u16
}

/// A picture repeated with this width: at its own size, a point for each
/// pixel, when a file gives none, or gives zero as LibreOffice does.
pub(super) fn tile(picture: &desk_model::Picture, width: Option<odf::Length>) -> ImageFill {
    let percent = width
        .filter(|width| width.0 > 0.0)
        .map(|width| width.0 / f64::from(picture.width().max(1)) * 100.0);
    ImageFill::Tile(percent_of_tile(percent))
}

/// The width and the height of a picture that is repeated at another size
/// than its own, which other programs read too.
pub(super) fn tile_size(
    picture: &desk_model::Picture,
    mode: ImageFill,
) -> Option<(odf::Length, odf::Length)> {
    let ImageFill::Tile(percent) = mode else {
        return None;
    };
    let side = |pixels: u32| odf::Length(f64::from(pixels) * f64::from(percent) / 100.0);
    (percent != 100).then(|| (side(picture.width()), side(picture.height())))
}

/// The look of an object or an object style from its graphic
/// properties: its fill, line, reflection, picture frame, shadow and
/// opacity.
fn model_look(source: &Source<'_>, g: &odf::GraphicProperties) -> desk_model::GraphicStyle {
    let mut look = desk_model::GraphicStyle::default();
    let style = &mut look;
    let filled = match g.fill.as_deref() {
        Some("none") => false,
        Some(_) => true,
        None => g.fill_color.is_some(),
    };
    let gradient = g
        .fill_gradient_name
        .as_deref()
        .filter(|_| g.fill.as_deref() == Some("gradient"))
        .and_then(|name| source.gradient(name));
    let image = g
        .fill_image_name
        .as_deref()
        .filter(|_| g.fill.as_deref() == Some("bitmap"))
        .and_then(|name| fill_picture(source, name));
    if let Some(picture) = image {
        let mode = match (g.fill_image_mode.as_deref(), g.repeat.as_deref()) {
            (Some("scale-to-fill"), _) => ImageFill::ScaleToFill,
            (Some("scale-to-fit"), _) => ImageFill::ScaleToFit,
            (_, Some("no-repeat")) => ImageFill::OriginalSize,
            (_, Some("stretch")) => ImageFill::Stretch,
            // ODF repeats a picture unless it says otherwise.
            _ => tile(&picture, g.fill_image_width),
        };
        let tint = g.fill_tint.map(|color| {
            let mut tint = rgba(color);
            tint.a = (g.fill_tint_opacity.unwrap_or(100.0).clamp(0.0, 100.0) * 2.55).round() as u8;
            tint
        });
        style.fill = Some(Fill::Image {
            picture,
            mode,
            tint,
        });
    } else if let Some(gradient) = gradient {
        style.fill = Some(model_gradient(gradient));
    } else if filled && let Some(color) = g.fill_color {
        style.fill = Some(Fill::Color(rgba(color)));
    }
    let stroked = match g.stroke.as_deref() {
        Some("none") => false,
        Some(_) => true,
        None => g.stroke_color.is_some() || g.stroke_width.is_some(),
    };
    if stroked {
        // A width of zero is the thinnest line, a hair.
        let width = g
            .stroke_width
            .map_or(Length::from_pt(1.0), length)
            .max(Length::from_pt(0.5));
        let named = g.stroke_style.as_deref().and_then(BorderStyle::from_name);
        style.stroke = Some(Stroke {
            color: g.stroke_color.map_or(desk_model::Rgba::BLACK, rgba),
            width,
            style: match (g.stroke.as_deref(), named) {
                // An artistic line is solid to other programs: one that
                // made it dashed or took the line away wins (B-044).
                (Some("dash"), None | Some(BorderStyle::Solid | BorderStyle::Artistic(_))) => g
                    .stroke_dash
                    .as_deref()
                    .and_then(|name| source.stroke_dash(name))
                    .map_or(BorderStyle::Dashed, |dash| dash_style(dash, width)),
                (Some("solid"), Some(style @ BorderStyle::Artistic(_))) => style,
                (Some("solid"), _) => BorderStyle::Solid,
                (_, named) => named.unwrap_or_default(),
            },
            start: line_end(g.marker_start.as_deref()),
            end: line_end(g.marker_end.as_deref()),
        });
    }
    style.reflection = g.reflection.map(|r| r.round().clamp(0.0, 100.0) as u8);
    style.frame = g
        .picture_frame
        .as_deref()
        .and_then(desk_model::FrameStyle::from_name)
        .map(|frame_style| desk_model::PictureFrame {
            style: frame_style,
            scale: g
                .picture_frame_scale
                .map_or(100, |s| s.round().clamp(10.0, 400.0) as u16),
        });
    if g.shadow.as_deref() == Some("visible") {
        style.shadow = Some(model_shadow(g));
    }
    if let Some(opacity) = g.opacity {
        style.opacity = opacity.round().clamp(0.0, 100.0) as u8;
    }
    look
}

/// What a chart style at a place among the others has for the folder of a chart.
fn style_folder(place: usize) -> String {
    format!("Style {}", place + 1)
}

/// The look of a chart style of a file at a place among the others, with its
/// pictures.
pub(super) fn chart_look(
    source: &Source<'_>,
    place: usize,
    look: desk_model::chart::Chart,
) -> Option<desk_model::chart::ChartLook> {
    let mut look = look;
    look.read_pictures(|at| {
        let image = source.fill_image(&chart_picture(&style_folder(place), at))?;
        super::tables::picture_at(source, &image.href)
    });
    look.try_into().ok()
}

/// The name of a picture that fills a part of a chart, by the folder of the
/// chart and the place of the picture in it (B-123).
fn chart_picture(href: &str, at: usize) -> String {
    format!(
        "Chart_{}_{at}",
        href.trim_start_matches("./").replace(' ', "_")
    )
}

/// An object of ODF, anchored to a paragraph of the body when it is in
/// one, or none when Desk cannot hold it. `setup` is the page setup that
/// positions measured from the margins need.
fn import_one(
    source: &Source<'_>,
    document: &mut Document,
    object: &odf::DrawObject,
    anchor: Option<NodeId>,
    setup: &PageSetup,
    paragraph: &mut ReadParagraph<'_>,
    depth: usize,
) -> Result<Option<Object>, FilterError> {
    // The frame that Desk writes around an object with a title or a
    // caption (W122).
    if let Some(held) = captioned_held(object) {
        // Frames in frames count toward the depth of texts in objects.
        if depth >= NESTED_TEXT_DEPTH {
            return Ok(None);
        }
        let inner = held.placed(object);
        let Some(mut built) = import_one(
            source,
            document,
            &inner,
            anchor,
            setup,
            paragraph,
            depth + 1,
        )?
        else {
            return Ok(None);
        };
        if matches!(object.kind, odf::DrawKind::TextBox { .. }) {
            // The text goes around the frame, and not around what it holds.
            let g = graphic(source, object.style.as_deref());
            built.wrap_margin = g.margin.map_or(Length::ZERO, length);
            if inner.anchor.as_deref() != Some("as-char") {
                built.wrap = model_wrap(&g, by_desk(source));
            }
        }
        let mut captions = desk_model::Captions::default();
        for (title, shown, paragraphs) in held.captions {
            let read = story(document, paragraphs, paragraph)?;
            let caption = captions.get_mut(title);
            caption.shown = shown;
            caption.paragraphs = Arc::from(read);
        }
        // The object comes before the title when the title is below it.
        captions.title_below = title_after_object(object);
        built.captions = Some(Arc::new(captions));
        return Ok(Some(built));
    }
    let g = graphic(source, object.style.as_deref());
    let Some(mut kind) = kind(source, document, object, paragraph, g.padding, setup, depth)? else {
        return Ok(None);
    };
    if let ObjectKind::TextBox(text) = &mut kind {
        text.vertical = match g.textarea_vertical_align.as_deref() {
            Some("middle") => VerticalAlignment::Middle,
            Some("bottom") => VerticalAlignment::Bottom,
            _ => VerticalAlignment::Top,
        };
        // Not a placeholder, which keeps the size that its layout has.
        text.top_to_bottom = g.writing_mode == Some(odf::WritingMode::TbRl);
        let grows = if text.top_to_bottom {
            g.auto_grow_width
        } else {
            g.auto_grow_height
        };
        text.grows = grows == Some(true) && object.placeholder.is_none();
        text.widens = text.grows && !text.top_to_bottom && g.auto_grow_width == Some(true);
    }
    let (mut x, mut y, w, h, rotation) = placement(object);
    let anchor_type = object.anchor.as_deref().unwrap_or("paragraph");
    let model_anchor = match (anchor_type, anchor) {
        ("page", _) | (_, None) => Anchor::Page(object.anchor_page.unwrap_or(1).max(1) - 1),
        (_, Some(paragraph)) => Anchor::Paragraph(paragraph, desk_model::Pin::START),
    };
    let left = setup.margin_left.to_pt();
    let top = setup.margin_top.to_pt();
    let rel = |r: &Option<String>| r.as_deref().unwrap_or_default().to_owned();
    let (h_rel, v_rel) = (rel(&g.horizontal_rel), rel(&g.vertical_rel));
    match model_anchor {
        Anchor::Page(_) => {
            if h_rel.starts_with("page-content") || h_rel.starts_with("paragraph") {
                x += left;
            }
            if v_rel.starts_with("page-content") {
                y += top;
            }
        }
        // A sheet is not on a page: the model keeps none in a text document.
        Anchor::InText | Anchor::Master(..) | Anchor::Sheet(_) => {}
        Anchor::Paragraph(..) => {
            // From the edge of the paper, or from the margin.
            if !h_rel.starts_with("page") || h_rel.starts_with("page-content") {
                x += left;
            }
        }
    }
    if anchor_type == "as-char" {
        // In the line, until Desk has objects in the text.
        x = left;
        y = 0.0;
    }
    let mut frame = Frame::from_pt(x, y, w, h);
    // A table of the text has the size of its cells.
    if let ObjectKind::Table(table) = &kind
        && (w <= 0.0 || h <= 0.0)
    {
        let height: u32 = (0..table.rows()).map(|r| table.height(r)).sum();
        frame = Frame::from_pt(
            x,
            y,
            f64::from(table.total_width()) / 1000.0,
            f64::from(height) / 1000.0,
        );
    }
    // A group is as large as what it holds.
    if let ObjectKind::Group(children) = &kind {
        frame = desk_model::frame_of_group(children).unwrap_or(frame);
    }
    let mut drawing_rotation = 0;
    // A drawing of Pages 15.4, which other programs see as a group of
    // paths (docs/odf-extensions.md: desk:drawing, W117).
    if let (Some(tools), ObjectKind::Group(children)) = (&object.drawing, &kind)
        && let Some((drawn, turn, drawing)) = drawing_of_group(
            children,
            tools,
            object.animation_duration.as_deref(),
            object.animation_repeat,
        )
    {
        frame = drawn;
        drawing_rotation = turn;
        kind = ObjectKind::Drawing(Arc::new(drawing));
    }
    let mut built = Object::new(document.new_id(), kind, frame);
    built.anchor = model_anchor;
    // On a master page, the pages of the section it shows on (EST-19);
    // the master is set where the master page is read.
    let master_pages = match g.master_pages.as_deref() {
        Some("first") => Some(desk_model::MarginPages::First),
        Some("left") => Some(desk_model::MarginPages::Left),
        _ => None,
    };
    if let Some(pages) = master_pages {
        built.anchor = Anchor::Master(None, pages);
    }
    built.rotation = if matches!(built.kind, ObjectKind::Drawing(_)) {
        drawing_rotation
    } else {
        rotation
    };
    built.style = model_look(source, &g);
    built.object_style = object_style_of(source, document, object.style.as_deref()).filter(|id| {
        document.object_styles().get(*id).map(|s| s.kind)
            == desk_model::ObjectStyleKind::of(&built.kind)
    });
    if let ObjectKind::Image(picture) = &built.kind {
        built.picture = model_picture_settings(&g, picture, frame);
        // What it shows, for screen readers (W163).
        if let odf::DrawKind::Image { description, .. } = &object.kind {
            built.picture.description = description.as_deref().map(Arc::from);
        }
    }
    built.wrap = model_wrap(&g, by_desk(source));
    if anchor_type == "as-char" {
        built.wrap = Wrap::AboveAndBelow;
    }
    built.wrap_margin = g.margin.map_or(Length::ZERO, length);
    built.wrap_threshold = g.wrap_threshold.map_or(Object::WRAP_THRESHOLD, |t| {
        t.round().clamp(0.0, 100.0) as u8
    });
    if g.wrap_contour == Some(true)
        && !matches!(
            built.wrap,
            Wrap::AboveAndBelow | Wrap::Through | Wrap::Behind
        )
    {
        // The outline it was given, or that of the shape.
        built.contour = object
            .contour
            .as_ref()
            .map(|c| Arc::from(c.as_slice()))
            .or_else(|| built.shape_contour());
        if object.contour.is_some() {
            built.contour_parts = object
                .contour_parts
                .iter()
                .map(|p| Arc::from(p.as_slice()))
                .collect();
        }
    }
    built.locked = g.protect.as_deref().is_some_and(|p| p.contains("position"));
    built.origin = object
        .origin
        .as_deref()
        .and_then(|o| u64::from_str_radix(o, 16).ok());
    // Where a click on it goes (W102).
    let link = object.link.as_deref().filter(|l| !l.is_empty());
    built.link = match &object.action {
        Some(action) => super::links::of_action(action, link),
        None => link.map(Arc::from),
    };
    if let Some(keep) = object.keep_proportions {
        built.keep_proportions = keep;
    }
    // A placeholder of a page template (W095).
    built.placeholder = object.placeholder.as_deref().map(|kind| Placeholder {
        kind: if kind == "media" {
            PlaceholderKind::Media
        } else {
            PlaceholderKind::Text
        },
        tag: object.placeholder_tag.as_deref().map(Arc::from),
        filled: object.placeholder_filled,
    });
    // The comments on the object (W149).
    for mut comment in super::comments::object_comments(&object.annotations) {
        let id = document.new_id();
        comment.id = id;
        document.apply(Op::SetComment {
            id,
            comment: Some(comment),
        })?;
        built.comments = built.comments.with(id);
    }
    let mirror = g.mirror.as_deref().unwrap_or_default();
    built.flip_horizontal = mirror.contains("horizontal");
    built.flip_vertical = mirror.contains("vertical");
    if matches!(built.kind, ObjectKind::Group(_))
        && let Some((rotation, across, down)) = object.turn.as_deref().and_then(group_turn)
    {
        built = built.turned_group(rotation, across, down);
    }
    if let odf::DrawKind::Line { x1, y1, x2, y2 } = &object.kind {
        // A line goes from its first point to its second, which keeps
        // its start the start, flipped when it goes left (OBJ-29).
        built.set_line_direction(x2.0 - x1.0, y2.0 - y1.0);
    }
    if built.holds_text() && !object.text.is_empty() && built.text_box().is_none() {
        // The text of a shape, in its middle unless it says otherwise.
        let mut paragraphs = story(document, &object.text, paragraph)?;
        // The objects in its lines (W106).
        import_text_objects(
            source,
            document,
            &object.text,
            &mut paragraphs,
            paragraph,
            depth + 1,
        )?;
        let mut text = TextBox::in_shape(Arc::from(paragraphs));
        if let Some(padding) = g.padding {
            text.inset = length(padding);
        }
        text.vertical = match g.textarea_vertical_align.as_deref() {
            Some("top") => VerticalAlignment::Top,
            Some("bottom") => VerticalAlignment::Bottom,
            _ => VerticalAlignment::Middle,
        };
        text.top_to_bottom = g.writing_mode == Some(odf::WritingMode::TbRl);
        built.text = Some(text);
    }
    // Of the width of its text, which its inset and its stroke say.
    if let Some(columns) = g.columns.as_ref().filter(|c| c.count > 1) {
        let width = built.text_width();
        if let Some(text) = built.text_box_mut() {
            let columns = crate::sections::columns(columns, width);
            text.columns = crate::sections::ordered(columns, g.writing_mode);
        }
    }
    Ok(Some(built))
}

/// An object in the frame or the group that Desk wrote around it for its
/// title and its caption (W122).
struct Captioned<'a> {
    /// The object as written there.
    inner: &'a odf::DrawObject,
    /// The title (`true`) and the caption (`false`), each with whether it
    /// shows and its text, in their order.
    captions: Vec<(bool, bool, &'a [odf::Paragraph])>,
}

impl Captioned<'_> {
    /// The object standing where what is around it stands.
    fn placed(&self, around: &odf::DrawObject) -> odf::DrawObject {
        let mut inner = self.inner.clone();
        inner.anchor.clone_from(&around.anchor);
        inner.anchor_page = around.anchor_page;
        inner.z_index = around.z_index;
        if inner.transform.is_none() && (inner.x.is_none() || inner.y.is_none()) {
            inner.x = around.x;
            inner.y = around.y;
        }
        inner
    }
}

/// The object and its title and caption, by `desk:captions`: in the text of
/// a frame, or beside each other in a group. None for anything else, and for
/// parts that do not match what the frame or the group holds.
fn captioned_held(object: &odf::DrawObject) -> Option<Captioned<'_>> {
    let value = object.captions.as_deref()?;
    // The paragraphs still to take of a frame, or the objects of a group.
    let (mut text, mut members) = match &object.kind {
        odf::DrawKind::TextBox { paragraphs, .. } => (Some(&paragraphs[..]), [].iter()),
        odf::DrawKind::Group(members) => (None, members.iter()),
        _ => return None,
    };
    let mut inner = None;
    let mut captions: Vec<(bool, bool, &[odf::Paragraph])> = Vec::new();
    for token in value.split_whitespace() {
        if token == "title-below" {
            continue;
        }
        if token == "object" {
            if inner.is_some() {
                return None;
            }
            inner = Some(match &mut text {
                Some(text) => only_object(text.split_off_first()?)?,
                None => members.next()?,
            });
            continue;
        }
        let (name, count) = token.split_once('=')?;
        let count: usize = count.parse().ok()?;
        // One turned off keeps its text after the others (B-081).
        let (title, shown) = match name {
            "title" | "title-off" => (true, name == "title"),
            "caption" | "caption-off" => (false, name == "caption"),
            _ => return None,
        };
        if captions.iter().any(|(other, ..)| *other == title) {
            return None;
        }
        let paragraphs = match &mut text {
            Some(text) => text.split_off(..count)?,
            None => match &members.next()?.kind {
                odf::DrawKind::TextBox { paragraphs, .. } if paragraphs.len() == count => {
                    paragraphs
                }
                _ => return None,
            },
        };
        // It holds text only: one with an object or a note makes the
        // frame an ordinary text box.
        let mut spans = paragraphs.iter().flat_map(|p| &p.spans);
        if spans.any(|s| matches!(s.field, Some(odf::Field::Object(_) | odf::Field::Note(_)))) {
            return None;
        }
        captions.push((title, shown, paragraphs));
    }
    if text.is_some_and(|rest| !rest.is_empty()) || members.next().is_some() {
        return None;
    }
    let inner = inner?;
    Some(Captioned { inner, captions })
}

/// The object of a paragraph that has one.
fn only_object(paragraph: &odf::Paragraph) -> Option<&odf::DrawObject> {
    let mut objects = paragraph.spans.iter().filter_map(|s| match &s.field {
        Some(odf::Field::Object(o)) => Some(&**o),
        _ => None,
    });
    let object = objects.next()?;
    objects.next().is_none().then_some(object)
}

/// The object in a frame that Desk wrote around it for its title and
/// caption, as written there (W122).
fn captioned_inner(object: &odf::DrawObject) -> Option<&odf::DrawObject> {
    captioned_held(object).map(|held| held.inner)
}

/// Whether the title is below the object, by the parts of a captioned
/// frame (W122).
fn title_after_object(object: &odf::DrawObject) -> bool {
    let value = object.captions.as_deref().unwrap_or_default();
    let object_at = value.split_whitespace().position(|t| t == "object");
    let title_at = value
        .split_whitespace()
        .position(|t| t.starts_with("title="));
    value.split_whitespace().any(|t| t == "title-below")
        || matches!((object_at, title_at), (Some(o), Some(t)) if t > o)
}

/// Adds the objects in the text of the body, each with the identifier
/// that its mark names, and takes out the marks of those that Desk cannot
/// hold (OBJ-01).
fn import_inline_objects(
    source: &Source<'_>,
    document: &mut Document,
    setup: &PageSetup,
    paragraph: &mut ReadParagraph<'_>,
) -> Result<(), FilterError> {
    for (index, p) in source.body.iter().enumerate() {
        let inline: Vec<&odf::DrawObject> = p
            .spans
            .iter()
            .filter_map(|s| match &s.field {
                Some(odf::Field::Object(o)) => Some(&**o),
                _ => None,
            })
            .collect();
        if inline.is_empty() {
            continue;
        }
        let Some(model) = document.body().get(index).cloned() else {
            continue;
        };
        // The marks of the paragraph, in order, as the spans were read.
        let mut marks = Vec::new();
        let mut offset = 0;
        for run in model.runs() {
            if let Some(Some(Field::ObjectMark { object })) = &run.attrs.field {
                marks.push((offset, *object));
            }
            offset += run.len();
        }
        let mut gone = Vec::new();
        for (object, &(offset, id)) in inline.into_iter().zip(&marks) {
            match import_one(source, document, object, None, setup, paragraph, 0)? {
                Some(mut built) => {
                    built.id = id;
                    built.anchor = Anchor::InText;
                    built.frame.x = Length::ZERO;
                    built.frame.y = Length::ZERO;
                    built.rotation = 0;
                    built.wrap = Wrap::Both;
                    let index = document.objects().len();
                    document.apply(Op::InsertObject {
                        index,
                        object: built,
                    })?;
                }
                None => gone.push(offset),
            }
        }
        for offset in gone.into_iter().rev() {
            document.apply(Op::ReplaceText {
                paragraph: model.id(),
                range: offset..offset + FIELD_CHARACTER.len_utf8(),
                runs: Vec::new(),
            })?;
        }
    }
    Ok(())
}

/// Adds the objects in the lines of a header, a footer or a note, each
/// with the identifier that its mark in `model` names, and takes out of
/// `model` the marks of those that Desk cannot hold (EST-12, EST-13).
/// `odf` are the paragraphs that `model` was read from, in order.
pub(super) fn import_story_inline_objects(
    source: &Source<'_>,
    document: &mut Document,
    odf: &[odf::Paragraph],
    model: &mut [Paragraph],
    paragraph: &mut ReadParagraph<'_>,
) -> Result<(), FilterError> {
    import_text_objects(source, document, odf, model, paragraph, 0)
}

/// How deep objects in the texts of objects are read, each in the text of
/// the one before (W106): those deeper are left out.
const NESTED_TEXT_DEPTH: usize = 16;

/// Adds the objects in the lines of a text as
/// [`import_story_inline_objects`] does, those of a text inside `depth`
/// objects, which leaves out those too deep (W106).
fn import_text_objects(
    source: &Source<'_>,
    document: &mut Document,
    odf: &[odf::Paragraph],
    model: &mut [Paragraph],
    paragraph: &mut ReadParagraph<'_>,
    depth: usize,
) -> Result<(), FilterError> {
    let setup = *document.page_setup();
    for (p, built) in odf.iter().zip(model.iter_mut()) {
        let inline: Vec<&odf::DrawObject> = p
            .spans
            .iter()
            .filter_map(|s| match &s.field {
                Some(odf::Field::Object(o)) => Some(&**o),
                _ => None,
            })
            .collect();
        let marks = desk_model::marks_in(std::slice::from_ref(built));
        let mut gone = Vec::new();
        for (i, &(id, at)) in marks.iter().enumerate() {
            let object = match inline.get(i) {
                Some(object) if depth < NESTED_TEXT_DEPTH => {
                    import_one(source, document, object, None, &setup, paragraph, depth)?
                }
                _ => None,
            };
            match object {
                Some(mut object) => {
                    object.id = id;
                    object.anchor = Anchor::InText;
                    object.frame.x = Length::ZERO;
                    object.frame.y = Length::ZERO;
                    object.rotation = 0;
                    object.wrap = Wrap::Both;
                    let index = document.objects().len();
                    document.apply(Op::InsertObject { index, object })?;
                }
                None => gone.push(at.offset),
            }
        }
        if gone.is_empty() {
            continue;
        }
        let mut runs = Vec::new();
        let mut from = 0;
        for offset in gone {
            runs.extend(built.slice(from..offset)?);
            from = offset + FIELD_CHARACTER.len_utf8();
        }
        runs.extend(built.slice(from..built.len())?);
        *built = Paragraph::from_runs(built.id(), built.style(), built.attrs().clone(), runs)?;
    }
    Ok(())
}

/// Gives the cells of a table the looks of their text, and the paragraphs
/// that have looks of their own (B-317).
fn import_cell_texts(
    source: &Source<'_>,
    document: &mut Document,
    table: &mut desk_model::Table,
    odf_table: &odf::Table,
    paragraph: &mut ReadParagraph<'_>,
) -> Result<(), FilterError> {
    let by_desk = odf_table.desk.is_some();
    let base = desk_model::table_look(&table.style, table.options.right_to_left);
    let mut read = |document: &mut Document, text: &[odf::Paragraph]| {
        let mut restarts = super::ListRestarts::default();
        let mut built = Vec::with_capacity(text.len());
        for p in text {
            let read = paragraph(document, p, &mut restarts)?;
            // With no style of its own, it looks as the cell.
            let style = if names_style(source, p) {
                read.style()
            } else {
                desk_model::CELL_STYLE
            };
            let runs = read.runs().cloned();
            let attrs = read.attrs().clone();
            built.push(Paragraph::from_runs(read.id(), style, attrs, runs)?);
        }
        Ok::<_, FilterError>(built)
    };
    for (r, row) in odf_table.rows.iter().enumerate() {
        for (c, cell) in row.cells.iter().enumerate() {
            let (r, c) = (r as u32, c as u32);
            if cell.covered || r >= table.rows() || c >= table.cols() {
                continue;
            }
            if let Some((paragraph, letters)) = cell.look.as_ref().filter(|_| by_desk) {
                let letter = odf::Span {
                    text: "A".into(),
                    style: letters.clone(),
                    ..odf::Span::default()
                };
                let sample = odf::Paragraph {
                    style: paragraph.clone(),
                    spans: vec![letter],
                    ..odf::Paragraph::default()
                };
                if let [sample] = &read(document, &[sample])?[..] {
                    let style = &mut table.cell_mut(r, c).style;
                    // Where it sits is in the table: here is only Auto over
                    // a paragraph style that says otherwise.
                    let mut attrs = sample.attrs().clone();
                    attrs.alignment =
                        (attrs.alignment).filter(|a| *a == desk_model::Alignment::Auto);
                    let runs = sample.runs().cloned();
                    let sample = Paragraph::from_runs(sample.id(), sample.style(), attrs, runs)?;
                    style.text = desk_model::CellLook::of(&sample);
                }
            }
            // The objects of a cell come after its text (W106).
            let text: Vec<odf::Paragraph> = (cell.paragraphs.iter())
                .filter(|p| !super::tables::holds_objects_only(p))
                .map(|p| {
                    let mut text = p.clone();
                    text.spans
                        .retain(|s| !matches!(s.field, Some(odf::Field::Object(_))));
                    text
                })
                .collect();
            let is_text = matches!(table.cell(r, c).content, Content::Text(_));
            if is_text && has_looks(&text, by_desk) {
                let mut built = read(document, &text)?;
                let sample = desk_model::sample_at(table, r, c, document.styles());
                let target = table.cell_mut(r, c);
                // The link of the whole cell is that of the table of Desk.
                let link = target.link.take().filter(|_| by_desk);
                if link.is_some() {
                    built = built.iter().map(without_links).collect::<Result<_, _>>()?;
                }
                // Desk names the look of the cell in its paragraphs when it
                // is more than letters.
                target.content = Content::Text(if target.style.text.is_of_letters() {
                    RichText::from_paragraphs(built)
                } else {
                    desk_model::gather(&sample, &built, &base)
                });
                target.link = link;
            } else if !by_desk
                && (text.iter())
                    .any(|p| p.style.is_some() || p.spans.iter().any(|span| span.style.is_some()))
            {
                // One look for all of the text is that of the cell.
                let built = read(document, &text)?;
                let built = built.iter().map(without_links);
                let built = built.collect::<Result<Vec<_>, _>>()?;
                if let Some(shared) = desk_model::shared_look(&built) {
                    let style = &mut table.cell_mut(r, c).style;
                    let (aligned, under) = (style.h_align, style.text.letters().clone());
                    desk_model::set_cell_sample(style, shared.paragraph());
                    if shared.paragraph().attrs().alignment.is_none() {
                        style.h_align = aligned;
                    }
                    style.text.change_letters(|letters| {
                        let own = std::mem::replace(letters, under);
                        letters.merge(&own);
                    });
                }
            }
        }
    }
    Ok(())
}

/// A paragraph with no links.
fn without_links(paragraph: &Paragraph) -> Result<Paragraph, FilterError> {
    let runs = paragraph.runs().cloned().map(|mut run| {
        run.attrs.link = None;
        run
    });
    let attrs = paragraph.attrs().clone();
    Ok(Paragraph::from_runs(
        paragraph.id(),
        paragraph.style(),
        attrs,
        runs,
    )?)
}

/// Whether a paragraph of a cell has a paragraph style of the document.
fn names_style(source: &Source<'_>, paragraph: &odf::Paragraph) -> bool {
    paragraph.style.as_deref().is_some_and(|name| {
        let automatic = source.automatic(odf::Family::Paragraph, name);
        automatic.is_none_or(|style| style.parent.is_some())
    })
}

/// Whether the text of a cell has looks of its own. Other programs name the
/// styles of the text of every cell, which are its looks where they change
/// inside the cell; Desk names only those that are (`by_desk`).
fn has_looks(text: &[odf::Paragraph], by_desk: bool) -> bool {
    let spans = || text.iter().flat_map(|p| &p.spans);
    let paragraph = text.first().and_then(|p| p.style.as_ref());
    let first = spans().next();
    let letters = first.and_then(|span| span.style.as_ref());
    // A link over all of the text is that of the cell.
    let link = first.and_then(|span| span.link.as_ref());
    let named = by_desk && (paragraph.is_some() || letters.is_some());
    named
        || (text.iter()).any(|p| p.list.is_some() || p.style.as_ref() != paragraph)
        || spans().any(|span| {
            span.style.as_ref() != letters
                || span.link.as_ref() != link
                || span.field.is_some()
                || span.ruby.is_some()
                || span.bookmark.is_some()
        })
}

/// Adds the objects in the paragraphs of the cells of a table, as
/// characters, and puts them in their cells, in their order (W106).
/// Identifiers that a table kept from another document are left aside.
fn import_cell_objects(
    source: &Source<'_>,
    document: &mut Document,
    table: &mut desk_model::Table,
    odf_table: &odf::Table,
    paragraph: &mut ReadParagraph<'_>,
    depth: usize,
) -> Result<(), FilterError> {
    for ((r, c), _) in table.cell_objects() {
        table.cell_mut(r, c).objects = Default::default();
    }
    if depth >= NESTED_TEXT_DEPTH {
        return Ok(());
    }
    let setup = *document.page_setup();
    for (r, row) in odf_table.rows.iter().enumerate() {
        for (c, cell) in row.cells.iter().enumerate() {
            let (r, c) = (r as u32, c as u32);
            if cell.covered || r >= table.rows() || c >= table.cols() {
                continue;
            }
            let mut held = Vec::new();
            for object in cell
                .paragraphs
                .iter()
                .flat_map(|p| &p.spans)
                .filter_map(|s| match &s.field {
                    Some(odf::Field::Object(o)) => Some(&**o),
                    _ => None,
                })
            {
                // An empty group is the place of an object that was not
                // written, as in a page template.
                if matches!(&object.kind, odf::DrawKind::Group(members) if members.is_empty()) {
                    continue;
                }
                let Some(mut built) =
                    import_one(source, document, object, None, &setup, paragraph, depth + 1)?
                else {
                    continue;
                };
                built.id = document.new_id();
                built.anchor = Anchor::InText;
                built.frame.x = Length::ZERO;
                built.frame.y = Length::ZERO;
                built.rotation = 0;
                built.wrap = Wrap::Both;
                let id = built.id;
                let index = document.objects().len();
                document.apply(Op::InsertObject {
                    index,
                    object: built,
                })?;
                held.push(id.nonzero());
            }
            if !held.is_empty() {
                let at = table.span(r, c);
                table.cell_mut(at.row, at.col).objects = held.into();
            }
        }
    }
    Ok(())
}

/// The style that LibreOffice looks for above that of a frame, to take it as
/// a frame of a page. It takes another as a shape, which holds no table and
/// no object.
pub(super) const FRAME: &str = "Frame";

/// The name that holds the place of an object in the text while the
/// objects are written.
pub(super) fn inline_placeholder(id: NodeId) -> String {
    format!("{INLINE_PLACEHOLDER}{id}")
}

/// What the names of such places start with.
const INLINE_PLACEHOLDER: &str = "desk-inline-";

/// Whether an object only holds the place of another in the text.
fn is_placeholder(name: &str) -> bool {
    name.starts_with(INLINE_PLACEHOLDER)
}

/// Milliseconds as seconds, with up to three decimals.
fn odf_seconds(ms: u32) -> String {
    let text = format!("{:.3}", f64::from(ms) / 1000.0);
    text.trim_end_matches('0').trim_end_matches('.').to_owned()
}

/// The numbers of the objects of a document in its file, in their order
/// from back to front, those of the page templates last. A name made of
/// one is the same each time the document is saved, while the identifiers
/// change when it opens.
pub(super) fn numbers(document: &Document) -> HashMap<NodeId, usize> {
    fn add(objects: &mut dyn Iterator<Item = &Object>, numbers: &mut HashMap<NodeId, usize>) {
        for object in objects {
            let next = numbers.len() + 1;
            numbers.entry(object.id).or_insert(next);
            if let ObjectKind::Group(members) = &object.kind {
                add(&mut members.iter(), numbers);
            }
        }
    }
    let mut numbers = HashMap::new();
    add(&mut document.objects().iter(), &mut numbers);
    for template in document.page_templates().templates.iter() {
        add(&mut template.objects.iter(), &mut numbers);
    }
    numbers
}

/// The objects that the connection lines of a document join, which the
/// lines name in its file.
pub(super) fn joined(document: &Document) -> HashSet<NodeId> {
    fn ends(objects: &mut dyn Iterator<Item = &Object>, joined: &mut HashSet<NodeId>) {
        for object in objects {
            match &object.kind {
                ObjectKind::Shape(Shape::Connection(line)) => {
                    joined.extend([line.start, line.end].into_iter().flatten());
                }
                ObjectKind::Group(members) => ends(&mut members.iter(), joined),
                _ => {}
            }
        }
    }
    let mut joined = HashSet::new();
    ends(&mut document.objects().iter(), &mut joined);
    joined
}

/// Makes the connectors among some objects join the others that they name
/// by the ids of `shapes`: those of a group, or of a page template.
fn join_connectors(objects: &mut [(&odf::DrawObject, Object)], shapes: &HashMap<&str, NodeId>) {
    for (object, built) in objects {
        if let odf::DrawKind::Connector {
            start_shape,
            end_shape,
            ..
        } = &object.kind
            && let ObjectKind::Shape(Shape::Connection(line)) = &mut built.kind
        {
            let own = built.id;
            let end = |name: &Option<String>| {
                let shape = shapes.get(name.as_deref()?).copied();
                shape.filter(|other| *other != own)
            };
            (line.start, line.end) = (end(start_shape), end(end_shape));
        }
    }
}

/// `desk:pin` of an object that moves with the text: the offset of its pin
/// in the paragraph, in characters, and how far the line of the pin was
/// from the top of the paragraph (B-313). None for a pin at the start.
fn pin_of(document: &Document, anchor: Anchor) -> Option<String> {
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
pub(super) fn parse_pin(value: &str, text: &str) -> Option<Pin> {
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
pub(super) fn import_pins(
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
fn moved_from(document: &Document, moved: &desk_model::Moved) -> Option<String> {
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
pub(super) fn parse_moved_from(value: &str) -> Option<(&str, Result<u32, usize>, Frame, String)> {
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

/// Which objects are not yet where they go: those that a tracked change
/// moved and those with a pin, with what their `desk:moved-from` and their
/// `desk:pin` say, for once the changes are read.
#[derive(Default)]
pub(super) struct Later<'a> {
    pub moved: Vec<(NodeId, &'a str)>,
    pub pins: Vec<(NodeId, &'a str)>,
}

/// Adds the drawing objects of an ODF document to a document whose body
/// has its paragraphs, in the order of their `draw:z-index`. Gives those to
/// place once the changes are read (W148).
pub(super) fn import_objects<'a>(
    source: &'a Source<'a>,
    document: &mut Document,
    paragraph: &mut ReadParagraph<'_>,
) -> Result<Later<'a>, FilterError> {
    import_object_styles(source, document)?;
    super::tables::import_table_styles(source, document)?;
    let setup = *document.page_setup();
    let ids: Vec<NodeId> = document.body().iter().map(Paragraph::id).collect();
    let mut found: Vec<(&'a odf::DrawObject, Option<NodeId>)> =
        source.page_objects.iter().map(|o| (o, None)).collect();
    for (index, p) in source.body.iter().enumerate() {
        found.extend(p.frames.iter().map(|o| (o, ids.get(index).copied())));
    }
    import_inline_objects(source, document, &setup, paragraph)?;
    let template_ids = import_page_templates(source, document, &setup, paragraph)?;
    place_objects(source, document, found, &template_ids, paragraph)
}

/// Adds objects of an ODF document, each with the paragraph it is in, in
/// the order of their `draw:z-index`, joined and linked with one another.
/// `template_ids` are the objects of the page templates by the names that
/// their copies give them.
fn place_objects<'a>(
    source: &Source<'_>,
    document: &mut Document,
    mut found: Vec<(&'a odf::DrawObject, Option<NodeId>)>,
    template_ids: &HashMap<&str, NodeId>,
    paragraph: &mut ReadParagraph<'_>,
) -> Result<Later<'a>, FilterError> {
    let setup = *document.page_setup();
    found.sort_by_key(|(o, _)| o.z_index.unwrap_or(u32::MAX));
    // The frames by name, and the text boxes that go on in another.
    let mut names: HashMap<&str, NodeId> = HashMap::new();
    let mut links: Vec<(NodeId, &str)> = Vec::new();
    // The shapes by id, and the connectors that join them (OBJ-31).
    let mut shapes: HashMap<&str, NodeId> = HashMap::new();
    let mut connectors: Vec<(NodeId, Option<&str>, Option<&str>)> = Vec::new();
    let mut later = Later::default();
    for (object, anchor) in found {
        if let Some(mut built) = import_one(source, document, object, anchor, &setup, paragraph, 0)?
        {
            // What names an object with a title or a caption is on it, in
            // the frame around it (W122).
            let object = captioned_inner(object).unwrap_or(object);
            // The object of the page template that it copies (W095).
            built.template_object = object
                .template_object
                .as_deref()
                .and_then(|id| template_ids.get(id).copied());
            if let Some(from) = &object.moved_from {
                later.moved.push((built.id, from.as_str()));
            }
            if let Some(pin) = &object.pin {
                later.pins.push((built.id, pin.as_str()));
            }
            if let Some(name) = &object.name {
                names.insert(name, built.id);
            }
            if let Some(id) = &object.id {
                shapes.insert(id, built.id);
            }
            if let odf::DrawKind::Connector {
                start_shape,
                end_shape,
                ..
            } = &object.kind
            {
                connectors.push((built.id, start_shape.as_deref(), end_shape.as_deref()));
            }
            if let odf::DrawKind::TextBox {
                chain_next: Some(next),
                ..
            } = &object.kind
            {
                links.push((built.id, next));
            }
            let index = document.objects().len();
            document.apply(Op::InsertObject {
                index,
                object: built,
            })?;
        }
    }
    // The boxes that others go on in, and the first box of each chain by its
    // last and the last by its first.
    let mut taken: HashSet<NodeId> = HashSet::new();
    let mut firsts: HashMap<NodeId, NodeId> = HashMap::new();
    let mut lasts: HashMap<NodeId, NodeId> = HashMap::new();
    for (id, next) in links {
        let Some(&next) = names.get(next) else {
            continue;
        };
        // One text goes on in a box, and never back in its first box: each
        // look for the first box of a loop would go all around it (S-030).
        let first = firsts.get(&id).copied().unwrap_or(id);
        if first == next || taken.contains(&next) {
            continue;
        }
        let Some(mut object) = document.objects().get(id).cloned() else {
            continue;
        };
        let next_is_box = matches!(
            document.objects().get(next).map(|o| &o.kind),
            Some(ObjectKind::TextBox(_))
        );
        if let ObjectKind::TextBox(text) = &mut object.kind
            && next_is_box
        {
            text.next = Some(next);
            document.apply(Op::ReplaceObject { object })?;
            taken.insert(next);
            let last = lasts.get(&next).copied().unwrap_or(next);
            firsts.insert(last, first);
            lasts.insert(first, last);
        }
    }
    for (id, start, end) in connectors {
        let Some(mut object) = document.objects().get(id).cloned() else {
            continue;
        };
        let joined = |name: Option<&str>| {
            let other = *shapes.get(name?)?;
            let target = document.objects().get(other)?;
            (other != id && target.anchor == object.anchor && target.anchor != Anchor::InText)
                .then_some(other)
        };
        let (start, end) = (joined(start), joined(end));
        if let ObjectKind::Shape(Shape::Connection(line)) = &mut object.kind
            && (start.is_some() || end.is_some())
        {
            line.start = start;
            line.end = end;
            document.apply(Op::ReplaceObject { object })?;
        }
    }
    Ok(later)
}

/// Whether an object or an object in it has comments.
fn has_annotations(object: &odf::DrawObject) -> bool {
    !object.annotations.is_empty()
        || matches!(&object.kind, odf::DrawKind::Group(members) if members.iter().any(has_annotations))
}

/// Takes the comments off an object and the objects in it.
fn drop_annotations(object: &mut odf::DrawObject) {
    object.annotations.clear();
    if let odf::DrawKind::Group(members) = &mut object.kind {
        members.iter_mut().for_each(drop_annotations);
    }
}

/// Reads the page templates of a page layout document and the template
/// of each page (W095, odf-extensions.md), giving back the objects of the
/// templates by their `xml:id`, which the objects copied from them name.
fn import_page_templates<'a>(
    source: &'a Source<'a>,
    document: &mut Document,
    setup: &PageSetup,
    paragraph: &mut ReadParagraph<'_>,
) -> Result<HashMap<&'a str, NodeId>, FilterError> {
    let mut ids = HashMap::new();
    // The page setup takes the count of pages after the objects.
    let Some(count) = source.text_settings.layout_pages else {
        return Ok(ids);
    };
    let mut templates = PageTemplates::default();
    let mut pages: Vec<Option<Arc<str>>> = vec![None; count as usize];
    for template in &source.page_templates {
        let name: Arc<str> = Arc::from(template.name.as_str());
        let mut found: Vec<&odf::DrawObject> = template.objects.iter().collect();
        found.sort_by_key(|o| o.z_index.unwrap_or(u32::MAX));
        let mut objects = Vec::new();
        // The shapes by id, which its connectors join (OBJ-31).
        let mut shapes: HashMap<&str, NodeId> = HashMap::new();
        for object in found {
            // A template has no comments: those of its objects would be
            // on no object of the document, and are left out.
            let without_comments;
            let read = if has_annotations(object) {
                let mut copy = object.clone();
                drop_annotations(&mut copy);
                without_comments = copy;
                &without_comments
            } else {
                object
            };
            if let Some(mut built) = import_one(source, document, read, None, setup, paragraph, 0)?
            {
                built.anchor = Anchor::Page(0);
                built.template_object = None;
                if let ObjectKind::TextBox(text) = &mut built.kind {
                    text.next = None;
                }
                // What names an object with a title or a caption is on
                // it, in the frame around it (B-081).
                let object = captioned_inner(object).unwrap_or(object);
                if let Some(id) = &object.id {
                    ids.insert(id.as_str(), built.id);
                    shapes.insert(id.as_str(), built.id);
                }
                objects.push((object, built));
            }
        }
        // The connectors of the template join its shapes.
        join_connectors(&mut objects, &shapes);
        let objects: Vec<Object> = objects.into_iter().map(|(_, built)| built).collect();
        for &page in &template.pages {
            if let Some(slot) = (page as usize)
                .checked_sub(1)
                .and_then(|i| pages.get_mut(i))
            {
                *slot = Some(name.clone());
            }
        }
        templates.templates.push_back(PageTemplate {
            name,
            objects,
            // What fills its pages (B-091).
            background: template
                .background
                .as_ref()
                .and_then(|f| super::page_fill(source, f)),
            guides: super::fixed_guides(&template.guides),
        });
    }
    if !templates.templates.is_empty() {
        templates.pages = pages.into_iter().collect();
        document.apply(Op::SetPageTemplates { templates })?;
    }
    Ok(ids)
}

/// Where the items of a list are, by what each has, so that a sheet with as
/// many looks as cells does not compare each with all the others.
#[derive(Default)]
pub(super) struct Index {
    /// How many items of the list it has.
    seen: usize,
    places: HashMap<u64, Vec<usize>>,
}

impl Index {
    /// The item of a list, which only grows, that is `same` as one. `of`
    /// writes all that an item is known by.
    fn find<'a, T>(
        &mut self,
        list: &'a [T],
        wanted: &T,
        of: impl Fn(&T, &mut dyn std::fmt::Write) -> std::fmt::Result,
        same: impl Fn(&T) -> bool,
    ) -> Option<&'a T> {
        struct Hashed<H>(H);
        impl<H: Hasher> std::fmt::Write for Hashed<H> {
            fn write_str(&mut self, text: &str) -> std::fmt::Result {
                self.0.write(text.as_bytes());
                Ok(())
            }
        }
        // Random keys, as a file cannot make many hash the same.
        let keys = self.places.hasher().clone();
        let key = |item: &T| {
            let mut hashed = Hashed(keys.build_hasher());
            // Writing to a hasher does not fail.
            let _ = of(item, &mut hashed);
            hashed.0.finish()
        };
        for (at, item) in list.iter().enumerate().skip(self.seen) {
            self.places.entry(key(item)).or_default().push(at);
        }
        self.seen = list.len();
        let places = self.places.get(&key(wanted))?;
        let mut items = places.iter().filter_map(|&at| list.get(at));
        items.find(|item| same(item))
    }
}

/// What export needs to name the styles of the objects and their text.
pub(super) struct Exporter<'a> {
    pub document: &'a Document,
    pub names: &'a HashMap<desk_model::StyleId, String>,
    /// The numbers of the objects, by [`numbers`].
    pub numbers: HashMap<NodeId, usize>,
    /// The objects that connection lines join, by [`joined`].
    pub joined: HashSet<NodeId>,
    pub automatic: &'a mut Vec<odf::Style>,
    /// How many automatic styles have a name with each prefix asked for.
    pub prefixes: HashMap<String, usize>,
    /// Where the automatic styles, the gradients and the data styles are.
    pub indexes: [Index; 3],
    /// The common styles of the looks of the rules of the cells.
    pub rule_looks: HashMap<desk_table::RuleStyle, String>,
    pub pictures: &'a mut Vec<(String, Vec<u8>)>,
    /// The gradients that the objects fill with.
    pub gradients: Vec<odf::Gradient>,
    /// The markers at the ends of their lines.
    pub markers: Vec<odf::Marker>,
    /// The patterns of their dashed lines.
    pub stroke_dashes: Vec<odf::StrokeDash>,
    /// The pictures that the objects fill with.
    pub fill_images: Vec<odf::FillImage>,
    /// The charts, by the folder of each in the package.
    pub charts: Vec<(String, odf::ChartDocument)>,
    /// The MathML of the equations, by the folder of each (W104).
    pub formulas: Vec<(String, String)>,
    /// The data styles of the cells.
    pub data_styles: Vec<odf::DataStyle>,
    /// What the cells with controls can take, and the name of that of each
    /// format.
    pub validations: (HashMap<desk_table::Format, String>, Vec<odf::Validation>),
    /// The gradients and pictures that fill letters.
    pub text_fills: &'a mut super::TextFills,
    /// The list styles of the items with levels of their own.
    pub list_overrides: &'a mut super::ListOverrides,
    /// The annotations of the comments on their text (W149).
    pub comments: &'a super::CommentMarks,
    /// Whether the objects are those of master pages, whose automatic
    /// styles are in styles.xml: their text styles take names of their
    /// own, apart from those of content.xml, as the tracked changes of
    /// both name them from content.xml (W148).
    pub master: bool,
}

impl super::tables::TableStyles for Exporter<'_> {
    fn table_style(&mut self, family: odf::Family, properties: odf::Properties) -> String {
        let prefix = match family {
            odf::Family::Table => "Ta",
            odf::Family::TableColumn => "Co",
            odf::Family::TableRow => "Ro",
            _ => "Ce",
        };
        self.style(prefix, family, None, None, properties)
    }

    fn validation(&mut self, format: &desk_table::Format) -> Option<String> {
        use desk_table::Format;
        if !format.is_control() || !self.document.is_spreadsheet() {
            return None;
        }
        let (names, validations) = &mut self.validations;
        if let Some(name) = names.get(format) {
            return Some(name.clone());
        }
        let condition = match format {
            Format::PopUp(choices) => {
                let locale = self.document.locale();
                let items = choices.items.iter().map(|item| item.text(&locale));
                odf::Validation::one_of(&items.collect::<Vec<_>>())
            }
            Format::Rating => odf::Validation::between(0.0, desk_table::MOST_STARS),
            _ => {
                let dial = format.dial()?;
                odf::Validation::between(dial.least.0, dial.within(dial.most.0))
            }
        };
        let name = format!("val{}", validations.len() + 1);
        validations.push(odf::Validation {
            name: name.clone(),
            condition,
            menu: matches!(format, Format::PopUp(_)),
        });
        names.insert(format.clone(), name.clone());
        Some(name)
    }

    fn cell_picture(&mut self, picture: &desk_model::Picture) -> String {
        self.picture(picture)
    }

    fn tracked_picture(&mut self, change: &str, picture: &desk_model::Picture) {
        let href = self.picture(picture);
        self.fill_images.push(odf::FillImage {
            name: change.to_owned(),
            href,
        });
    }

    fn data_style(&mut self, written: super::data_styles::Written) -> String {
        let language = self.document.language();
        let mut tag = language.tag().split('-');
        let (words, region) = (tag.next(), tag.next_back());
        let words = words.filter(|tag| !matches!(*tag, "" | "und" | "zxx"));
        let mut add = |mut style: odf::DataStyle| {
            style.language = words.map(str::to_owned);
            style.country = region.filter(|region| region.len() == 2).map(str::to_owned);
            let unnamed = |style: &odf::DataStyle| odf::DataStyle {
                name: String::new(),
                ..style.clone()
            };
            style.name.clear();
            let of = |own: &odf::DataStyle, out: &mut dyn std::fmt::Write| {
                write!(out, "{:?}", unnamed(own))
            };
            let same = |own: &odf::DataStyle| unnamed(own) == style;
            let [.., index] = &mut self.indexes;
            if let Some(own) = index.find(&self.data_styles, &style, of, same) {
                return own.name.clone();
            }
            style.name = format!("N{}", self.data_styles.len() + 1);
            self.data_styles.push(style.clone());
            style.name
        };
        let mut style = written.style;
        for (condition, own) in written.maps {
            let own = add(own);
            style.maps.push(odf::DataMap {
                condition,
                style: own,
            });
        }
        add(style)
    }

    fn cell_text(
        &mut self,
        paragraphs: &[Paragraph],
        track: &mut super::Track,
    ) -> Vec<odf::Paragraph> {
        self.story(paragraphs, track)
    }

    fn cell_letters(
        &mut self,
        attrs: &desk_model::CharAttrs,
        resolved: &desk_model::CharFormat,
    ) -> odf::TextProperties {
        text_properties(attrs, resolved, self.text_fills)
    }
}

/// The way of the lines of the text of an object, or of its columns.
fn text_mode(text: &TextBox) -> Option<odf::WritingMode> {
    if text.top_to_bottom {
        Some(odf::WritingMode::TbRl)
    } else {
        crate::sections::order(&text.columns)
    }
}

impl Exporter<'_> {
    /// The number of an object in the file, as [`numbers`] gives it.
    fn number(&self, id: NodeId) -> String {
        let number = self.numbers.get(&id).map(ToString::to_string);
        number.unwrap_or_else(|| id.to_string())
    }

    /// The `xml:id` of an object that a connector joins.
    fn shape_id(&self, id: NodeId) -> String {
        format!("desk-object-{}", self.number(id))
    }

    /// The `draw:name` of a text box, which the boxes linked to it name.
    fn text_box_name(&self, id: NodeId) -> String {
        format!("Text Box {}", self.number(id))
    }

    /// The name of an automatic style with these properties, made when
    /// there is none yet, with a prefix of its own.
    fn style(
        &mut self,
        prefix: &str,
        family: odf::Family,
        parent: Option<String>,
        list_style: Option<String>,
        properties: odf::Properties,
    ) -> String {
        let mut style = odf::Style {
            family,
            parent,
            list_style,
            properties,
            ..odf::Style::default()
        };
        let of = |s: &odf::Style, out: &mut dyn std::fmt::Write| {
            let known = (s.family, &s.parent, &s.list_style, &s.properties);
            write!(out, "{known:?}")
        };
        let same = |s: &odf::Style| {
            s.family == style.family
                && s.parent == style.parent
                && s.list_style == style.list_style
                && s.properties == style.properties
                && s.name.starts_with(prefix)
        };
        let [index, ..] = &mut self.indexes;
        if let Some(existing) = index.find(self.automatic, &style, of, same) {
            return existing.name.clone();
        }
        // All are counted once; each new one is counted as it comes.
        let automatic = &*self.automatic;
        let of_prefix = || automatic.iter().filter(|s| s.name.starts_with(prefix));
        let known = self.prefixes.entry(prefix.to_owned());
        let count = *known.or_insert_with(|| of_prefix().count());
        style.name = format!("{prefix}{}", count + 1);
        for (prefix, count) in &mut self.prefixes {
            *count += usize::from(style.name.starts_with(&**prefix));
        }
        self.automatic.push(style.clone());
        style.name
    }

    /// The name of the style of a cell that is the automatic style `name`
    /// with rules.
    pub(super) fn cell_style_with(&mut self, name: &str, maps: Vec<odf::CellMap>) -> String {
        let style = self.automatic.iter().find(|style| style.name == name);
        let mut properties = style.map_or_else(Default::default, |s| s.properties.clone());
        properties.table.maps = maps;
        self.style("Ce", odf::Family::TableCell, None, None, properties)
    }

    /// The name of a gradient like this one, added when there is none
    /// yet.
    fn gradient(&mut self, gradient: odf::Gradient) -> String {
        let unnamed = |g: &odf::Gradient| odf::Gradient {
            name: String::new(),
            ..g.clone()
        };
        let of = |g: &odf::Gradient, out: &mut dyn std::fmt::Write| write!(out, "{:?}", unnamed(g));
        let same = |g: &odf::Gradient| unnamed(g) == gradient;
        let [_, index, _] = &mut self.indexes;
        if let Some(existing) = index.find(&self.gradients, &gradient, of, same) {
            return existing.name.clone();
        }
        let name = format!("Gradient_{}", self.gradients.len() + 1);
        self.gradients.push(odf::Gradient {
            name: name.clone(),
            ..gradient
        });
        name
    }

    /// The name of the fill image of a picture of the package, added when
    /// there is none yet.
    fn fill_image(&mut self, href: String) -> String {
        if let Some(existing) = self.fill_images.iter().find(|i| i.href == href) {
            return existing.name.clone();
        }
        let name = format!("Image_{}", self.fill_images.len() + 1);
        self.fill_images.push(odf::FillImage {
            name: name.clone(),
            href,
        });
        name
    }

    /// The name of a marker, added when it is not there yet.
    fn marker(&mut self, marker: odf::Marker) -> String {
        if !self.markers.iter().any(|m| m.name == marker.name) {
            self.markers.push(marker.clone());
        }
        marker.name
    }

    /// The name of a dash, added when it is not there yet.
    fn stroke_dash(&mut self, dash: odf::StrokeDash) -> String {
        if !self.stroke_dashes.iter().any(|d| d.name == dash.name) {
            self.stroke_dashes.push(dash.clone());
        }
        dash.name
    }

    /// The paragraphs of a text of an object, with its lists.
    fn story(&mut self, paragraphs: &[Paragraph], track: &mut super::Track) -> Vec<odf::Paragraph> {
        let mut lists = super::StoryLists::new(self.document, paragraphs);
        paragraphs
            .iter()
            .map(|p| odf::Paragraph {
                list: lists.member(p, self.names, self.list_overrides, self.pictures),
                ..self.paragraph(p, track)
            })
            .collect()
    }

    /// A paragraph of the text of an object, with automatic styles for
    /// what is set on it and its text.
    fn paragraph(&mut self, paragraph: &Paragraph, track: &mut super::Track) -> odf::Paragraph {
        let styles = self.document.styles();
        let names = self.names;
        // That of a cell has no style in the file: the cell has its look
        // (B-317).
        let style_name = names.get(&paragraph.style()).cloned();
        let own = ParaAttrs {
            list_level: None,
            list_start: None,
            list_override: None,
            ..paragraph.attrs().without_structure()
        };
        let style = if own.is_empty() {
            style_name
        } else {
            let mut properties = odf::Properties {
                paragraph: odf_paragraph_properties(
                    &own,
                    &styles.resolve_paragraph(paragraph.style(), &own),
                    false,
                ),
                ..Default::default()
            };
            // The styles of the document do not say how a cell aligns.
            if paragraph.style() == desk_model::CELL_STYLE && own.alignment.is_none() {
                properties.paragraph.align = None;
            }
            let prefix = if self.master { "MOP" } else { "OP" };
            let list = super::list_style_name(&own, names);
            Some(self.style(prefix, odf::Family::Paragraph, style_name, list, properties))
        };
        let comments = self.comments;
        let mut spans = export_spans(paragraph, None, comments, Some(track), |run| {
            let attrs = run.attrs.without_field();
            let named = run.style.and_then(|id| names.get(&id).cloned());
            if attrs.is_empty() {
                named
            } else {
                let properties = odf::Properties {
                    text: text_properties(
                        &attrs,
                        &styles.resolve_character(paragraph.style(), run.style, &run.attrs),
                        self.text_fills,
                    ),
                    ..Default::default()
                };
                let prefix = if self.master { "MOT" } else { "OT" };
                Some(self.style(prefix, odf::Family::Text, named, None, properties))
            }
        });
        super::paragraph_change(
            paragraph,
            track.came_deleted(self.document),
            &mut spans,
            |before| {
                let parent = names
                    .get(&before.style)
                    .cloned()
                    .unwrap_or_else(|| names[&styles.default_paragraph()].clone());
                let own = desk_model::ParaAttrs {
                    list_level: None,
                    list_start: None,
                    list_override: None,
                    ..before.attrs.without_structure()
                };
                if own.is_empty() {
                    return parent;
                }
                let properties = odf::Properties {
                    paragraph: odf_paragraph_properties(
                        &own,
                        &styles.resolve_paragraph(before.style, &own),
                        false,
                    ),
                    ..Default::default()
                };
                let prefix = if self.master { "MOP" } else { "OP" };
                let list = super::list_style_name(&own, names);
                self.style(
                    prefix,
                    odf::Family::Paragraph,
                    Some(parent),
                    list,
                    properties,
                )
            },
        );
        odf::Paragraph {
            style,
            spans,
            ..odf::Paragraph::default()
        }
    }

    /// The path of a movie or a sound in the package, added when it is
    /// not there.
    fn media(&mut self, media: &Media) -> String {
        if let Some((href, _)) = self.pictures.iter().find(|(_, b)| b == media.data()) {
            return href.clone();
        }
        let href = format!(
            "Media/object{}.{}",
            self.pictures.len() + 1,
            media.format().extension()
        );
        self.pictures.push((href.clone(), media.data().to_vec()));
        href
    }

    /// The path of a 3D model in the package, added when it is not there.
    fn model(&mut self, model: &Model3d) -> String {
        if let Some((href, _)) = self.pictures.iter().find(|(_, b)| b == model.data()) {
            return href.clone();
        }
        let href = format!(
            "Models/object{}.{}",
            self.pictures.len() + 1,
            model.format().extension()
        );
        self.pictures.push((href.clone(), model.data().to_vec()));
        href
    }

    /// The path of a picture in the package, added when it is not there.
    fn picture(&mut self, picture: &desk_model::Picture) -> String {
        if let Some((href, _)) = self.pictures.iter().find(|(_, b)| b == picture.data()) {
            return href.clone();
        }
        let href = format!(
            "Pictures/object{}.{}",
            self.pictures.len() + 1,
            picture.format().extension()
        );
        self.pictures.push((href.clone(), picture.data().to_vec()));
        href
    }

    /// The graphic properties of a look: its fill, line, opacity,
    /// reflection, picture frame and shadow, as an object or an object
    /// style has it.
    pub fn look(&mut self, style: &desk_model::GraphicStyle) -> odf::GraphicProperties {
        let mut g = odf::GraphicProperties::default();
        match &style.fill {
            Some(Fill::Image {
                picture,
                mode,
                tint,
            }) => {
                if let Some(tint) = *tint {
                    g.fill_tint = Some(odf_color(tint));
                    g.fill_tint_opacity = Some((f64::from(tint.a) / 2.55 * 10.0).round() / 10.0);
                }
                g.fill = Some("bitmap".into());
                let href = self.picture(picture);
                g.fill_image_name = Some(self.fill_image(href));
                let (repeat, extension) = match mode {
                    ImageFill::ScaleToFill => ("stretch", Some("scale-to-fill")),
                    ImageFill::ScaleToFit => ("stretch", Some("scale-to-fit")),
                    ImageFill::Stretch => ("stretch", None),
                    ImageFill::OriginalSize => ("no-repeat", None),
                    ImageFill::Tile(_) => ("repeat", None),
                };
                g.repeat = Some(repeat.into());
                g.fill_image_mode = extension.map(Into::into);
                if let Some((width, height)) = tile_size(picture, *mode) {
                    g.fill_image_width = Some(width);
                    g.fill_image_height = Some(height);
                }
            }
            &Some(Fill::Color(color)) => {
                g.fill = Some("solid".into());
                g.fill_color = Some(odf_color(color));
            }
            &Some(Fill::Gradient { from, to, angle }) => {
                g.fill = Some("gradient".into());
                g.fill_color = Some(odf_color(from));
                g.fill_gradient_name = Some(self.gradient(odf_gradient(from, to, angle)));
            }
            Some(Fill::Advanced(gradient)) => {
                g.fill = Some("gradient".into());
                if let Some(first) = gradient.stops.iter().min_by_key(|s| s.at) {
                    g.fill_color = Some(odf_color(first.color));
                }
                g.fill_gradient_name = Some(self.gradient(odf_advanced_gradient(gradient)));
            }
            _ => g.fill = Some("none".into()),
        }
        match style.stroke {
            Some(stroke) => {
                // Other programs draw an artistic line solid (B-044).
                let dash = stroke_dash(stroke.style);
                g.stroke = Some(if dash.is_some() { "dash" } else { "solid" }.into());
                g.stroke_dash = dash.map(|dash| self.stroke_dash(dash));
                g.stroke_color = Some(odf_color(stroke.color));
                g.stroke_width = Some(odf_length(stroke.width));
                g.stroke_style =
                    (stroke.style != BorderStyle::Solid).then(|| stroke.style.name().to_owned());
                // As wide as the ends that Desk draws.
                let size = odf_length(Length::from_pt((stroke.width.to_pt() * 3.0).max(6.0)));
                if let Some(m) = marker(stroke.start) {
                    g.marker_start = Some(self.marker(m));
                    g.marker_start_width = Some(size);
                }
                if let Some(m) = marker(stroke.end) {
                    g.marker_end = Some(self.marker(m));
                    g.marker_end_width = Some(size);
                }
            }
            None => g.stroke = Some("none".into()),
        }
        if style.opacity < 100 {
            g.opacity = Some(f64::from(style.opacity));
        }
        g.reflection = style.reflection.map(f64::from);
        if let Some(frame) = style.frame {
            g.picture_frame = Some(frame.style.name().into());
            g.picture_frame_scale = (frame.scale != 100).then_some(f64::from(frame.scale));
        }
        if let Some(shadow) = style.shadow {
            let (dx, dy) = shadow.offset_xy();
            g.shadow = Some("visible".into());
            g.shadow_offset_x = Some(odf_length(Length::from_pt(dx)));
            g.shadow_offset_y = Some(odf_length(Length::from_pt(dy)));
            g.shadow_color = Some(odf_color(shadow.color));
            g.shadow_opacity = Some(f64::from(shadow.opacity));
            g.shadow_blur = Some(odf_length(shadow.blur));
            match shadow.kind {
                // Named, so that a style may undo the kind of its parent.
                desk_model::ShadowKind::Drop => g.shadow_kind = Some("drop".into()),
                desk_model::ShadowKind::Contact { perspective } => {
                    g.shadow_kind = Some("contact".into());
                    g.shadow_perspective = Some(f64::from(perspective) / 100.0);
                }
                desk_model::ShadowKind::Curved { curvature } => {
                    g.shadow_kind = Some("curved".into());
                    g.shadow_curvature = Some(f64::from(curvature));
                }
            }
        }
        g
    }

    /// An object as an ODF drawing object, its frame moved by `dx`, as
    /// the margin of the text that a paragraph's objects are measured
    /// from.
    pub fn object(
        &mut self,
        object: &Object,
        anchor: &str,
        page: Option<u32>,
        dx: f64,
    ) -> odf::DrawObject {
        // A drawing is written as a group of paths, which other programs
        // show, and the tool of each path (W117).
        if let ObjectKind::Drawing(drawing) = &object.kind {
            let group = group_of_drawing(object, drawing);
            let mut out = self.object(&group, anchor, page, dx);
            // Its paths say how it is turned.
            out.turn = None;
            // The tools of the paths written: a line with no points has
            // none.
            out.drawing = Some(
                drawing
                    .strokes
                    .iter()
                    .filter(|s| !s.points.is_empty())
                    .map(|s| s.tool.name())
                    .collect::<Vec<_>>()
                    .join(" "),
            );
            if let Some(animation) = drawing.animation {
                out.animation_duration =
                    Some(format!("{}", f64::from(animation.duration) / 1000.0));
                out.animation_repeat = animation.repeat;
            }
            return out;
        }
        let upright = object.upright_line();
        let object = upright.as_ref().unwrap_or(object);
        let frame = object.frame;
        let (x, y) = (frame.x.to_pt() - dx, frame.y.to_pt());
        let (w, h) = (frame.width.to_pt(), frame.height.to_pt());
        let mut g = self.look(&object.style);
        if let Anchor::Master(_, pages) = object.anchor {
            g.master_pages = match pages {
                desk_model::MarginPages::Default => None,
                desk_model::MarginPages::First => Some("first".into()),
                desk_model::MarginPages::Left => Some("left".into()),
            };
        }
        let (wrap, through) = odf_wrap(object.wrap);
        g.wrap = Some(wrap.into());
        g.run_through = through.map(Into::into);
        g.margin = Some(odf_length(object.wrap_margin));
        if object.wrap_threshold != Object::WRAP_THRESHOLD {
            g.wrap_threshold = Some(f64::from(object.wrap_threshold));
        }
        if object.contour.is_some() {
            g.wrap_contour = Some(true);
        }
        if object.locked {
            g.protect = Some("position size".into());
        }
        if let ObjectKind::Image(picture) = &object.kind {
            odf_picture_settings(&mut g, object, picture);
        }
        // A line is flipped in the order of its points, and a group in its
        // objects.
        let flips = !matches!(
            object.kind,
            ObjectKind::Shape(Shape::Line { .. }) | ObjectKind::Group(_)
        );
        let mirror: Vec<&str> = [
            (flips && object.flip_horizontal, "horizontal"),
            (flips && object.flip_vertical, "vertical"),
        ]
        .into_iter()
        .filter_map(|(on, name)| on.then_some(name))
        .collect();
        if !mirror.is_empty() {
            g.mirror = Some(mirror.join(" "));
        }
        let rel = if anchor == "page" {
            "page"
        } else {
            "paragraph"
        };
        if anchor == "as-char" {
            // Standing on the baseline, as a character.
            g.vertical_pos = Some("top".into());
            g.vertical_rel = Some("baseline".into());
        } else {
            g.horizontal_pos = Some("from-left".into());
            g.horizontal_rel = Some(rel.into());
            g.vertical_pos = Some("from-top".into());
            g.vertical_rel = Some(rel.into());
        }
        let kind = match &object.kind {
            ObjectKind::Shape(Shape::Rectangle) => odf::DrawKind::Rect {
                corner_radius: None,
            },
            ObjectKind::Shape(Shape::RoundedRectangle { radius }) => odf::DrawKind::Rect {
                corner_radius: Some(odf_length(*radius)),
            },
            ObjectKind::Shape(Shape::Ellipse) => odf::DrawKind::Ellipse,
            ObjectKind::Shape(Shape::Polygon(points)) => odf::DrawKind::Polygon {
                points: points
                    .iter()
                    .map(|&(px, py)| (f64::from(px), f64::from(py)))
                    .collect(),
                view_box: Some((0.0, 0.0, f64::from(POLYGON_SCALE), f64::from(POLYGON_SCALE))),
            },
            ObjectKind::Shape(Shape::Line { .. }) => {
                // From the start to the end, flipped as it is drawn.
                let ((sx, sy), (ex, ey)) =
                    object.line_ends_in(w, h).unwrap_or(((0.0, 0.0), (w, h)));
                odf::DrawKind::Line {
                    x1: odf::Length(x + sx),
                    y1: odf::Length(y + sy),
                    x2: odf::Length(x + ex),
                    y2: odf::Length(y + ey),
                }
            }
            ObjectKind::Shape(Shape::Connection(line)) => {
                let (a, b) = line.ends_in(w, h);
                let joined = |end: Option<NodeId>| {
                    end.filter(|id| self.document.objects().get(*id).is_some())
                        .map(|id| self.shape_id(id))
                };
                // The way it goes, in hundredths of a point on the page,
                // as ODF wants a path beside its ends.
                let unit = |v: f64| (v * 100.0).round();
                let way = line
                    .route((x + a.0, y + a.1), (x + b.0, y + b.1))
                    .into_iter()
                    .map(|segment| match segment {
                        PathSegment::Move(x, y) => format!("M {} {}", unit(x), unit(y)),
                        PathSegment::Line(x, y) => format!("L {} {}", unit(x), unit(y)),
                        PathSegment::Curve(ax, ay, bx, by, x, y) => {
                            let [ax, ay, bx, by, x, y] = [ax, ay, bx, by, x, y].map(unit);
                            format!("C {ax} {ay} {bx} {by} {x} {y}")
                        }
                        PathSegment::Close => "Z".to_owned(),
                    })
                    .collect::<Vec<_>>()
                    .join(" ");
                let kept = |v: Length| (v != Length::ZERO).then(|| odf_length(v));
                odf::DrawKind::Connector {
                    view_box: Some((unit(x), unit(y), unit(w).max(1.0), unit(h).max(1.0))),
                    path: Some(way),
                    x1: odf::Length(x + a.0),
                    y1: odf::Length(y + a.1),
                    x2: odf::Length(x + b.0),
                    y2: odf::Length(y + b.1),
                    start_shape: joined(line.start),
                    end_shape: joined(line.end),
                    line_type: Some(
                        match line.kind {
                            ConnectionKind::Straight => "line",
                            ConnectionKind::Curved => "curve",
                            ConnectionKind::Corner { .. } => "standard",
                        }
                        .into(),
                    ),
                    bend: kept(line.bend),
                    slide: kept(line.slide),
                    offsets: [kept(line.start_offset), kept(line.end_offset)],
                }
            }
            ObjectKind::Shape(
                shape @ (Shape::Star { .. }
                | Shape::RegularPolygon { .. }
                | Shape::Arrow { .. }
                | Shape::Balloon { .. }
                | Shape::Path { .. }
                | Shape::Compound(_)),
            ) => parametric_shape(shape, w, h),
            ObjectKind::Image(picture) => odf::DrawKind::Image {
                href: self.picture(picture),
                // A PNG for the programs that read no SVG or HEIC (W108).
                fallback: crate::picture::png_fallback(picture).map(|png| self.picture(&png)),
                description: object.picture.description.as_deref().map(str::to_owned),
                file_name: picture.name.as_deref().map(str::to_owned),
            },
            ObjectKind::Gallery(gallery) => {
                let mut track = super::Track::new(self.document);
                let shown = gallery.shown_index();
                // The caption of the picture shown is that of the object
                // when each has its own.
                let shown_caption = object
                    .captions
                    .as_deref()
                    .filter(|_| gallery.each_caption)
                    .map(|c| c.caption.paragraphs.clone());
                let images = gallery
                    .images
                    .iter()
                    .enumerate()
                    .map(|(i, image)| {
                        let caption = match &shown_caption {
                            Some(caption) if i == shown => caption,
                            _ => &image.caption,
                        };
                        // Only what is not as in a new gallery is written.
                        let (place, whole) = (image.place, desk_model::ImagePlace::default());
                        let part = |at: i32, usual: i32, of: f64| {
                            (at != usual).then(|| f64::from(at) / of)
                        };
                        odf::GalleryImage {
                            href: self.picture(&image.picture),
                            description: image.description.clone(),
                            file_name: image.picture.name.as_deref().map(str::to_owned),
                            caption: if gallery.each_caption {
                                self.story(caption, &mut track)
                            } else {
                                Vec::new()
                            },
                            scale: part(place.scale.into(), whole.scale.into(), 1.0),
                            x: part(place.x, whole.x, 100.0),
                            y: part(place.y, whole.y, 100.0),
                        }
                    })
                    .collect();
                odf::DrawKind::Gallery {
                    // What other programs show, in a format they read.
                    poster: gallery.shown_image().map(|image| {
                        let png = crate::picture::png_fallback(&image.picture);
                        self.picture(png.as_ref().unwrap_or(&image.picture))
                    }),
                    shown,
                    each_caption: gallery.each_caption,
                    images,
                }
            }
            ObjectKind::Model(model) => {
                let degrees = |v: i32| format!("{}", f64::from(v) / 100.0);
                odf::DrawKind::Media {
                    href: self.model(model),
                    mime_type: Some(model.format().media_type().into()),
                    params: vec![
                        ("Yaw".to_owned(), degrees(model.yaw)),
                        ("Pitch".to_owned(), degrees(model.pitch)),
                        ("Roll".to_owned(), degrees(model.roll)),
                    ],
                    // A picture of it as it is turned, for other programs.
                    poster: crate::picture::model_poster(model, w as f32, h as f32)
                        .map(|p| self.picture(&p)),
                    start: None,
                    stop: None,
                    poster_time: None,
                    repeat: None,
                    duration: None,
                    description: model.description.as_deref().map(str::to_owned),
                    file_name: model.name.as_deref().map(str::to_owned),
                }
            }
            ObjectKind::Media(media) => {
                let seconds = odf_seconds;
                let mut params = vec![(
                    "Loop".to_owned(),
                    (media.repeat != Repeat::None).to_string(),
                )];
                params.push(("Mute".to_owned(), (media.volume == 0).to_string()));
                if media.volume > 0 {
                    let db = 20.0 * (f64::from(media.volume.min(100)) / 100.0).log10();
                    params.push(("VolumeDB".to_owned(), format!("{}", db.round() as i32)));
                }
                odf::DrawKind::Media {
                    href: self.media(media),
                    // As other programs know a movie or a sound to play.
                    mime_type: Some("application/vnd.sun.star.media".into()),
                    params,
                    poster: media.poster.as_ref().map(|p| self.picture(p)),
                    start: (media.start > 0).then(|| seconds(media.start)),
                    stop: media.stop.map(seconds),
                    poster_time: (media.poster_time > 0).then(|| seconds(media.poster_time)),
                    repeat: match media.repeat {
                        Repeat::None => None,
                        Repeat::Loop => Some("loop".into()),
                        Repeat::BackAndForth => Some("back-and-forth".into()),
                    },
                    duration: media.duration.map(seconds),
                    description: media.description.as_deref().map(str::to_owned),
                    file_name: media.name.as_deref().map(str::to_owned),
                }
            }
            ObjectKind::TextBox(text) => {
                g.padding = Some(odf_length(text.inset));
                g.textarea_vertical_align = match text.vertical {
                    VerticalAlignment::Top => None,
                    VerticalAlignment::Middle => Some("middle".into()),
                    VerticalAlignment::Bottom => Some("bottom".into()),
                };
                g.columns = crate::sections::odf_columns(&text.columns, object.text_width());
                if text.top_to_bottom {
                    g.auto_grow_width = text.grows.then_some(true);
                } else {
                    g.auto_grow_height = text.grows.then_some(true);
                    g.auto_grow_width = (text.grows && text.widens).then_some(true);
                }
                g.writing_mode = text_mode(text);
                odf::DrawKind::TextBox {
                    paragraphs: {
                        let mut track = super::Track::new(self.document);
                        self.story(&text.paragraphs, &mut track)
                    },
                    chain_next: text.next.map(|id| self.text_box_name(id)),
                    thread: text.thread,
                }
            }
            ObjectKind::Table(table) => {
                let locale = self.document.locale();
                let document = self.document;
                odf::DrawKind::Table(super::tables::export_table(table, &locale, self, document))
            }
            ObjectKind::Chart(chart) => {
                // Named by the object, apart from those of master pages.
                let href = format!("./Object {}", object.id);
                for (at, picture) in chart.pictures().enumerate() {
                    let image = self.picture(picture);
                    self.fill_images.push(odf::FillImage {
                        name: chart_picture(&href, at),
                        href: image,
                    });
                }
                let locale = self.document.locale();
                let now = desk_model::table::now();
                let chart = &*self.document.chart_shown(object.id, chart, now, &locale);
                let written = super::tables::export_chart(chart, w, h, &locale);
                self.charts.push((href.clone(), written));
                odf::DrawKind::Object {
                    href,
                    desk: serde_json::to_string(chart).ok(),
                    latex: None,
                }
            }
            // MathML in an object of its own, as LibreOffice Math writes
            // it, named by the object (W104).
            ObjectKind::Equation(equation) => {
                let href = format!("./Equation {}", object.id);
                let mathml = odf::read_formula(&equation.mathml)
                    .ok()
                    .flatten()
                    .unwrap_or_else(|| format!("<math xmlns=\"{}\"/>", odf::MATHML));
                self.formulas.push((href.clone(), mathml));
                odf::DrawKind::Object {
                    href,
                    desk: None,
                    latex: equation.latex.as_deref().map(str::to_owned),
                }
            }
            // A draw:g is not turned or flipped: its objects are, about its
            // center.
            // Each with its title and caption (B-081).
            ObjectKind::Group(_) => {
                let mut members = Vec::new();
                for o in object.loosened() {
                    let drawn = self.object(&o, anchor, None, dx);
                    members.push(self.captioned(&o, drawn, true));
                }
                odf::DrawKind::Group(members)
            }
            _ => odf::DrawKind::Rect {
                corner_radius: None,
            },
        };
        let mut text = Vec::new();
        if let (ObjectKind::Shape(_), Some(inside)) = (&object.kind, object.text_box())
            && !inside.paragraphs.is_empty()
        {
            g.padding = Some(odf_length(inside.inset));
            g.textarea_vertical_align = Some(
                match inside.vertical {
                    VerticalAlignment::Top => "top",
                    VerticalAlignment::Middle => "middle",
                    VerticalAlignment::Bottom => "bottom",
                }
                .into(),
            );
            g.columns = crate::sections::odf_columns(&inside.columns, object.text_width());
            g.writing_mode = text_mode(inside);
            let mut track = super::Track::new(self.document);
            text = self.story(&inside.paragraphs, &mut track);
        }
        // The object style it took is the parent of its own, which says
        // all of its look, so that nothing of the parent shows through
        // where the object differs from it.
        let parent = object
            .object_style
            .and_then(|id| self.names.get(&id))
            .cloned();
        if parent.is_some() {
            g.shadow.get_or_insert_with(|| "hidden".into());
            g.opacity.get_or_insert(100.0);
        }
        let framed = matches!(kind, odf::DrawKind::Table(_)) && !self.document.is_presentation();
        let parent = parent.or_else(|| framed.then(|| FRAME.to_owned()));
        let style = self.style(
            "gr",
            odf::Family::Graphic,
            parent,
            None,
            odf::Properties {
                // Where LibreOffice reads the way of the lines. The order of
                // the columns is not that of the letters of a paragraph.
                paragraph: odf::ParagraphProperties {
                    writing_mode: g.writing_mode.filter(|m| *m == odf::WritingMode::TbRl),
                    ..Default::default()
                },
                graphic: g,
                ..Default::default()
            },
        );
        let linked = matches!(&kind, odf::DrawKind::TextBox { .. });
        let mut out = odf::DrawObject::new(kind);
        out.style = Some(style);
        out.text = text;
        out.origin = object.origin.map(|o| format!("{o:016x}"));
        out.link = object.link.as_deref().map(str::to_owned);
        if self.document.is_presentation()
            && let Some((action, address)) = object.link.as_deref().and_then(super::links::action)
        {
            out.link = address.map(str::to_owned);
            out.action = Some(action.to_owned());
        }
        out.keep_proportions = (object.keep_proportions != object.kind.starts_in_proportion())
            .then_some(object.keep_proportions);
        // A placeholder of a page template, and the object of the
        // template that it copies (W095).
        if let Some(placeholder) = &object.placeholder {
            out.placeholder = Some(
                match placeholder.kind {
                    PlaceholderKind::Text => "text",
                    PlaceholderKind::Media => "media",
                }
                .to_owned(),
            );
            out.placeholder_tag = placeholder.tag.as_deref().map(str::to_owned);
            out.placeholder_filled = placeholder.filled;
        }
        out.template_object = object.template_object.map(|id| self.shape_id(id));
        // Where it was before a tracked change moved it (W148).
        out.moved_from = object.moved.and_then(|m| moved_from(self.document, &m));
        out.pin = pin_of(self.document, object.anchor);
        // The comments on the object (W149).
        out.annotations = super::comments::object_annotations(self.document, object);
        if !matches!(object.kind, ObjectKind::Shape(_)) {
            out.contour = object.contour.as_deref().map(<[_]>::to_vec);
            out.contour_parts = object.contour_parts.iter().map(|p| p.to_vec()).collect();
        }
        if linked {
            // Named, for the boxes linked to it to name it.
            out.name = Some(self.text_box_name(object.id));
        }
        if self.joined.contains(&object.id) {
            // With an id, for the connectors that join it to name it.
            out.id = Some(self.shape_id(object.id));
        }
        // Its objects are written where they show, so the group itself
        // is not turned (docs/odf-extensions.md: desk:turn).
        let turns = [
            (object.rotation != 0, ""),
            (object.flip_horizontal, " horizontal"),
            (object.flip_vertical, " vertical"),
        ];
        if matches!(object.kind, ObjectKind::Group(_)) && turns.iter().any(|(on, _)| *on) {
            let mut turn = format!("{}", f64::from(object.rotation) / 100.0);
            turn.extend(turns.iter().filter_map(|(on, way)| on.then_some(*way)));
            out.turn = Some(turn);
        }
        // A slide and a sheet have no place for one, but in a text.
        if anchor == "as-char"
            || !self.document.is_presentation() && self.document.sheets().is_none()
        {
            out.anchor = page.map(|_| "page").or(Some(anchor)).map(str::to_owned);
            out.anchor_page = page.map(|p| p + 1);
        }
        out.width = Some(odf::Length(w));
        out.height = Some(odf::Length(h));
        if object.rotation == 0 {
            out.x = Some(odf::Length(x));
            out.y = Some(odf::Length(y));
        } else {
            // Turned about the corner and moved so that the center stays.
            let angle = (f64::from(object.rotation) / 100.0).to_radians();
            let (sin, cos) = angle.sin_cos();
            let (cx, cy) = (x + w / 2.0, y + h / 2.0);
            let tx = cx - (w / 2.0 * cos + h / 2.0 * sin);
            let ty = cy - (-w / 2.0 * sin + h / 2.0 * cos);
            out.transform = Some(format!(
                "rotate ({angle}) translate ({} {})",
                odf::Length(tx),
                odf::Length(ty)
            ));
        }
        out
    }

    /// An object with a title or a caption that shows, each where
    /// LibreOffice shows it (W122). On a page it is as LibreOffice writes a
    /// caption: in a frame of text, with the paragraphs of its title before
    /// the object, as a character, and those of its caption after. On a slide,
    /// on a sheet and in a group (`member`), where a text holds no object, a
    /// group has the object with a text box for each. `desk:captions` says
    /// which part is which; the object keeps its place, size and rotation.
    pub(super) fn captioned(
        &mut self,
        object: &Object,
        inner: odf::DrawObject,
        member: bool,
    ) -> odf::DrawObject {
        let Some(captions) = object.captions.as_deref() else {
            return inner;
        };
        let (above, below) = captions.shown();
        // A title or a caption turned off keeps its text, hidden at the
        // end (B-081).
        let hidden: Vec<(bool, &desk_model::Caption)> = [true, false]
            .into_iter()
            .map(|title| (title, captions.get(title)))
            .filter(|(_, c)| !c.shown && c.paragraphs.iter().any(|p| !p.is_empty()))
            .collect();
        if above.is_none() && below.is_empty() && hidden.is_empty() {
            return inner;
        }
        let mut track = super::Track::new(self.document);
        let mut part = |name: &str, caption: &desk_model::Caption| CaptionPart {
            name: format!("{name}={}", caption.paragraphs.len()),
            text: self.story(&caption.paragraphs, &mut track),
        };
        let above: Vec<CaptionPart> = above
            .map(|title| part("title", title))
            .into_iter()
            .collect();
        let below: Vec<CaptionPart> = below
            .into_iter()
            .map(|caption| {
                let title = std::ptr::eq(caption, &captions.title);
                part(if title { "title" } else { "caption" }, caption)
            })
            .collect();
        let mut hidden: Vec<CaptionPart> = hidden
            .into_iter()
            .map(|(title, caption)| part(if title { "title-off" } else { "caption-off" }, caption))
            .collect();
        for written in hidden.iter_mut().flat_map(|part| &mut part.text) {
            self.hide_text(written);
        }
        let names = |parts: &[CaptionPart]| -> Vec<String> {
            parts.iter().map(|part| part.name.clone()).collect()
        };
        let mut value = [
            names(&above),
            vec!["object".into()],
            names(&below),
            names(&hidden),
        ]
        .concat();
        // A title below that is turned off keeps its place.
        if captions.title_below && !captions.title.shown {
            value.push("title-below".into());
        }
        let has_pages = !self.document.is_presentation() && self.document.sheets().is_none();
        let in_text = inner.anchor.as_deref() == Some("as-char");
        let mut outer = if in_text || (has_pages && !member) {
            self.captioned_frame(object, inner, above, below, hidden)
        } else {
            self.captioned_group(object, inner, above, below, hidden)
        };
        outer.captions = Some(value.join(" "));
        outer
    }

    /// Hides a paragraph with a style of its own.
    fn hide_text(&mut self, written: &mut odf::Paragraph) {
        // An automatic style cannot be a parent: its own parent and
        // properties are taken, with the text hidden.
        let named = written.style.take();
        let own = named.as_deref().and_then(|name| {
            self.automatic
                .iter()
                .find(|s| s.family == odf::Family::Paragraph && s.name == name)
        });
        let (parent, list, mut properties) = match own {
            Some(s) => (s.parent.clone(), s.list_style.clone(), s.properties.clone()),
            None => (named, None, odf::Properties::default()),
        };
        properties.text.hidden = true;
        let prefix = if self.master { "MOP" } else { "OP" };
        written.style = Some(self.style(prefix, odf::Family::Paragraph, parent, list, properties));
    }

    /// The object with its title and caption in the text of a frame, which
    /// stands where the object does, as it moves.
    fn captioned_frame(
        &mut self,
        object: &Object,
        mut inner: odf::DrawObject,
        above: Vec<CaptionPart>,
        below: Vec<CaptionPart>,
        hidden: Vec<CaptionPart>,
    ) -> odf::DrawObject {
        let anchor = inner.anchor.take();
        let anchor_page = inner.anchor_page.take();
        let z_index = inner.z_index.take();
        // The object keeps its place in its own attributes, which a
        // program that reads it as a character leaves aside; the frame
        // starts higher by about the title, which other programs show
        // above the object.
        let (x, y) = corner(object, &inner);
        let above_lines = lines_of(&above);
        let y = y.map(|y| odf::Length(y.0 - room(above_lines)));
        let width = inner.width;
        inner.anchor = Some("as-char".into());
        inner.style = inner.style.map(|name| self.in_a_line(name));
        let shown = above_lines + lines_of(&below);
        let mut paragraphs: Vec<odf::Paragraph> = above.into_iter().flat_map(|p| p.text).collect();
        let style = paragraphs.first().and_then(|p| p.style.clone());
        paragraphs.push(odf::Paragraph {
            style,
            spans: vec![odf::Span {
                field: Some(odf::Field::Object(Box::new(inner))),
                ..odf::Span::default()
            }],
            ..odf::Paragraph::default()
        });
        paragraphs.extend(below.into_iter().chain(hidden).flat_map(|p| p.text));
        let mut g = frame_of_text();
        let (wrap, through) = odf_wrap(object.wrap);
        g.wrap = Some(wrap.into());
        g.run_through = through.map(Into::into);
        g.margin = Some(odf_length(object.wrap_margin));
        if anchor.as_deref() == Some("as-char") {
            g.vertical_pos = Some("top".into());
            g.vertical_rel = Some("baseline".into());
        } else {
            let rel = if anchor.as_deref() == Some("page") {
                "page"
            } else {
                "paragraph"
            };
            g.horizontal_pos = Some("from-left".into());
            g.horizontal_rel = Some(rel.into());
            g.vertical_pos = Some("from-top".into());
            g.vertical_rel = Some(rel.into());
        }
        let parent = (!self.document.is_presentation()).then(|| FRAME.to_owned());
        let mut outer = self.text_frame(paragraphs, g, parent);
        outer.anchor = anchor;
        outer.anchor_page = anchor_page;
        outer.z_index = z_index;
        outer.x = x;
        outer.y = y;
        outer.width = width;
        // As high as the object and a line of each paragraph at the least.
        let height = object.frame.height.to_pt() + room(shown);
        outer.height = Some(odf::Length(height));
        outer.grows = true;
        outer
    }

    /// The object and a text box for its title and its caption, in a group.
    fn captioned_group(
        &mut self,
        object: &Object,
        mut inner: odf::DrawObject,
        above: Vec<CaptionPart>,
        below: Vec<CaptionPart>,
        hidden: Vec<CaptionPart>,
    ) -> odf::DrawObject {
        let (x, y) = corner(object, &inner);
        let y = y.map_or(0.0, |y| y.0);
        let bottom = y + object.frame.height.to_pt();
        let width = Some(odf_length(object.frame.width));
        let mut boxed = |part: CaptionPart, y: f64| {
            let height = part.text.len() as f64 * CAPTION_LINE;
            let mut drawn = self.text_frame(part.text, frame_of_text(), None);
            drawn.anchor.clone_from(&inner.anchor);
            drawn.anchor_page = inner.anchor_page;
            (drawn.x, drawn.y) = (x, Some(odf::Length(y)));
            (drawn.width, drawn.height) = (width, Some(odf::Length(height)));
            (drawn, y + height)
        };
        let mut members = Vec::new();
        let top = y - room(lines_of(&above));
        members.extend(above.into_iter().map(|part| boxed(part, top).0));
        let at = members.len();
        let mut next = bottom;
        for part in below {
            let (drawn, end) = boxed(part, next);
            next = end;
            members.push(drawn);
        }
        for part in hidden {
            let (mut drawn, _) = boxed(part, bottom);
            drawn.hidden = true;
            members.push(drawn);
        }
        let mut outer = odf::DrawObject::new(odf::DrawKind::Group(Vec::new()));
        outer.anchor.clone_from(&inner.anchor);
        outer.anchor_page = inner.anchor_page;
        outer.z_index = inner.z_index.take();
        members.insert(at, inner);
        outer.kind = odf::DrawKind::Group(members);
        outer
    }

    /// A frame of text with a style of its own.
    fn text_frame(
        &mut self,
        paragraphs: Vec<odf::Paragraph>,
        graphic: odf::GraphicProperties,
        parent: Option<String>,
    ) -> odf::DrawObject {
        let properties = odf::Properties {
            graphic,
            ..Default::default()
        };
        let mut frame = odf::DrawObject::new(odf::DrawKind::TextBox {
            paragraphs,
            chain_next: None,
            thread: false,
        });
        frame.style = Some(self.style("gr", odf::Family::Graphic, parent, None, properties));
        frame
    }

    /// The style of an object, by its name, for the same object as a
    /// character of a frame: on the line, with no room around it, and over
    /// the frame.
    fn in_a_line(&mut self, name: String) -> String {
        let graphic = |s: &&odf::Style| s.family == odf::Family::Graphic && s.name == name;
        let Some(own) = self.automatic.iter().find(graphic) else {
            return name;
        };
        let (parent, mut properties) = (own.parent.clone(), own.properties.clone());
        let g = &mut properties.graphic;
        g.margin = None;
        (g.horizontal_pos, g.horizontal_rel) = (None, None);
        g.vertical_pos = Some("top".into());
        g.vertical_rel = Some("baseline".into());
        g.run_through = Some("foreground".into());
        self.style("gr", odf::Family::Graphic, parent, None, properties)
    }
}

/// A title or a caption as it is written: its part of `desk:captions`, and
/// its paragraphs.
struct CaptionPart {
    name: String,
    text: Vec<odf::Paragraph>,
}

/// About the height of a line of a caption, in points.
const CAPTION_LINE: f64 = 14.0;

fn lines_of(parts: &[CaptionPart]) -> usize {
    parts.iter().map(|part| part.text.len()).sum()
}

/// About the height of the lines of a caption with the space beside the
/// object, in points.
fn room(lines: usize) -> f64 {
    if lines == 0 {
        0.0
    } else {
        lines as f64 * CAPTION_LINE + 4.0
    }
}

/// Where the corner of an object is, which a turned one says in its
/// transform alone.
fn corner(object: &Object, drawn: &odf::DrawObject) -> (Option<odf::Length>, Option<odf::Length>) {
    let turned = drawn.transform.is_some();
    let frame = |l: Length| turned.then(|| odf_length(l));
    (
        drawn.x.or_else(|| frame(object.frame.x)),
        drawn.y.or_else(|| frame(object.frame.y)),
    )
}

/// The look of the frame of a title or a caption: none.
fn frame_of_text() -> odf::GraphicProperties {
    odf::GraphicProperties {
        fill: Some("none".into()),
        stroke: Some("none".into()),
        padding: Some(odf::Length(0.0)),
        ..odf::GraphicProperties::default()
    }
}

/// A drawing as a group of paths on the page, as other programs show it
/// (W117): an open path for each line, along its points, in its colour and
/// width, and a closed one for each fill, filled with its colour, flipped
/// into their points; the group turns them as the drawing is. The paths have
/// identifiers of their own, which name no object of the document.
fn group_of_drawing(object: &Object, drawing: &desk_model::Drawing) -> Object {
    let f = object.frame;
    let (w, h) = (f.width.to_pt(), f.height.to_pt());
    let (fx, fy) = (f.x.to_pt(), f.y.to_pt());
    let scale = f64::from(POLYGON_SCALE);
    let members: Vec<Object> = drawing
        .strokes
        .iter()
        .enumerate()
        .filter_map(|(i, stroke)| {
            let points: Vec<(f64, f64)> = stroke
                .points_in(w, h)
                .into_iter()
                .map(|(x, y)| {
                    (
                        if object.flip_horizontal { w - x } else { x },
                        if object.flip_vertical { h - y } else { y },
                    )
                })
                .collect();
            let (mut x0, mut y0, mut x1, mut y1) = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
            for &(x, y) in &points {
                (x0, y0, x1, y1) = (x0.min(x), y0.min(y), x1.max(x), y1.max(y));
            }
            if points.is_empty() {
                return None;
            }
            let (pw, ph) = ((x1 - x0).max(0.01), (y1 - y0).max(0.01));
            let part =
                |v: f64, origin: f64, size: f64| ((v - origin) / size * scale).round() as i32;
            let mut path: Vec<desk_model::PathPoint> = points
                .iter()
                .map(|&(x, y)| desk_model::PathPoint::corner(part(x, x0, pw), part(y, y0, ph)))
                .collect();
            // A dot is a path of two points in one place.
            if path.len() == 1 {
                path.push(path[0]);
            }
            let fill = stroke.tool == desk_model::DrawingTool::Fill;
            let id = NodeId::new(u64::MAX - i as u64)?;
            let mut member = Object::new(
                id,
                ObjectKind::Shape(Shape::Path {
                    points: path.into(),
                    closed: fill,
                }),
                Frame::from_pt(fx + x0, fy + y0, pw, ph),
            );
            member.anchor = object.anchor;
            member.rotation = 0;
            if fill {
                member.style.fill = Some(Fill::Color(stroke.color));
                member.style.stroke = None;
            } else {
                member.style.fill = None;
                member.style.stroke = Some(Stroke::new(stroke.color, stroke.width));
            }
            // The group turns its paths as it is written.
            Some(member)
        })
        .collect();
    let mut group = object.clone();
    group.kind = ObjectKind::Group(members.into());
    group.flip_horizontal = false;
    group.flip_vertical = false;
    group
}

/// The drawing that a group of paths written by Desk is (W117), from the
/// tools of its paths, with its frame on the page: none when the paths
/// are not those of a drawing, as when another program changed them.
fn drawing_of_group(
    children: &[Object],
    tools: &str,
    duration: Option<&str>,
    repeat: bool,
) -> Option<(Frame, i32, desk_model::Drawing)> {
    let tools: Vec<desk_model::DrawingTool> = tools
        .split_whitespace()
        .map(desk_model::DrawingTool::from_name)
        .collect::<Option<_>>()?;
    if tools.len() != children.len() || tools.len() > desk_model::MAX_DRAWING_STROKES {
        return None;
    }
    let mut strokes: Vec<desk_model::NewStroke> = Vec::with_capacity(tools.len());
    for (child, tool) in children.iter().zip(tools) {
        let ObjectKind::Shape(Shape::Path { points, .. }) = &child.kind else {
            return None;
        };
        if points.len() > desk_model::MAX_STROKE_POINTS {
            return None;
        }
        let f = child.frame;
        let (w, h) = (f.width.to_pt(), f.height.to_pt());
        let (cx, cy) = (f.x.to_pt() + w / 2.0, f.y.to_pt() + h / 2.0);
        let (sin, cos) = (f64::from(child.rotation) / 100.0).to_radians().sin_cos();
        let scale = f64::from(POLYGON_SCALE);
        // Each point on the page, turned as the path is.
        let on_page = points
            .iter()
            .map(|p| {
                let (mut dx, mut dy) = (
                    f64::from(p.at.0) / scale * w - w / 2.0,
                    f64::from(p.at.1) / scale * h - h / 2.0,
                );
                if child.flip_horizontal {
                    dx = -dx;
                }
                if child.flip_vertical {
                    dy = -dy;
                }
                (cx + dx * cos + dy * sin, cy - dx * sin + dy * cos)
            })
            .collect();
        let (color, width) = match tool {
            desk_model::DrawingTool::Fill => match child.style.fill {
                Some(Fill::Color(color)) => (color, Length::ZERO),
                _ => return None,
            },
            _ => {
                let stroke = child.style.stroke?;
                (stroke.color, stroke.width)
            }
        };
        strokes.push(desk_model::NewStroke {
            tool,
            color,
            width,
            points: on_page,
        });
    }
    // Paths turned alike are a drawing turned so much: its points are
    // turned back around the middle of the paths, and its frame turned
    // with them.
    let rotation = children.first().map_or(0, |c| c.rotation);
    let turned = rotation != 0 && children.iter().all(|c| c.rotation == rotation);
    let (mut x0, mut y0, mut x1, mut y1) = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
    for child in children {
        let f = child.frame;
        (x0, y0) = (x0.min(f.x.to_pt()), y0.min(f.y.to_pt()));
        x1 = x1.max(f.x.to_pt() + f.width.to_pt());
        y1 = y1.max(f.y.to_pt() + f.height.to_pt());
    }
    let middle = ((x0 + x1) / 2.0, (y0 + y1) / 2.0);
    let (sin, cos) = (f64::from(rotation) / 100.0).to_radians().sin_cos();
    if turned {
        for stroke in &mut strokes {
            for p in &mut stroke.points {
                let (dx, dy) = (p.0 - middle.0, p.1 - middle.1);
                *p = (
                    middle.0 + dx * cos - dy * sin,
                    middle.1 + dx * sin + dy * cos,
                );
            }
        }
    }
    let ((x, y, w, h), strokes) = desk_model::drawing_frame(&strokes)?;
    let (x, y) = if turned {
        // The middle of the frame, turned onto the page.
        let (dx, dy) = (x + w / 2.0 - middle.0, y + h / 2.0 - middle.1);
        let (cx, cy) = (
            middle.0 + dx * cos + dy * sin,
            middle.1 - dx * sin + dy * cos,
        );
        (cx - w / 2.0, cy - h / 2.0)
    } else {
        (x, y)
    };
    let animation = duration
        .and_then(|d| d.trim().parse::<f64>().ok())
        .filter(|d| d.is_finite() && *d > 0.0)
        .map(|seconds| desk_model::DrawingAnimation {
            duration: ((seconds * 1000.0).round().min(f64::from(u32::MAX)) as u32).clamp(
                *desk_model::ANIMATION_DURATION.start(),
                *desk_model::ANIMATION_DURATION.end(),
            ),
            repeat,
        });
    Some((
        Frame::from_pt(x, y, w, h),
        if turned { rotation } else { 0 },
        desk_model::Drawing {
            strokes: strokes.into(),
            animation,
        },
    ))
}

/// The spans that hold the places of objects in paragraphs and in the
/// notes in them, by the names of the places: more than one where a
/// master page copies the headers of another (W098).
fn collect_placeholders<'a>(
    paragraphs: impl Iterator<Item = &'a mut odf::Paragraph>,
    out: &mut HashMap<String, Vec<&'a mut odf::Span>>,
) {
    for paragraph in paragraphs {
        for span in paragraph.spans.iter_mut() {
            let name = match &span.field {
                Some(odf::Field::Object(o)) => o.name.clone(),
                _ => None,
            };
            if let Some(name) = name {
                out.entry(name).or_default().push(span);
                continue;
            }
            if let Some(odf::Field::Note(note)) = &mut span.field {
                collect_placeholders(note.body.iter_mut(), out);
            }
        }
    }
}

/// Takes out the places of objects that were not written, in paragraphs
/// and in the notes in them.
fn drop_placeholders<'a>(
    paragraphs: impl Iterator<Item = &'a mut odf::Paragraph>,
    stray: &[String],
) {
    for paragraph in paragraphs {
        paragraph.spans.retain(|span| match &span.field {
            Some(odf::Field::Object(o)) => o.name.as_ref().is_none_or(|n| !stray.contains(n)),
            _ => true,
        });
        for span in &mut paragraph.spans {
            if let Some(odf::Field::Note(note)) = &mut span.field {
                drop_placeholders(note.body.iter_mut(), stray);
            }
        }
    }
}

/// The objects in the texts of the objects written (W106), each written
/// as a character once, when a text first marks it.
struct Nested {
    /// The object in the text that each place names, and where it is
    /// among the objects, from the back.
    names: HashMap<String, (NodeId, usize)>,
    /// Those written already, by the names of their places.
    drawn: HashMap<String, odf::DrawObject>,
    /// The names of the objects whose texts are being written, each in
    /// the text of the one before.
    within: Vec<String>,
}

impl Nested {
    fn new(document: &Document) -> Self {
        let names = document
            .objects()
            .iter()
            .enumerate()
            .filter(|(_, o)| o.anchor == Anchor::InText)
            .map(|(z, o)| (inline_placeholder(o.id), (o.id, z)))
            .collect();
        Self {
            names,
            drawn: HashMap::new(),
            within: Vec::new(),
        }
    }

    /// The object in the text that a place names, written as a character
    /// with the objects in its own text; none for one not in the
    /// document, for one whose text is being written, and deeper than
    /// [`NESTED_TEXT_DEPTH`].
    fn object(&mut self, exporter: &mut Exporter<'_>, name: &str) -> Option<odf::DrawObject> {
        if self.within.iter().any(|w| w == name) || self.within.len() >= NESTED_TEXT_DEPTH {
            return None;
        }
        if let Some(drawn) = self.drawn.get(name) {
            return Some(drawn.clone());
        }
        let &(id, z) = self.names.get(name)?;
        let document = exporter.document;
        let object = document.objects().get(id)?;
        let mut drawn = exporter.object(object, "as-char", None, 0.0);
        drawn.x = None;
        drawn.y = None;
        drawn.z_index = Some(z as u32);
        self.within.push(name.to_owned());
        self.fill(exporter, &mut drawn);
        self.within.pop();
        let drawn = exporter.captioned(object, drawn, false);
        self.drawn.insert(name.to_owned(), drawn.clone());
        Some(drawn)
    }

    /// Writes in the places of the marks in the text of a drawn object,
    /// and in those of the objects of a group, the objects they hold, and
    /// takes out the places of the others.
    fn fill(&mut self, exporter: &mut Exporter<'_>, drawn: &mut odf::DrawObject) {
        self.fill_paragraphs(exporter, &mut drawn.text);
        match &mut drawn.kind {
            odf::DrawKind::TextBox { paragraphs, .. } => self.fill_paragraphs(exporter, paragraphs),
            odf::DrawKind::Table(table) => {
                for cell in table.rows.iter_mut().flat_map(|r| r.cells.iter_mut()) {
                    self.fill_paragraphs(exporter, &mut cell.paragraphs);
                }
            }
            odf::DrawKind::Group(members) => {
                for member in members {
                    self.fill(exporter, member);
                }
            }
            _ => {}
        }
    }

    fn fill_paragraphs(&mut self, exporter: &mut Exporter<'_>, paragraphs: &mut [odf::Paragraph]) {
        for paragraph in paragraphs {
            paragraph.spans.retain_mut(|span| {
                let Some(odf::Field::Object(object)) = &mut span.field else {
                    return true;
                };
                let place = object.name.clone().filter(|name| is_placeholder(name));
                let Some(name) = place else {
                    // An object of a group, in the frame of its title and
                    // caption.
                    self.fill(exporter, object);
                    return true;
                };
                match self.object(exporter, &name) {
                    Some(drawn) => {
                        span.field = Some(odf::Field::Object(Box::new(drawn)));
                        true
                    }
                    None => false,
                }
            });
        }
    }
}

/// The paragraphs of the headers and footers of a master page.
fn master_paragraphs(page: &mut odf::MasterPage) -> impl Iterator<Item = &mut odf::Paragraph> {
    [
        &mut page.header,
        &mut page.header_first,
        &mut page.header_left,
        &mut page.footer,
        &mut page.footer_first,
        &mut page.footer_left,
    ]
    .into_iter()
    .flatten()
    // Its three fields (W096).
    .flat_map(|part| {
        part.paragraphs
            .iter_mut()
            .chain(part.centre.iter_mut())
            .chain(part.right.iter_mut())
    })
}

/// Writes the objects of a document: those fixed on pages before the
/// first paragraph, and those that move with a paragraph in it.
pub(super) fn export_objects(exporter: &mut Exporter<'_>, out: &mut odf::TextDocument) {
    let document = exporter.document;
    super::tables::export_table_styles(document, out);
    // The object styles, among the named styles, with the kind of object
    // each is for and the default of each kind (MOD-04, MOD-07).
    let object_styles = document.object_styles();
    for style in object_styles.iter() {
        let name = exporter.names[&style.id].clone();
        let mut graphic = exporter.look(&style.graphic);
        graphic.object_style = Some(style.kind.name().to_owned());
        graphic.default_object_style = object_styles.is_default(style.id).then_some(true);
        let mut properties = odf::Properties::default();
        // How it sets the text of a shape or a text box (PXV-10, B-300).
        if let Some(text) = &style.text {
            graphic.padding = Some(odf_length(text.inset));
            graphic.textarea_vertical_align = Some(
                match text.vertical {
                    VerticalAlignment::Top => "top",
                    VerticalAlignment::Middle => "middle",
                    VerticalAlignment::Bottom => "bottom",
                }
                .into(),
            );
            graphic.text_box_paragraph_style = text
                .paragraph_style
                .and_then(|id| exporter.names.get(&id).cloned());
            let direction = text.paragraph.direction;
            properties.paragraph = paragraph_properties(
                &text.paragraph,
                direction.is_some_and(desk_model::Direction::is_rtl),
            );
            properties.text = text_properties(
                &text.character,
                &desk_model::CharFormat::default(),
                exporter.text_fills,
            );
        }
        // How the body goes around new text boxes, when the document set it.
        if style.kind == desk_model::ObjectStyleKind::TextBox
            && object_styles.is_default(style.id)
            && object_styles.text_box_wrap() != Wrap::Through
        {
            let (wrap, through) = odf_wrap(object_styles.text_box_wrap());
            graphic.wrap = Some(wrap.into());
            graphic.run_through = through.map(Into::into);
        }
        properties.graphic = graphic;
        out.styles.push(odf::Style {
            display_name: (name != *style.name).then(|| style.name.to_string()),
            name,
            family: odf::Family::Graphic,
            properties,
            ..odf::Style::default()
        });
    }
    let indexes: HashMap<NodeId, usize> = document
        .body()
        .iter()
        .enumerate()
        .map(|(i, p)| (p.id(), i))
        .collect();
    let left = document.page_setup().margin_left.to_pt();
    // Where the marks of the objects in the text were written, in the
    // body and its notes.
    let mut placeholders: HashMap<String, Vec<&mut odf::Span>> = HashMap::new();
    collect_placeholders(out.body.iter_mut(), &mut placeholders);
    let mut nested = Nested::new(document);
    let mut floating = Vec::new();
    for (z, object) in document.objects().iter().enumerate() {
        if object.anchor == Anchor::InText {
            // In the line of the text, where its mark is (OBJ-01).
            if let Some(spans) = placeholders.remove(&inline_placeholder(object.id))
                && let Some(drawn) = nested.object(exporter, &inline_placeholder(object.id))
            {
                for span in spans {
                    span.field = Some(odf::Field::Object(Box::new(drawn.clone())));
                }
            }
            continue;
        }
        if object.anchor.is_master() {
            // In the master page of its section, with the headers.
            continue;
        }
        floating.push((z, object));
    }
    // A mark without its object is left out.
    let stray: Vec<String> = placeholders.into_keys().collect();
    drop_placeholders(out.body.iter_mut(), &stray);
    for (z, object) in floating {
        if let Anchor::Sheet(sheet) = object.anchor {
            let mut drawn = exporter.object(object, "page", None, 0.0);
            nested.fill(exporter, &mut drawn);
            super::sheets::export_object(exporter, out, object, sheet, z, drawn);
            continue;
        }
        let at = match object.anchor {
            Anchor::Paragraph(id, _) => indexes.get(&id).copied(),
            Anchor::Page(_) | Anchor::InText | Anchor::Master(..) | Anchor::Sheet(_) => None,
        };
        let mut drawn = match (object.anchor, at) {
            (Anchor::Paragraph(..), Some(_)) => exporter.object(object, "paragraph", None, left),
            (Anchor::Page(page), _) => exporter.object(object, "page", Some(page), 0.0),
            (Anchor::Paragraph(..) | Anchor::InText, None) => {
                exporter.object(object, "page", Some(0), 0.0)
            }
            (Anchor::InText | Anchor::Master(..) | Anchor::Sheet(_), _) => continue,
        };
        drawn.z_index = Some(z as u32);
        nested.fill(exporter, &mut drawn);
        let drawn = exporter.captioned(object, drawn, false);
        // On its slide, in a presentation, which has no text and writes
        // nothing off its slides (SF-13).
        let drawn = if out.slides.is_some() {
            let page = match object.anchor {
                Anchor::Page(page) => page,
                _ => 0,
            };
            match super::slides::on_slide(out, page, drawn) {
                Some(drawn) => drawn,
                None => continue,
            }
        } else {
            drawn
        };
        match at.and_then(|i| out.body.get_mut(i)) {
            Some(paragraph) => paragraph.frames.push(drawn),
            None => out.page_objects.push(drawn),
        }
    }
    export_page_templates(exporter, out);
    // The pictures that fill the parts of a chart style, whose place is the name
    // of the folder that a chart has (T127).
    for (place, style) in exporter.document.chart_styles().iter().enumerate() {
        for (at, picture) in style.look.pictures().enumerate() {
            let href = exporter.picture(picture);
            let name = chart_picture(&style_folder(place), at);
            exporter.fill_images.push(odf::FillImage { name, href });
        }
    }
    out.gradients = std::mem::take(&mut exporter.gradients);
    out.markers = std::mem::take(&mut exporter.markers);
    out.data_styles = std::mem::take(&mut exporter.data_styles);
    out.validations = std::mem::take(&mut exporter.validations.1);
    out.stroke_dashes = std::mem::take(&mut exporter.stroke_dashes);
    out.fill_images = std::mem::take(&mut exporter.fill_images);
    out.charts.append(&mut exporter.charts);
    out.formulas.append(&mut exporter.formulas);
}

/// The page templates of a page layout document, with the pages from 1
/// that come from each (W095, odf-extensions.md). The objects of a
/// template are on page 1, each with the `xml:id` that the objects
/// copied from it name.
fn export_page_templates(exporter: &mut Exporter<'_>, out: &mut odf::TextDocument) {
    let document = exporter.document;
    if document.page_setup().layout_pages.is_none() {
        return;
    }
    let templates = document.page_templates();
    for template in templates.templates.iter() {
        let pages = templates
            .pages
            .iter()
            .enumerate()
            .filter(|(_, n)| n.as_deref() == Some(&*template.name))
            .map(|(i, _)| i as u32 + 1)
            .collect();
        let objects = template
            .objects
            .iter()
            .enumerate()
            .map(|(z, object)| {
                let mut drawn = exporter.object(object, "page", Some(0), 0.0);
                drawn.z_index = Some(z as u32);
                drawn.id = Some(exporter.shape_id(object.id));
                // A connector joins shapes of the template, which are not
                // among the objects of the document.
                if let (
                    ObjectKind::Shape(Shape::Connection(line)),
                    odf::DrawKind::Connector {
                        start_shape,
                        end_shape,
                        ..
                    },
                ) = (&object.kind, &mut drawn.kind)
                {
                    let joined = |end: Option<NodeId>| {
                        end.filter(|id| template.objects.iter().any(|o| o.id == *id))
                            .map(|id| exporter.shape_id(id))
                    };
                    *start_shape = joined(line.start);
                    *end_shape = joined(line.end);
                }
                // With its title and caption (B-081).
                exporter.captioned(object, drawn, false)
            })
            .collect();
        // What fills its pages, with its gradient or picture (B-091).
        let background = template
            .background
            .as_ref()
            .map(|fill| exporter.text_fills.page_fill(fill));
        out.page_templates.push(odf::PageTemplate {
            name: template.name.to_string(),
            pages,
            objects,
            background,
            guides: template.guides.iter().map(super::fixed_guide).collect(),
        });
    }
}

/// Writes the objects of the masters of the sections in their master
/// pages, with their styles among the automatic styles of `styles.xml`
/// (INT-05). `masters` names the master page of each section that has
/// one; the objects of another go on the first.
#[allow(clippy::too_many_arguments)]
pub(super) fn export_master_objects(
    document: &Document,
    names: &HashMap<desk_model::StyleId, String>,
    masters: &HashMap<NodeId, String>,
    pictures: &mut Vec<(String, Vec<u8>)>,
    text_fills: &mut super::TextFills,
    list_overrides: &mut super::ListOverrides,
    comments: &super::CommentMarks,
    out: &mut odf::TextDocument,
) {
    let mut automatic = std::mem::take(&mut out.master_styles);
    let mut exporter = Exporter {
        document,
        names,
        numbers: numbers(document),
        joined: joined(document),
        automatic: &mut automatic,
        prefixes: HashMap::new(),
        indexes: Default::default(),
        rule_looks: HashMap::new(),
        pictures,
        gradients: std::mem::take(&mut out.gradients),
        markers: std::mem::take(&mut out.markers),
        stroke_dashes: std::mem::take(&mut out.stroke_dashes),
        fill_images: std::mem::take(&mut out.fill_images),
        charts: Vec::new(),
        formulas: Vec::new(),
        data_styles: Vec::new(),
        validations: Default::default(),
        text_fills,
        list_overrides,
        comments,
        master: true,
    };
    // The objects in the lines of the headers and footers (EST-12), with
    // the styles of the master pages.
    let mut nested = Nested::new(document);
    {
        let mut placeholders: HashMap<String, Vec<&mut odf::Span>> = HashMap::new();
        collect_placeholders(master_paragraphs(&mut out.master), &mut placeholders);
        for (_, page) in &mut out.masters {
            collect_placeholders(master_paragraphs(page), &mut placeholders);
        }
        for object in document.objects().iter() {
            if object.anchor != Anchor::InText {
                continue;
            }
            if let Some(spans) = placeholders.remove(&inline_placeholder(object.id))
                && let Some(drawn) = nested.object(&mut exporter, &inline_placeholder(object.id))
            {
                for span in spans {
                    span.field = Some(odf::Field::Object(Box::new(drawn.clone())));
                }
            }
        }
        let stray: Vec<String> = placeholders.into_keys().collect();
        drop_placeholders(master_paragraphs(&mut out.master), &stray);
        for (_, page) in &mut out.masters {
            drop_placeholders(master_paragraphs(page), &stray);
        }
    }
    // The master pages of sections with only a background of their own
    // copy the master objects of the section whose headers they show
    // (W098).
    let copies = super::background_masters(document);
    for (z, object) in document.objects().iter().enumerate() {
        let Anchor::Master(section, _) = object.anchor else {
            continue;
        };
        let mut drawn = exporter.object(object, "page", None, 0.0);
        drawn.z_index = Some(z as u32);
        nested.fill(&mut exporter, &mut drawn);
        // With its title and caption (B-081).
        let drawn = exporter.captioned(object, drawn, false);
        for (copy, _) in copies.iter().filter(|(_, of)| **of == section) {
            if let Some(name) = masters.get(copy)
                && let Some((_, page)) = out.masters.iter_mut().find(|(n, _)| n == name)
            {
                page.objects.push(drawn.clone());
            }
        }
        let name = section.and_then(|id| masters.get(&id));
        let page = match name {
            Some(name) => out
                .masters
                .iter_mut()
                .find(|(n, _)| n == name)
                .map(|(_, page)| page),
            None => None,
        };
        page.unwrap_or(&mut out.master).objects.push(drawn);
    }
    out.gradients = std::mem::take(&mut exporter.gradients);
    out.markers = std::mem::take(&mut exporter.markers);
    out.stroke_dashes = std::mem::take(&mut exporter.stroke_dashes);
    out.fill_images = std::mem::take(&mut exporter.fill_images);
    out.charts.append(&mut exporter.charts);
    out.formulas.append(&mut exporter.formulas);
    out.master_data_styles = std::mem::take(&mut exporter.data_styles);
    out.master_styles = automatic;
}

/// The drawing objects of a master page as objects of the master of
/// `section` (INT-05), read with the styles of `styles.xml`; and those
/// that move with the paragraphs of its headers and footers, which Desk
/// puts on the master too, below the top of the header or the footer by
/// `offset`, as `framed` gives them.
pub(super) fn import_master_objects(
    source: &Source<'_>,
    master: &odf::MasterPage,
    section: Option<NodeId>,
    framed: &[(Vec<odf::DrawObject>, f64)],
    document: &mut Document,
    paragraph: &mut ReadParagraph<'_>,
) -> Result<(), FilterError> {
    let on_page = master
        .objects
        .iter()
        .map(|o| odf::DrawObject {
            anchor: Some("page".into()),
            anchor_page: None,
            ..o.clone()
        })
        .collect();
    let mut parts: Vec<(Vec<odf::DrawObject>, bool, f64)> = vec![(on_page, false, 0.0)];
    for (frames, offset) in framed {
        let frames = frames
            .iter()
            // Those in the line of the text are not read yet.
            .filter(|o| o.anchor.as_deref() != Some("as-char"))
            .map(|o| odf::DrawObject {
                anchor: Some("paragraph".into()),
                ..o.clone()
            })
            .collect();
        parts.push((frames, true, *offset));
    }
    let first = document.body().get(0).map(Paragraph::id);
    for (objects, in_text, offset) in parts {
        let before = document.objects().len();
        let anchor = first.filter(|_| in_text);
        let objects = objects.iter().map(|o| (o, anchor)).collect();
        place_objects(source, document, objects, &HashMap::new(), paragraph)?;
        let added = document.objects().from(before);
        for mut object in added {
            // The objects in texts and cells of those of the part stay in
            // their lines (W106).
            if object.anchor == Anchor::InText {
                continue;
            }
            let pages = match object.anchor {
                Anchor::Master(_, pages) => pages,
                _ => desk_model::MarginPages::Default,
            };
            object.anchor = Anchor::Master(section, pages);
            object.frame.y = object.frame.y + Length::from_pt(offset);
            document.apply(Op::ReplaceObject { object })?;
        }
    }
    Ok(())
}

/// The polygons of `desk:alpha-kept`: each of `x y` pairs, separated by
/// semicolons; none when there is no polygon of three points or more.
fn alpha_kept(value: &str) -> Option<desk_model::AlphaOutline> {
    let scale = POLYGON_SCALE;
    let polygons: Vec<Arc<[(i32, i32)]>> = value
        .split(';')
        // Against hostile files.
        .take(1024)
        .filter_map(|polygon| {
            let numbers: Vec<i32> = polygon
                .split_whitespace()
                .map(|n| n.parse().ok())
                .collect::<Option<_>>()?;
            let points: Vec<(i32, i32)> = numbers
                .as_chunks::<2>()
                .0
                .iter()
                .take(65_536)
                .map(|&[x, y]| (x.clamp(-scale, 2 * scale), y.clamp(-scale, 2 * scale)))
                .collect();
            (points.len() >= 3).then(|| points.into())
        })
        .collect();
    (!polygons.is_empty()).then(|| polygons.into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn b_114_a_balloon_of_an_older_file_keeps_its_tail_below() {
        let balloon = |body, tip, base| Shape::Balloon {
            radius: Length::from_points(8),
            body,
            tip,
            base,
        };
        assert_eq!(
            desk_shape_of("balloon 8 7000 2500"),
            Some(balloon((0, 0, 10_000, 7_000), (2_500, 10_000), 1_667))
        );
        assert_eq!(
            desk_shape_of("balloon 8 0 2000 6000 99999 10000 -5 500"),
            Some(balloon((0, 2_000, 6_000, 10_000), (10_000, 0), 500))
        );
        assert_eq!(desk_shape_of("balloon 8 7000"), None);
        // A body turned inside out still draws.
        let odd = desk_shape_of("balloon 8 9000 9000 10 10 0 0 500").unwrap();
        assert!(!odd.outline(100.0, 100.0).is_empty());
    }

    #[test]
    fn b_085_automatic_is_the_dynamic_wrap_of_odf() {
        assert_eq!(odf_wrap(Wrap::Automatic), ("dynamic", None));
        let g = odf::GraphicProperties {
            wrap: Some("dynamic".into()),
            ..Default::default()
        };
        assert_eq!(model_wrap(&g, true), Wrap::Automatic);
        // The Optimal wrap of LibreOffice goes on both sides.
        assert_eq!(model_wrap(&g, false), Wrap::Both);
    }

    #[test]
    fn w113_the_parts_of_a_path_are_read_each_from_its_start() {
        let ring = path_shape(
            "M 0 0 L 100 0 L 100 100 L 0 100 Z M 25 25 L 25 75 L 75 75 L 75 25 Z",
            Some((0.0, 0.0, 100.0, 100.0)),
        );
        assert!(matches!(ring, Some(Shape::Compound(parts)) if parts.len() == 2));
        // Drawn on after it closes, a part starts again where it started.
        let Some(Shape::Compound(parts)) = path_shape(
            "M 0 0 L 100 0 L 100 100 Z L 50 0 L 0 50 Z",
            Some((0.0, 0.0, 100.0, 100.0)),
        ) else {
            panic!("two parts");
        };
        assert_eq!(parts[1].points[0].at, (0, 0));
        assert_eq!(parts[1].points.len(), 3);
        // A part may be open, as a path that was split has them.
        let Some(Shape::Compound(parts)) = path_shape(
            "M 0 0 L 100 0 M 0 100 L 100 100 L 50 50 Z",
            Some((0.0, 0.0, 100.0, 100.0)),
        ) else {
            panic!("an open part and a closed one");
        };
        assert_eq!(
            parts.iter().map(|p| p.closed).collect::<Vec<_>>(),
            [false, true]
        );
    }

    #[test]
    fn b216_the_numbers_of_a_path_need_no_blank_between_them() {
        let view = Some((-10.0, -10.0, 20.0, 20.0));
        let read = |path: &str| path_shape(path, view);
        let spaced = read("M -10 -5 L 5 -5 C 6 -4 7.5 .5 1e1 10 L -10 10 Z N");
        assert!(matches!(&spaced, Some(Shape::Path { points, closed: true }) if points.len() == 4));
        for glued in [
            "M-10-5L5-5C6-4 7.5.5 1e1 10L-10 10ZN",
            "M-10,-5L+5,-5C6,-4,7.5,.5,1E+1,10L-10,10Z",
        ] {
            assert_eq!(read(glued), spaced, "{glued}");
        }
        for bad in [
            "M 0 0 L ?f0 1",
            "M 0 0 L 1",
            "M 0 0 L 1e999 0",
            "0 0",
            "M 0 0 L 1 é",
        ] {
            assert_eq!(read(bad), None, "{bad}");
        }
    }

    #[test]
    fn w110_the_sharpness_and_the_levels_are_read_within_their_bounds() {
        let picture = crate::picture::picture_within(&png(8, 8), MAX_SIDE).unwrap();
        let frame = Frame::from_pt(0.0, 0.0, 6.0, 6.0);
        let read = |sharpness: &str, levels: &str| {
            let g = odf::GraphicProperties {
                image_adjust: Some("0 0 -40 0 0 0".into()),
                image_sharpness: Some(sharpness.into()),
                image_levels: Some(levels.into()),
                ..odf::GraphicProperties::default()
            };
            model_picture_settings(&g, &picture, frame).adjust
        };
        let a = read("30", "12 240");
        assert_eq!(
            (a.saturation, a.sharpness, a.black, a.white),
            (-40, 30, 12, 240)
        );
        // A black of 255 keeps room for white; white stays above black.
        let a = read("500", "255 255");
        assert_eq!((a.sharpness, a.black, a.white), (100, 254, 255));
        let a = read("x", "200 100");
        assert_eq!((a.sharpness, a.black, a.white), (0, 200, 201));
        // Written back the same way.
        let mut g = odf::GraphicProperties::default();
        let mut object = Object::new(
            desk_model::NodeId::new(1).unwrap(),
            ObjectKind::Image(picture.clone()),
            frame,
        );
        object.picture.adjust = desk_model::Adjustments {
            sharpness: -20,
            black: 5,
            white: 250,
            ..desk_model::Adjustments::default()
        };
        odf_picture_settings(&mut g, &object, &picture);
        assert_eq!(g.image_adjust.as_deref(), Some("0 0 0 0 0 0"));
        assert_eq!(g.image_sharpness.as_deref(), Some("-20"));
        assert_eq!(g.image_levels.as_deref(), Some("5 250"));
    }

    #[test]
    fn obj_07_the_middle_and_the_tone_are_read_within_their_bounds() {
        let picture = crate::picture::picture_within(&png(8, 8), MAX_SIDE).unwrap();
        let frame = Frame::from_pt(0.0, 0.0, 6.0, 6.0);
        let read = |gamma: f64, tone: &str| {
            let g = odf::GraphicProperties {
                gamma: Some(gamma),
                image_tone: Some(tone.into()),
                ..odf::GraphicProperties::default()
            };
            let a = model_picture_settings(&g, &picture, frame).adjust;
            (a.middle, a.highlights, a.shadows, a.denoise)
        };
        // A gamma of 2 takes a quarter to one half.
        assert_eq!(read(200.0, "10 20 30"), (64, 10, 20, 30));
        assert_eq!(read(-5.0, "900 -3 1e9"), (252, 100, 0, 100));
        assert_eq!(read(1e300, "1 2"), (3, 0, 0, 0));
        assert_eq!(read(100.0, "0 0 0"), (128, 0, 0, 0));
        // Written back the same way, for every place of the middle.
        for middle in 23..=237 {
            let mut g = odf::GraphicProperties::default();
            let mut object = Object::new(
                desk_model::NodeId::new(1).unwrap(),
                ObjectKind::Image(picture.clone()),
                frame,
            );
            object.picture.adjust = desk_model::Adjustments {
                black: 20,
                middle,
                white: 240,
                enhance: (middle % 2 == 0).then_some((-7, 12)),
                highlights: 1,
                shadows: 2,
                denoise: 3,
                ..desk_model::Adjustments::default()
            };
            odf_picture_settings(&mut g, &object, &picture);
            assert_eq!(g.gamma.is_some(), middle != 130);
            let back = model_picture_settings(&g, &picture, frame).adjust;
            assert_eq!(back, object.picture.adjust);
        }
    }

    #[test]
    fn obj_04_obj_07_masks_and_adjustments_of_other_programs_are_read() {
        // Eight pixels square: six points at 96 pixels an inch.
        let picture = crate::picture::picture_within(&png(8, 8), MAX_SIDE).unwrap();
        let g = odf::GraphicProperties {
            clip: Some("rect(1.5pt, 0pt, 1.5pt, 3pt)".into()),
            luminance: Some(20.0),
            contrast: Some(-10.0),
            ..odf::GraphicProperties::default()
        };
        // The frame shows three points by three of it, at twice its size.
        let settings = model_picture_settings(&g, &picture, Frame::from_pt(0.0, 0.0, 6.0, 6.0));
        assert_eq!(settings.mask, Some(Frame::from_pt(-6.0, -3.0, 12.0, 12.0)));
        assert_eq!(settings.adjust.brightness, 20);
        assert_eq!(settings.adjust.contrast, -10);
        assert!(settings.alpha.is_empty());
    }

    /// A PNG of a size, in one color.
    fn png(width: u32, height: u32) -> Vec<u8> {
        let mut bytes = Vec::new();
        let mut encoder = png::Encoder::new(&mut bytes, width, height);
        encoder.set_color(png::ColorType::Rgb);
        let mut writer = encoder.write_header().unwrap();
        writer
            .write_image_data(&vec![200; (width * height * 3) as usize])
            .unwrap();
        drop(writer);
        bytes
    }
}

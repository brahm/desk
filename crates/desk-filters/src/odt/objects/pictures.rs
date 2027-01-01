// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The mask, the adjustments and the clear background of pictures, and their
//! place in a gallery.

use std::sync::Arc;

use desk_model::{Frame, Length, Object, POLYGON_SCALE, Shape};
use desk_odf as odf;

use super::shapes::{desk_shape_of, parametric_shape};
use crate::odt::formats::{length, odf_length};
use crate::paths::path_shape;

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
pub(super) fn odf_picture_settings(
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
pub(super) fn model_picture_settings(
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

/// The size and the place that a file gives a picture of a gallery.
pub(super) fn gallery_place(image: &odf::GalleryImage) -> desk_model::ImagePlace {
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

/// The polygons of `desk:alpha-kept`: each of `x y` pairs, separated by
/// semicolons; none when there is no polygon of three points or more.
pub(super) fn alpha_kept(value: &str) -> Option<desk_model::AlphaOutline> {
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
    use desk_model::ObjectKind;

    use super::*;
    use crate::odt::objects::MAX_SIDE;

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

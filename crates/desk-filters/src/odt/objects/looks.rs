// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The looks of objects and their styles: fills, lines, shadows and wraps.

use desk_model::{BorderStyle, Document, Fill, ImageFill, Length, Stroke, Wrap};
use desk_odf as odf;

use super::MAX_SIDE;
use super::read::object_text;
use super::write::Exporter;
use crate::FilterError;
use crate::odt::formats::{length, odf_color, odf_length, rgba};
use crate::odt::source::Source;

/// The graphic properties of a style, with those of its parents under
/// them.
pub(super) fn graphic(source: &Source<'_>, name: Option<&str>) -> odf::GraphicProperties {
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
pub(in crate::odt) fn model_gradient(gradient: &odf::Gradient) -> Fill {
    use desk_model::{Gradient, GradientStop};
    // ODF turns its gradient counterclockwise from going down; Desk
    // measures the way it goes counterclockwise from going right.
    let angle = (((gradient.angle + 270.0) * 100.0).round() as i64).rem_euclid(36000) as i32;
    let shown = |color: desk_model::Rgba, opacity: Option<f64>| desk_model::Rgba {
        a: opacity.map_or(color.a, |o| (o * 2.55).round().clamp(0.0, 255.0) as u8),
        ..color
    };
    let start = gradient.start_color.map_or(desk_model::Rgba::BLACK, rgba);
    let start = shown(start, gradient.start_opacity);
    let end = gradient.end_color.map_or(desk_model::Rgba::WHITE, rgba);
    let end = shown(end, gradient.end_opacity);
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
        .take(Gradient::MAX_STOPS)
        .map(|stop| {
            let color = stop.color.map_or(desk_model::Rgba::BLACK, rgba);
            let color = shown(color, stop.opacity);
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

/// How opaque a color of a gradient is, in percent, when it is not whole.
fn opacity(color: desk_model::Rgba) -> Option<f64> {
    (color.a != 255).then(|| f64::from(color.a) / 2.55)
}

/// The gradient of ODF that fills as Desk does, without its name.
pub(in crate::odt) fn odf_gradient(
    from: desk_model::Rgba,
    to: desk_model::Rgba,
    angle: i32,
) -> odf::Gradient {
    odf::Gradient {
        name: String::new(),
        style: "linear".into(),
        start_color: Some(odf_color(from)),
        end_color: Some(odf_color(to)),
        start_opacity: opacity(from),
        end_opacity: opacity(to),
        angle: (f64::from(angle) / 100.0 - 270.0).rem_euclid(360.0),
        border: Some(0.0),
        center: None,
        stops: Vec::new(),
    }
}

/// The gradient of ODF for an advanced gradient of Desk, without its
/// name: its first and last colors as ODF has them, for the other apps,
/// and all of them in `desk:gradient-stop` (OBJ-41).
pub(in crate::odt) fn odf_advanced_gradient(gradient: &desk_model::Gradient) -> odf::Gradient {
    let mut stops = gradient.stops.clone();
    stops.sort_by_key(|s| s.at);
    let first = stops.first().map_or(desk_model::Rgba::BLACK, |s| s.color);
    let last = stops.last().map_or(desk_model::Rgba::WHITE, |s| s.color);
    // Each stop says how opaque it is.
    let mut out = odf::Gradient {
        start_opacity: None,
        end_opacity: None,
        ..odf_gradient(first, last, gradient.angle)
    };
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
            opacity: opacity(stop.color),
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

/// The object styles of a file of Desk, as graphic styles that name the
/// kind of object they are for (MOD-04). They take the place of those of
/// the document; a style of the library keeps its identifier. A file with
/// none leaves the document with its own.
pub(super) fn import_object_styles(
    source: &Source<'_>,
    document: &mut Document,
) -> Result<(), FilterError> {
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

/// Whether Desk wrote the document, whose `dynamic` wrap is Automatic.
pub(super) fn by_desk(source: &Source<'_>) -> bool {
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
pub(super) fn model_wrap(g: &odf::GraphicProperties, desk: bool) -> Wrap {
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
pub(super) fn odf_wrap(wrap: Wrap) -> (&'static str, Option<&'static str>) {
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
pub(super) fn object_style_of(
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
pub(in crate::odt) fn fill_picture(source: &Source<'_>, name: &str) -> Option<desk_model::Picture> {
    let image = source.fill_image(name)?;
    let (path, bytes) = source.file(&image.href)?;
    crate::picture::picture_of(path, bytes, MAX_SIDE)
}

/// The percent of its own size that a picture is repeated at, whole and
/// from 1 to 1000: 100 when a file does not say it.
pub(in crate::odt) fn percent_of_tile(percent: Option<f64>) -> u16 {
    percent.unwrap_or(100.0).round().clamp(1.0, 1000.0) as u16
}

/// A picture repeated with this width: at its own size, a point for each
/// pixel, when a file gives none, or gives zero as LibreOffice does.
pub(in crate::odt) fn tile(picture: &desk_model::Picture, width: Option<odf::Length>) -> ImageFill {
    let percent = width
        .filter(|width| width.0 > 0.0)
        .map(|width| width.0 / f64::from(picture.width().max(1)) * 100.0);
    ImageFill::Tile(percent_of_tile(percent))
}

/// The width and the height of a picture that is repeated at another size
/// than its own, which other programs read too.
pub(in crate::odt) fn tile_size(
    picture: &desk_model::Picture,
    mode: ImageFill,
) -> Option<(odf::Length, odf::Length)> {
    let ImageFill::Tile(percent) = mode else {
        return None;
    };
    let side = |pixels: u32| odf::Length(f64::from(pixels) * f64::from(percent) / 100.0);
    (percent != 100).then(|| (side(picture.width()), side(picture.height())))
}

/// How a picture fills what has these graphic properties.
pub(in crate::odt) fn image_mode(
    g: &odf::GraphicProperties,
    picture: &desk_model::Picture,
) -> ImageFill {
    match (g.fill_image_mode.as_deref(), g.repeat.as_deref()) {
        (Some("scale-to-fill"), _) => ImageFill::ScaleToFill,
        (Some("scale-to-fit"), _) => ImageFill::ScaleToFit,
        (_, Some("no-repeat")) => ImageFill::OriginalSize,
        (_, Some("stretch")) => ImageFill::Stretch,
        // ODF repeats a picture unless it says otherwise.
        _ => tile(picture, g.fill_image_width),
    }
}

/// Gives graphic properties the picture of this name as their fill.
pub(in crate::odt) fn fill_with_image(
    g: &mut odf::GraphicProperties,
    name: String,
    picture: &desk_model::Picture,
    mode: ImageFill,
) {
    g.fill = Some("bitmap".into());
    g.fill_image_name = Some(name);
    let (repeat, extension) = match mode {
        ImageFill::ScaleToFill => ("stretch", Some("scale-to-fill")),
        ImageFill::ScaleToFit => ("stretch", Some("scale-to-fit")),
        ImageFill::Stretch => ("stretch", None),
        ImageFill::OriginalSize => ("no-repeat", None),
        ImageFill::Tile(_) => ("repeat", None),
    };
    g.repeat = Some(repeat.into());
    g.fill_image_mode = extension.map(Into::into);
    if let Some((width, height)) = tile_size(picture, mode) {
        g.fill_image_width = Some(width);
        g.fill_image_height = Some(height);
    }
}

/// The look of an object or an object style from its graphic
/// properties: its fill, line, reflection, picture frame, shadow and
/// opacity.
pub(super) fn model_look(
    source: &Source<'_>,
    g: &odf::GraphicProperties,
) -> desk_model::GraphicStyle {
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
        let mode = image_mode(g, &picture);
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
pub(super) fn style_folder(place: usize) -> String {
    format!("Style {}", place + 1)
}

/// The look of a chart style of a file at a place among the others, with its
/// pictures.
pub(in crate::odt) fn chart_look(
    source: &Source<'_>,
    place: usize,
    look: desk_model::chart::Chart,
) -> Option<desk_model::chart::ChartLook> {
    let mut look = look;
    look.read_pictures(|at| {
        let image = source.fill_image(&chart_picture(&style_folder(place), at))?;
        crate::odt::tables::picture_at(source, &image.href)
    });
    look.try_into().ok()
}

/// The name of a picture that fills a part of a chart, by the folder of the
/// chart and the place of the picture in it (B-123).
pub(crate) fn chart_picture(href: &str, at: usize) -> String {
    format!(
        "Chart_{}_{at}",
        href.trim_start_matches("./").replace(' ', "_")
    )
}

/// The style that LibreOffice looks for above that of a frame, to take it as
/// a frame of a page. It takes another as a shape, which holds no table and
/// no object.
pub(in crate::odt) const FRAME: &str = "Frame";

impl Exporter<'_> {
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

    /// The graphic properties of a look: its fill, line, opacity,
    /// reflection, picture frame and shadow, as an object or an object
    /// style has it.
    pub(in crate::odt) fn look(
        &mut self,
        style: &desk_model::GraphicStyle,
    ) -> odf::GraphicProperties {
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
                let href = self.picture(picture);
                let name = self.fill_image(href);
                fill_with_image(&mut g, name, picture, *mode);
            }
            &Some(Fill::Color(color)) => {
                g.fill = Some("solid".into());
                g.fill_color = Some(odf_color(color));
            }
            &Some(Fill::Gradient { from, to, angle }) => {
                g.fill = Some("gradient".into());
                g.fill_color = Some(odf_color(from));
                g.fill_gradient_name = Some(self.gradients.name(odf_gradient(from, to, angle)));
            }
            Some(Fill::Advanced(gradient)) => {
                g.fill = Some("gradient".into());
                if let Some(first) = gradient.stops.iter().min_by_key(|s| s.at) {
                    g.fill_color = Some(odf_color(first.color));
                }
                g.fill_gradient_name = Some(self.gradients.name(odf_advanced_gradient(gradient)));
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
}

#[cfg(test)]
mod tests {
    use super::*;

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
}

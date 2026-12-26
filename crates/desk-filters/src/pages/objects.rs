// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The floating objects of a Pages document as objects of the model:
//! shapes, text boxes and groups, on pages and on the masters of the
//! sections (OBJ-08, OBJ-13, OBJ-30, INT-05).

use std::collections::HashMap;
use std::sync::Arc;

use desk_iwork::pages::{self as iwork, Drawable, DrawableKind, Place, ShapePath};
use desk_iwork::sf::{StrokePattern, Value};
use desk_model::{
    Anchor, BorderStyle, Fill, FontWeight, Frame, GraphicStyle, Length, LineEnd, MAX_SHAPE_SIDES,
    NodeId, Object, ObjectKind, Op, POLYGON_SCALE, PathPoint, Shape, Stroke, TextBox,
    VerticalAlignment, Wrap,
};

use super::{Importer, rgba};
use crate::FilterError;

/// A part of [`POLYGON_SCALE`], from a part of 1.
fn part(v: f64) -> u16 {
    (v * f64::from(POLYGON_SCALE))
        .round()
        .clamp(0.0, f64::from(POLYGON_SCALE)) as u16
}

/// The shape of the model for an outline of Pages, in an object of
/// natural size `natural`.
///
/// A line that Pages draws from right to left is drawn from left to right
/// by the model: the second is whether the ends of its line swap.
fn shape(path: &ShapePath, natural: (f64, f64)) -> (Shape, bool) {
    let (w, h) = natural;
    let shape = match path {
        ShapePath::Bezier(path) => {
            let (points, closed) =
                match crate::odt::objects::path_shape(path, Some((0.0, 0.0, w, h))) {
                    Some(Shape::Path { points, closed }) => (points, closed),
                    // A shape of several parts, as a ring (W113).
                    Some(compound @ Shape::Compound(_)) => return (compound, false),
                    _ => return (Shape::Rectangle, false),
                };
            let mut points = points.to_vec();
            let mut closed = closed;
            // Pages ends a closed curve where it starts, without closing it.
            if !closed && points.len() > 2 && points[0].at == points[points.len() - 1].at {
                let last = points.pop().expect("more than two points");
                points[0].before = last.before;
                closed = true;
            }
            if let [a, b] = points.as_slice()
                && !closed
                && !a.is_curve()
                && !b.is_curve()
            {
                let rising = (b.at.0 - a.at.0) * (b.at.1 - a.at.1) < 0;
                return (Shape::Line { rising }, a.at.0 > b.at.0);
            }
            plain_shape(&points, closed).unwrap_or(Shape::Path {
                points: points.into(),
                closed,
            })
        }
        ShapePath::Scalar { kind: 0, scalar } => Shape::RoundedRectangle {
            radius: Length::from_pt(scalar.clamp(0.0, w.min(h) / 2.0)),
        },
        ShapePath::Scalar { scalar, .. } => Shape::RegularPolygon {
            sides: scalar.clamp(3.0, f64::from(MAX_SHAPE_SIDES)) as u8,
        },
        ShapePath::Point { kind, point } if kind == "star" => Shape::Star {
            points: point.0.clamp(3.0, f64::from(MAX_SHAPE_SIDES)) as u8,
            inner: part(point.1),
        },
        ShapePath::Point { kind, point } => {
            let double = kind == "double";
            // Each head of a double arrow is as long as the one of an
            // arrow; the model measures it against the whole width.
            Shape::Arrow {
                double,
                head: part(if w > 0.0 { point.0 / w } else { 0.5 }),
                tail: part(point.1),
            }
        }
        // TODO(B-284): where the tail of the balloon points.
        ShapePath::Callout { radius } => match Shape::balloon(true) {
            Shape::Balloon {
                body, tip, base, ..
            } => Shape::Balloon {
                radius: Length::from_pt(radius.clamp(0.0, w.min(h) / 2.0)),
                body,
                tip,
                base,
            },
            other => other,
        },
        ShapePath::Other(_) => Shape::Rectangle,
    };
    (shape, false)
}

/// The plain shape that a closed path is: a rectangle, a polygon or an
/// ellipse.
fn plain_shape(points: &[PathPoint], closed: bool) -> Option<Shape> {
    let s = POLYGON_SCALE;
    if !closed {
        return None;
    }
    if points.iter().all(PathPoint::is_curve) {
        // Pages draws an ellipse with four curves.
        return (points.len() == 4).then_some(Shape::Ellipse);
    }
    if points.iter().any(PathPoint::is_curve) {
        return None;
    }
    let corners: Vec<(i32, i32)> = points.iter().map(|p| p.at).collect();
    let mut rectangle = [(0, 0), (s, 0), (s, s), (0, s)];
    for _ in 0..4 {
        if corners == rectangle {
            return Some(Shape::Rectangle);
        }
        rectangle.rotate_left(1);
    }
    Some(Shape::Polygon(corners.into()))
}

/// The pattern of a line of Pages, as near as Desk has one. Its files say
/// no round ends that Desk reads.
pub(super) fn pattern(pattern: &StrokePattern) -> BorderStyle {
    match pattern {
        StrokePattern::Dashes(dashes) => BorderStyle::like_dashes(dashes, false),
        StrokePattern::Solid | StrokePattern::Empty => BorderStyle::Solid,
    }
}

/// What an end of a line ends in, by the name Pages gives it.
fn line_end(value: Option<&Value>) -> LineEnd {
    let Some(Value::LineEnd(name)) = value else {
        return LineEnd::None;
    };
    let name = name.to_lowercase();
    let has = |part| name.contains(part);
    if has("circle") {
        if has("open") {
            LineEnd::OpenCircle
        } else {
            LineEnd::Circle
        }
    } else if has("diamond") {
        LineEnd::Diamond
    } else if has("square") {
        if has("open") {
            LineEnd::OpenSquare
        } else {
            LineEnd::Square
        }
    } else if has("inverted") || has("reversed") {
        LineEnd::ReversedArrow
    } else if has("arrow") && !has("filled") {
        LineEnd::OpenArrow
    } else if has("arrow") {
        LineEnd::Arrow
    } else if has("bar") || has("line") {
        LineEnd::Bar
    } else {
        LineEnd::None
    }
}

/// The changes of Adjust Image, from the filter properties of Pages,
/// which go from -100 to 100 as the model's do.
fn adjustments(properties: &[(String, f64)]) -> desk_model::Adjustments {
    let get = |name: &str| {
        properties
            .iter()
            .find(|(n, _)| n == name)
            .map_or(0, |(_, v)| v.round().clamp(-100.0, 100.0) as i8)
    };
    desk_model::Adjustments {
        brightness: get("kSFRBrightnessProperty"),
        contrast: get("kSFRContrastProperty"),
        saturation: get("kSFRSaturationProperty"),
        exposure: get("kSFRExposureProperty"),
        temperature: get("kSFRTemperature"),
        tint: get("kSFRTint"),
        ..desk_model::Adjustments::default()
    }
}

/// The style of the model for the properties of a graphic style.
fn graphic_style(
    drawable: &Drawable,
    picture: impl Fn(&str) -> Option<desk_model::Picture>,
) -> GraphicStyle {
    let properties = &drawable.style;
    let fill = match properties.get("fill") {
        // A picture that fills it (OBJ-42).
        Some(Value::TexturedFill {
            technique,
            path,
            tint,
        }) => picture(path).map(|picture| Fill::Image {
            picture,
            mode: match technique.as_str() {
                "fit" => desk_model::ImageFill::ScaleToFit,
                "stretch" => desk_model::ImageFill::Stretch,
                "natural" => desk_model::ImageFill::OriginalSize,
                "tile" => desk_model::ImageFill::Tile(100),
                _ => desk_model::ImageFill::ScaleToFill,
            },
            tint: tint.map(rgba),
        }),
        Some(Value::Color(color)) => Some(Fill::Color(rgba(*color))),
        Some(Value::Gradient {
            angle,
            stops,
            inflections,
            center,
        }) => {
            let angle = (angle.to_degrees() * 100.0).round().rem_euclid(36_000.0) as i32;
            let plain = stops.len() == 2
                && center.is_none()
                && stops[0].0 == 0.0
                && stops[1].0 == 1.0
                && inflections.first().is_none_or(|i| (i - 0.5).abs() < 1e-3);
            let part = |v: f64| (v * 1000.0).round().clamp(0.0, 1000.0) as u16;
            match (stops.first(), stops.last()) {
                (Some(from), Some(to)) if plain => Some(Fill::Gradient {
                    from: rgba(from.1),
                    to: rgba(to.1),
                    angle,
                }),
                (Some(only), Some(_)) if stops.len() == 1 => Some(Fill::Color(rgba(only.1))),
                (Some(_), Some(_)) => Some(Fill::Advanced(desk_model::Gradient {
                    stops: stops
                        .iter()
                        .zip(inflections.iter().copied().chain(std::iter::repeat(0.5)))
                        .map(|(&(at, color), blend)| desk_model::GradientStop {
                            blend: part(blend),
                            ..desk_model::GradientStop::new(part(at), rgba(color))
                        })
                        .collect(),
                    angle,
                    center: center.map(|(x, y)| (part(x), part(y))),
                })),
                _ => None,
            }
        }
        _ => None,
    };
    let stroke = match properties.get("stroke") {
        Some(Value::Stroke(stroke))
            if stroke.width > 0.0 && stroke.pattern != StrokePattern::Empty =>
        {
            Some(Stroke {
                style: pattern(&stroke.pattern),
                start: line_end(properties.get("tailLineEnd")),
                end: line_end(properties.get("headLineEnd")),
                ..Stroke::new(rgba(stroke.color), Length::from_pt(stroke.width))
            })
        }
        _ => None,
    };
    GraphicStyle {
        fill,
        stroke,
        opacity: properties
            .number("opacity")
            .map_or(100, |o| (o * 100.0).round().clamp(0.0, 100.0) as u8),
        shadow: None,
        reflection: None,
        frame: match properties.get("stroke") {
            Some(Value::Frame { name, scale }) => Some(desk_model::PictureFrame {
                style: frame_style(name),
                scale: (scale * 100.0).round().clamp(10.0, 400.0) as u16,
            }),
            _ => None,
        },
    }
}

/// The pages of its section that an object of a master shows on, by the
/// group of Pages it is in (EST-19): the first page, the even pages,
/// which are the left ones, or the others.
fn master_pages(group: &str) -> desk_model::MarginPages {
    if group.starts_with("first") {
        desk_model::MarginPages::First
    } else if group.starts_with("even") || group.starts_with("left") {
        desk_model::MarginPages::Left
    } else {
        desk_model::MarginPages::Default
    }
}

/// The frame of the library of Desk most like a frame of Pages, by its
/// name (OBJ-36).
fn frame_style(name: &str) -> desk_model::FrameStyle {
    use desk_model::FrameStyle;
    let name = name.to_lowercase();
    if ["wood", "classic", "baroque", "ornate", "vintage"]
        .iter()
        .any(|n| name.contains(n))
    {
        FrameStyle::Classic
    } else if ["metal", "silver", "chrome", "steel"]
        .iter()
        .any(|n| name.contains(n))
    {
        FrameStyle::Metal
    } else if ["tape", "scrapbook", "pushpin"]
        .iter()
        .any(|n| name.contains(n))
    {
        FrameStyle::Tape
    } else if ["gallery", "museum", "mat", "modern"]
        .iter()
        .any(|n| name.contains(n))
    {
        FrameStyle::Gallery
    } else {
        FrameStyle::Photo
    }
}

/// The part of a picture that Instant Alpha keeps, from the
/// `sf:alpha-mask-path` that Pages saves in its `natural` size: each part
/// of the path a polygon, in parts of [`POLYGON_SCALE`] of the picture.
fn alpha_outline(path: &str, natural: (f64, f64)) -> Option<desk_model::AlphaOutline> {
    let (nw, nh) = natural;
    if nw <= 0.0 || nh <= 0.0 {
        return None;
    }
    let scale = f64::from(POLYGON_SCALE);
    // Each part starts with a move.
    let mut parts: Vec<String> = Vec::new();
    for token in path.split_whitespace() {
        if token == "M" || parts.is_empty() {
            parts.push(String::new());
        }
        let part = parts.last_mut().expect("one part");
        part.push_str(token);
        part.push(' ');
    }
    let polygons: Vec<Arc<[(i32, i32)]>> = parts
        .iter()
        // Against hostile files.
        .take(1024)
        .filter_map(|part| {
            let shape = crate::odt::objects::path_shape(part, Some((0.0, 0.0, nw, nh)))?;
            let edges = desk_model::flattened(&shape.outline(scale, scale));
            let mut points: Vec<(i32, i32)> = edges
                .iter()
                .map(|((x, y), _)| (x.round() as i32, y.round() as i32))
                .collect();
            points.dedup();
            (points.len() >= 3).then(|| points.into())
        })
        .collect();
    // A picture kept whole needs no outline.
    let whole = polygons.len() == 1
        && polygons[0].iter().all(|&(x, y)| {
            let edge = |v: i32| v == 0 || v == POLYGON_SCALE;
            edge(x) || edge(y)
        });
    (!polygons.is_empty() && !whole).then(|| polygons.into())
}

/// The contour of a picture, in parts of its frame `shown`, from the
/// `traced` outline of its opaque part in its `natural` size, the picture
/// filling `whole`.
fn traced_outline(
    traced: &str,
    natural: (f64, f64),
    whole: Frame,
    shown: Frame,
) -> Option<Arc<[(i32, i32)]>> {
    let (nw, nh) = natural;
    if nw <= 0.0 || nh <= 0.0 {
        return None;
    }
    let outline = crate::odt::objects::path_shape(traced, Some((0.0, 0.0, nw, nh)))?;
    let outline = Object::new(
        desk_model::NodeId::new(1).expect("not zero"),
        ObjectKind::Shape(outline),
        whole,
    );
    placed_outline(outline.shape_contour()?, whole, shown)
}

/// The contour of a PNG picture as Pages 15.4 traces it from its pixels
/// more opaque than `threshold` percent, in parts of its frame `shown`,
/// the picture filling `whole` (OBJ-17). Pages 15.4 traces the picture
/// again rather than take the outline that Pages '09 saved, and leaves out
/// the pixels that Instant Alpha took away, outside `kept` (B-022): the
/// outline of the first part of the opaque pixels, and those of the parts
/// apart from it (B-047). None for a picture of another format.
#[allow(clippy::type_complexity)]
fn pixel_contour(
    picture: &desk_model::Picture,
    threshold: u8,
    kept: Option<&desk_model::AlphaOutline>,
    whole: Frame,
    shown: Frame,
) -> Option<(Arc<[(i32, i32)]>, Vec<Arc<[(i32, i32)]>>)> {
    if picture.format() != desk_model::PictureFormat::Png {
        return None;
    }
    let mut decoder = png::Decoder::new(std::io::Cursor::new(picture.data()));
    decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = decoder.read_info().ok()?;
    let mut pixels = vec![0; reader.output_buffer_size()?];
    let info = reader.next_frame(&mut pixels).ok()?;
    let (w, h) = (info.width as usize, info.height as usize);
    let (bytes, alpha) = match info.color_type {
        png::ColorType::Rgba => (4, Some(3)),
        png::ColorType::GrayscaleAlpha => (2, Some(1)),
        png::ColorType::Rgb => (3, None),
        _ => (1, None),
    };
    // 50% counts the pixels from 128 up, as Pages does.
    let least = (f64::from(threshold.min(100)) * 255.0 / 100.0).floor() as u16 + 1;
    let scale = f64::from(POLYGON_SCALE);
    // Whether the middle of a pixel is in what Instant Alpha keeps, by the
    // even-odd rule.
    let in_kept = |x: usize, y: usize| {
        let Some(kept) = kept else {
            return true;
        };
        let (px, py) = (
            (x as f64 + 0.5) / w as f64 * scale,
            (y as f64 + 0.5) / h as f64 * scale,
        );
        let mut inside = false;
        for polygon in kept.iter() {
            for (i, &(ax, ay)) in polygon.iter().enumerate() {
                let (bx, by) = polygon[(i + 1) % polygon.len()];
                let (ax, ay, bx, by) = (f64::from(ax), f64::from(ay), f64::from(bx), f64::from(by));
                if (ay > py) != (by > py) && px < ax + (py - ay) * (bx - ax) / (by - ay) {
                    inside = !inside;
                }
            }
        }
        inside
    };
    let outlines = desk_model::pixel_outlines(w, h, |x, y| {
        alpha.is_none_or(|a| u16::from(pixels[y * info.line_size + x * bytes + a]) >= least)
            && in_kept(x, y)
    });
    let mut parts = outlines.into_iter().filter_map(|outline| {
        let points: Vec<(i32, i32)> = outline
            .into_iter()
            .map(|(x, y)| {
                (
                    (f64::from(x) / w as f64 * scale).round() as i32,
                    (f64::from(y) / h as f64 * scale).round() as i32,
                )
            })
            .collect();
        placed_outline(points.into(), whole, shown)
    });
    let first = parts.next()?;
    Some((first, parts.collect()))
}

/// A contour in parts of the frame `whole` of a picture, in parts of its
/// frame `shown` instead: a mask shows a part of the picture, and the
/// contour is kept inside it.
fn placed_outline(
    points: Arc<[(i32, i32)]>,
    whole: Frame,
    shown: Frame,
) -> Option<Arc<[(i32, i32)]>> {
    if whole == shown {
        return Some(points);
    }
    let (sw, sh) = (shown.width.to_pt(), shown.height.to_pt());
    if sw <= 0.0 || sh <= 0.0 {
        return None;
    }
    let scale = f64::from(POLYGON_SCALE);
    let dx = (whole.x - shown.x).to_pt();
    let dy = (whole.y - shown.y).to_pt();
    let (ww, wh) = (whole.width.to_pt(), whole.height.to_pt());
    let placed: Vec<(i32, i32)> = points
        .iter()
        .map(|&(x, y)| {
            let x = (dx + f64::from(x) / scale * ww) / sw * scale;
            let y = (dy + f64::from(y) / scale * wh) / sh * scale;
            (
                x.round().clamp(0.0, scale) as i32,
                y.round().clamp(0.0, scale) as i32,
            )
        })
        .collect();
    Some(placed.into())
}

/// How text goes around an object.
fn wrap(drawable: &Drawable) -> (Wrap, Length) {
    let margin = drawable.wrap.as_ref().map_or(Length::from_points(12), |w| {
        Length::from_pt(w.margin.max(0.0))
    });
    // An object sent to the background is behind the text (OBJ-25).
    if drawable.order < 0 {
        return (Wrap::Behind, margin);
    }
    let Some(wrap) = &drawable.wrap else {
        return (Wrap::Both, margin);
    };
    let kind = if !wrap.enabled {
        Wrap::Through
    } else if wrap.kind == "largest" {
        Wrap::Largest
    } else if wrap.kind == "neither" {
        Wrap::AboveAndBelow
    } else {
        match wrap.direction.as_str() {
            "left" => Wrap::Left,
            "right" => Wrap::Right,
            _ => Wrap::Both,
        }
    };
    (kind, margin)
}

/// Builds the objects of the model, with the ids that the text boxes
/// link to each other by.
struct Builder<'a, 'b> {
    importer: &'b mut Importer<'a>,
    source: &'b iwork::PagesDocument,
    /// The ids of the objects, by the object IDs of Pages.
    ids: HashMap<String, NodeId>,
}

impl Builder<'_, '_> {
    /// Gives text the inset, columns and vertical alignment of the layout
    /// style of the text of an object.
    fn lay_out(&self, text_box: &mut TextBox, drawable: &Drawable, in_shape: bool) {
        let sheet = self.importer.sheet;
        let Some(style) = drawable.text_layout.as_deref().and_then(|l| sheet.find(l)) else {
            return;
        };
        let chain = sheet.ancestry(style);
        let get = |name: &str| chain.iter().find_map(|s| s.properties.get(name));
        // Pages lays the text of a text box out from the edges of its
        // frame: the inset of 4 pt of the default layout style of text
        // boxes is not drawn (FMT-13, OBJ-13). Shapes keep theirs.
        let padding = chain
            .iter()
            .find(|s| s.properties.get("padding").is_some())
            .filter(|s| {
                in_shape || s.ident.as_deref() != Some("graphic-textbox-layout-style-default")
            })
            .and_then(|s| s.properties.get("padding"));
        if let Some(Value::Padding { left, .. }) = padding {
            text_box.inset = Length::from_pt(left.max(0.0));
        }
        if let Some(Value::Number(v)) = get("verticalAlignment") {
            text_box.vertical = match *v as i64 {
                1 => VerticalAlignment::Middle,
                2 => VerticalAlignment::Bottom,
                _ => VerticalAlignment::Top,
            };
        }
        if let Some(value) = get("columns") {
            text_box.columns = super::columns(value);
        }
    }

    /// The picture of a file of the package, when it can be read.
    fn picture(&self, path: &str) -> Option<desk_model::Picture> {
        self.importer
            .object_pictures
            .iter()
            .find(|(p, _)| p == path)
            .map(|(_, picture)| picture.clone())
    }

    /// The object for a drawable, placed from `origin`, or none for one
    /// that the import leaves out.
    fn object(
        &mut self,
        drawable: &Drawable,
        anchor: Anchor,
        origin: (f64, f64),
    ) -> Result<Option<Object>, FilterError> {
        let geometry = &drawable.geometry;
        let (w, h) = geometry.size;
        let (cx, cy) = geometry.center();
        let mut frame = Frame::from_pt(
            origin.0 + cx - w / 2.0,
            origin.1 + cy - h / 2.0,
            w.max(0.0),
            h.max(0.0),
        );
        let mut picture_settings = desk_model::PictureSettings::default();
        let id = match drawable.id.as_ref().and_then(|i| self.ids.get(i)) {
            Some(&id) => id,
            None => self.importer.document.new_id(),
        };
        let mut text = Vec::new();
        let mut swap_ends = false;
        let mut traced_contour = None;
        let mut picture_frames = None;
        let kind = match &drawable.kind {
            DrawableKind::Shape {
                path,
                text_box,
                text: paragraphs,
                next,
            } => {
                for paragraph in paragraphs {
                    text.extend(self.importer.paragraph(paragraph, None)?);
                }
                if *text_box {
                    if text.is_empty() {
                        text.push(desk_model::Paragraph::new(
                            self.importer.document.new_id(),
                            self.importer.body,
                        ));
                    }
                    let mut text_box = TextBox::new(std::mem::take(&mut text).into(), Length::ZERO);
                    text_box.next = next.as_ref().and_then(|n| self.ids.get(n)).copied();
                    self.lay_out(&mut text_box, drawable, false);
                    ObjectKind::TextBox(text_box)
                } else {
                    let (shape, reversed) = shape(path, geometry.natural);
                    swap_ends = reversed;
                    ObjectKind::Shape(shape)
                }
            }
            DrawableKind::Group(children) => {
                // The objects of a group are placed from its top left
                // corner, and kept on the page.
                let origin = (
                    origin.0 + geometry.position.0,
                    origin.1 + geometry.position.1,
                );
                let mut objects = Vec::new();
                for child in children {
                    if let Some(object) = self.object(child, anchor, origin)? {
                        objects.push(object);
                    }
                }
                if objects.is_empty() {
                    return Ok(None);
                }
                ObjectKind::Group(objects.into())
            }
            DrawableKind::Image {
                path,
                mask,
                mask_path,
                adjust,
                traced,
                alpha_mask,
            } => {
                let Some(picture) = self.picture(path) else {
                    return Ok(None);
                };
                let whole = frame;
                // Masked, the object is the part that shows, and the
                // picture lies around it.
                if let Some(mask) = mask {
                    let (mw, mh) = mask.size;
                    let (mx, my) = mask.center();
                    let shown = Frame::from_pt(
                        origin.0 + mx - mw / 2.0,
                        origin.1 + my - mh / 2.0,
                        mw.max(0.0),
                        mh.max(0.0),
                    );
                    picture_settings.mask = Some(Frame {
                        x: frame.x - shown.x,
                        y: frame.y - shown.y,
                        ..frame
                    });
                    frame = shown;
                    // A mask of another shape than a rectangle (OBJ-04).
                    if let Some(path) = mask_path {
                        let (outline, _) = shape(path, mask.natural);
                        if !matches!(outline, Shape::Rectangle | Shape::Line { .. }) {
                            picture_settings.mask_shape = Some(outline);
                        }
                    }
                }
                picture_settings.adjust = adjustments(adjust);
                picture_settings.description = drawable.description.as_deref().map(Arc::from);
                picture_settings.alpha_kept = alpha_mask
                    .as_deref()
                    .and_then(|m| alpha_outline(m, geometry.natural));
                traced_contour = traced
                    .as_deref()
                    .and_then(|t| traced_outline(t, geometry.natural, whole, frame));
                picture_frames = Some((whole, frame));
                ObjectKind::Image(picture)
            }
            DrawableKind::Media {
                path,
                poster,
                poster_time,
                looping,
                volume,
            } => {
                let Some(mut media) = self
                    .source
                    .file(path)
                    .and_then(|bytes| desk_model::Media::from_bytes(bytes.to_vec()))
                else {
                    return Ok(None);
                };
                media.poster = poster.as_deref().and_then(|p| self.picture(p));
                // Pages counts it in the time scale of the movie, as
                // QuickTime does, 600 a second unless the movie says.
                if let Some(time) = poster_time {
                    let scale = media.time_scale().unwrap_or(600);
                    let ms = time.saturating_mul(1000) / scale;
                    media.poster_time =
                        ms.min(u64::from(media.duration.unwrap_or(u32::MAX))) as u32;
                }
                media.repeat = match looping.as_str() {
                    "loop" => desk_model::Repeat::Loop,
                    "palindrome" => desk_model::Repeat::BackAndForth,
                    _ => desk_model::Repeat::None,
                };
                media.volume = (volume * 100.0).round().clamp(0.0, 100.0) as u8;
                ObjectKind::Media(media)
            }
            DrawableKind::Table(table) => ObjectKind::Table(Arc::new(table_of(table))),
            // A 3D object of the current Pages keeps its file (B-088).
            DrawableKind::Model { path, turn } => {
                let Some(model) = self
                    .source
                    .file(path)
                    .and_then(|bytes| desk_model::Model3d::from_bytes(bytes.to_vec()))
                else {
                    return Ok(None);
                };
                // Turned and described as the 3D Object tab says (B-093):
                // about its Y axis is the yaw, about its X axis the pitch
                // and about its Z axis the roll. A turn of Pages about Y
                // takes the right of the model away from the viewer, and
                // the yaw of Desk toward it: seen on the Mac (B-097).
                let (yaw, pitch, roll) = model_turn((-turn.0, turn.1, turn.2));
                let mut model = model.turned(yaw, pitch).rolled(roll);
                model.description = drawable.description.as_deref().map(Arc::from);
                ObjectKind::Model(model)
            }
            DrawableKind::Other(_) => return Ok(None),
        };
        let (wrap, wrap_margin) = wrap(drawable);
        let mut object = Object::new(id, kind, frame);
        object.anchor = anchor;
        object.rotation = (geometry.angle * 100.0).round().rem_euclid(36_000.0) as i32;
        object.flip_horizontal = geometry.flip_horizontal;
        object.flip_vertical = geometry.flip_vertical;
        object.style = graphic_style(drawable, |path| self.picture(path));
        if swap_ends && let Some(stroke) = &mut object.style.stroke {
            std::mem::swap(&mut stroke.start, &mut stroke.end);
        }
        object.wrap = wrap;
        object.wrap_margin = wrap_margin;
        if let Some(threshold) = drawable.wrap.as_ref().and_then(|w| w.alpha_threshold) {
            object.wrap_threshold = (threshold * 100.0).round().clamp(0.0, 100.0) as u8;
        }
        if drawable.wrap.as_ref().is_some_and(|w| w.tight)
            && matches!(wrap, Wrap::Both | Wrap::Left | Wrap::Right | Wrap::Largest)
        {
            // Around the outline of a shape, or the opaque part of a
            // picture (OBJ-17).
            // A picture is traced from its pixels, as Pages 15.4 does,
            // within the outline that Instant Alpha keeps; the outline
            // that Pages '09 saved is kept for one with other Instant
            // Alpha.
            let traced = match &object.kind {
                ObjectKind::Image(picture) => picture_frames
                    .filter(|_| picture_settings.alpha.is_empty())
                    .and_then(|(whole, shown)| {
                        pixel_contour(
                            picture,
                            object.wrap_threshold,
                            picture_settings.alpha_kept.as_ref(),
                            whole,
                            shown,
                        )
                    }),
                _ => None,
            };
            match traced {
                Some((first, others)) => {
                    object.contour = Some(first);
                    object.contour_parts = others.into();
                }
                None if matches!(object.kind, ObjectKind::Image(_)) => {
                    object.contour = traced_contour;
                }
                None => object.contour = object.shape_contour(),
            }
        }
        object.locked = drawable.locked;
        object.picture = picture_settings;
        object.style.reflection = drawable
            .reflection
            .map(|r| (r * 100.0).round().clamp(0.0, 100.0) as u8);
        object.style.shadow = drawable.shadow.map(|shadow| desk_model::ObjectShadow {
            color: rgba(shadow.color),
            // Pages turns it clockwise, the model counterclockwise.
            angle: (-shadow.angle * 100.0).round().rem_euclid(36_000.0) as i32,
            offset: Length::from_pt(shadow.distance.max(0.0)),
            blur: Length::from_pt(shadow.radius.max(0.0)),
            opacity: (shadow.opacity * 100.0).round().clamp(0.0, 100.0) as u8,
            kind: match shadow.kind {
                iwork::ShadowKind::Drop => desk_model::ShadowKind::Drop,
                iwork::ShadowKind::Contact { perspective } => desk_model::ShadowKind::Contact {
                    perspective: (perspective * 100.0).round().clamp(0.0, 9000.0) as i32,
                },
                iwork::ShadowKind::Curved { curvature } => desk_model::ShadowKind::Curved {
                    curvature: (curvature * 100.0).round().clamp(-100.0, 100.0) as i32,
                },
            },
        });
        if object.holds_text() && !text.iter().all(desk_model::Paragraph::is_empty) {
            // Pages lays the text of a shape out from its top, aligned as
            // its paragraphs say (OBJ-12).
            let mut text_box = TextBox::in_shape(Arc::from(text));
            text_box.vertical = VerticalAlignment::Top;
            self.lay_out(&mut text_box, drawable, true);
            object.text = Some(text_box);
        }
        Ok(Some(object))
    }
}

/// Puts the floating objects of a document in it: those of the pages on
/// their pages, and those of the masters on the masters of their
/// sections, by the paragraphs that start the sections with headers of
/// their own. The first section is that of `first`. Then puts the objects
/// in the lines of the body where their marks are. Returns how many
/// floating objects and objects in the text it left out.
pub(super) fn import_objects(
    importer: &mut Importer<'_>,
    source: &iwork::PagesDocument,
    first: Option<&str>,
    sections: &HashMap<&str, NodeId>,
) -> Result<(usize, usize), FilterError> {
    let mut drawables: Vec<&Drawable> = source.drawables.iter().collect();
    // From back to front: the masters behind the pages, the objects behind
    // the text first, then by their order.
    drawables.sort_by_key(|d| match d.place {
        Place::Master { background, .. } => (0, i32::from(!background), d.order),
        Place::Page(page) => (1, i32::try_from(page).unwrap_or(i32::MAX), d.order),
    });
    let mut builder = Builder {
        importer,
        source,
        ids: HashMap::new(),
    };
    for drawable in &drawables {
        if let Some(id) = &drawable.id {
            let node = builder.importer.document.new_id();
            builder.ids.insert(id.clone(), node);
        }
    }
    let mut left_out = 0;
    for drawable in drawables {
        let anchor = match &drawable.place {
            Place::Page(page) => Anchor::Page(*page),
            Place::Master { section, pages, .. } if Some(section.as_str()) == first => {
                Anchor::Master(None, master_pages(pages))
            }
            Place::Master { section, pages, .. } => match sections.get(section.as_str()) {
                Some(&id) => Anchor::Master(Some(id), master_pages(pages)),
                None => {
                    left_out += 1;
                    continue;
                }
            },
        };
        let Some(mut object) = builder.object(drawable, anchor, (0.0, 0.0))? else {
            // The reader counts the objects it does not read; these are a
            // picture, a movie or a 3D object whose file cannot be read.
            if matches!(
                drawable.kind,
                DrawableKind::Image { .. }
                    | DrawableKind::Media { .. }
                    | DrawableKind::Model { .. }
            ) {
                left_out += 1;
            }
            continue;
        };
        if matches!(
            drawable.place,
            Place::Master {
                background: true,
                ..
            }
        ) {
            object.wrap = Wrap::Behind;
        }
        comment_object(builder.importer, source, drawable, &mut object)?;
        comment_cells(builder.importer, source, drawable, &mut object)?;
        let index = builder.importer.document.objects().len();
        builder
            .importer
            .document
            .apply(Op::InsertObject { index, object })?;
    }
    // The objects in the lines of the body, each where its mark is.
    let inline = std::mem::take(&mut builder.importer.inline);
    let mut inline_left_out = 0;
    for (id, attachment) in inline {
        let drawable = source
            .attachments
            .iter()
            .find(|(a, _)| *a == attachment)
            .map(|(_, d)| d);
        let built = drawable
            .map(|d| builder.object(d, Anchor::InText, (0.0, 0.0)))
            .transpose()?
            .flatten();
        let (Some(mut object), Some(drawable)) = (built, drawable) else {
            inline_left_out += 1;
            remove_mark(&mut builder.importer.document, id)?;
            continue;
        };
        object.id = id;
        object.frame.x = Length::ZERO;
        object.frame.y = Length::ZERO;
        object.rotation = 0;
        object.wrap = Wrap::Both;
        comment_object(builder.importer, source, drawable, &mut object)?;
        comment_cells(builder.importer, source, drawable, &mut object)?;
        let index = builder.importer.document.objects().len();
        builder
            .importer
            .document
            .apply(Op::InsertObject { index, object })?;
    }
    Ok((left_out, inline_left_out))
}

/// Puts on an object the comments of Pages '09 on it, which name its
/// object ID; they have no author, date or replies, as those on the text
/// (W149).
fn comment_object(
    importer: &mut Importer<'_>,
    source: &iwork::PagesDocument,
    drawable: &Drawable,
    object: &mut Object,
) -> Result<(), FilterError> {
    let Some(target) = &drawable.id else {
        return Ok(());
    };
    for annotation in source.annotations.iter().filter(|a| &a.target == target) {
        let id = importer.document.new_id();
        importer.document.apply(Op::SetComment {
            id,
            comment: Some(desk_model::Comment {
                id,
                author: "".into(),
                date: None,
                text: annotation.text.as_str().into(),
                replies: std::sync::Arc::new([]),
                surface: None,
            }),
        })?;
        object.comments = object.comments.with(id);
        importer.comments_on_objects.insert(target.clone());
    }
    Ok(())
}

/// Whether the engine reads a formula and has each function it calls.
fn computable(formula: &str) -> bool {
    use desk_formula::Expr;
    fn known(expr: &Expr) -> bool {
        match expr {
            Expr::Call(name, args) => {
                desk_formula::function(name).is_some() && args.iter().all(known)
            }
            Expr::Unary(_, e) => known(e),
            Expr::Binary(_, a, b) | Expr::Between(a, b) => known(a) && known(b),
            Expr::List(parts) => parts.iter().all(known),
            _ => true,
        }
    }
    desk_formula::Formula::parse(formula).is_ok_and(|f| known(&f.expr))
}

/// A table of Pages '09 as a table of the model: its grid, the sizes of
/// its rows and columns, its headers and footers, what its cells hold, its
/// merged cells (B-048, TAB-01), and its look (B-049): the fills of its
/// parts and of its cells, the font, color, alignment and wrapping of
/// their text, every other row filled, and its lines.
fn table_of(source: &iwork::Table) -> desk_model::Table {
    use desk_model::table::{Area, Content, Num};
    let mut table = desk_model::Table::new(source.rows(), source.cols());
    table.name = source.name.clone();
    table.options.show_name = source.name_shown;
    table.options.right_to_left = source.right_to_left;
    let thousandths = |pt: f64| (pt * 1000.0).round().clamp(1000.0, f64::from(u32::MAX)) as u32;
    for (c, width) in source.widths.iter().enumerate() {
        table.set_width(c as u32, thousandths(*width));
    }
    for (r, height) in source.heights.iter().enumerate() {
        table.set_height(r as u32, thousandths(*height));
    }
    let _ = table.set_header_rows(source.header_rows.min(5));
    let _ = table.set_header_cols(source.header_cols.min(5));
    let _ = table.set_footer_rows(source.footer_rows.min(5));
    for cell in &source.cells {
        let content = match &cell.content {
            iwork::CellContent::Empty => Content::Empty,
            iwork::CellContent::Text(text) => Content::Text(text.as_str().into()),
            iwork::CellContent::Number(n) => Content::Number(Num(*n)),
            iwork::CellContent::Date(d) => Content::Date(Num(*d)),
            iwork::CellContent::Duration(d) => Content::Duration(Num(*d)),
            iwork::CellContent::Formula(f) => match (computable(f), &cell.value) {
                // A formula of a function the engine does not have keeps
                // the value Pages showed (W169).
                (false, iwork::CellContent::Number(n)) => Content::Number(Num(*n)),
                (false, iwork::CellContent::Date(d)) => Content::Date(Num(*d)),
                (false, iwork::CellContent::Duration(d)) => Content::Duration(Num(*d)),
                (false, iwork::CellContent::Text(text)) => Content::Text(text.as_str().into()),
                _ => Content::Formula(f.clone()),
            },
        };
        table.set_content(cell.row, cell.col, content);
    }
    table_look(source, &mut table);
    // Pages '09 writes numbers in the format of the system, as it shows
    // them, whatever the language of the document.
    let locale = desk_model::table::Locale::system();
    for cell in source.cells.iter().filter(|c| c.rows > 1 || c.cols > 1) {
        let area = Area {
            row: cell.row,
            col: cell.col,
            rows: cell.rows,
            cols: cell.cols,
        };
        let _ = table.merge(area, &locale);
    }
    table
}

/// The fill of a cell style: none when it says none or does not say.
fn cell_fill(look: &iwork::CellLook) -> Option<desk_model::table::CellFill> {
    use desk_model::table::CellFill;
    match look.cell.get("fill")? {
        Value::Color(color) => Some(CellFill::Color(rgba(*color))),
        Value::Gradient { angle, stops, .. } if stops.len() >= 2 => Some(CellFill::Gradient {
            start: rgba(stops[0].1),
            end: rgba(stops[stops.len() - 1].1),
            angle: (angle.to_degrees().round() as i64).rem_euclid(360) as i16,
        }),
        _ => None,
    }
}

/// The format of a cell of Pages '09 as a format of tables (TAB-28).
fn cell_format(format: &iwork::CellFormat) -> desk_model::table::Format {
    use desk_model::table::{CustomFormat, DurationStyle, Format, Negative};
    let negative = |n: &iwork::NumberFormat| match n.negative {
        1 => Negative::Red,
        2 => Negative::Parentheses,
        3 => Negative::RedParentheses,
        _ => Negative::Minus,
    };
    let custom = |name: &str, pattern: &str| {
        if pattern.is_empty() {
            Format::Automatic
        } else {
            Format::Custom(CustomFormat {
                name: name.to_owned(),
                pattern: pattern.into(),
            })
        }
    };
    match format {
        iwork::CellFormat::Automatic | iwork::CellFormat::Other(_) => Format::Automatic,
        iwork::CellFormat::Currency(n) => Format::Currency {
            symbol: match n.currency.as_str() {
                "BRL" | "" => "R$".to_owned(),
                "USD" => "US$".to_owned(),
                "EUR" => "€".to_owned(),
                "GBP" => "£".to_owned(),
                "JPY" => "¥".to_owned(),
                code => code.to_owned(),
            },
            decimals: n.decimals.map(|d| d.min(30)),
            thousands: n.thousands,
            negative: negative(n),
            accounting: n.accounting,
        },
        iwork::CellFormat::Percent(n) => Format::Percent {
            decimals: n.decimals.map(|d| d.min(30)),
            thousands: n.thousands,
            negative: negative(n),
        },
        iwork::CellFormat::Scientific(n) => Format::Scientific {
            decimals: n.decimals.map(|d| d.min(30)),
        },
        iwork::CellFormat::Text => Format::Text,
        // The pattern of a date of Pages '09, as `dd/MM/yy HH:mm`, is in
        // the syntax of the custom formats of tables.
        iwork::CellFormat::DateTime(pattern) => custom(pattern, pattern),
        iwork::CellFormat::Duration(pattern) => Format::Duration {
            style: if pattern.contains(':') {
                DurationStyle::Clock
            } else {
                DurationStyle::Compact
            },
            units: duration_units(pattern),
        },
        iwork::CellFormat::Base(n) => Format::Base {
            base: n.base.filter(|b| (2..=36).contains(b)).unwrap_or(10),
            places: n.base_places.unwrap_or(0).min(32),
            twos_complement: n.base_minus == Some(false),
        },
        iwork::CellFormat::Custom(n) => custom(n.name.as_deref().unwrap_or(&n.pattern), &n.pattern),
    }
}

/// The units of a pattern of durations of Pages '09, such as
/// `hhh mmm sss`: the first and the last one named.
fn duration_units(
    pattern: &str,
) -> Option<(
    desk_model::table::DurationUnit,
    desk_model::table::DurationUnit,
)> {
    use desk_model::table::DurationUnit;
    let mut units = pattern.chars().filter_map(|c| match c {
        'w' => Some(DurationUnit::Weeks),
        'd' => Some(DurationUnit::Days),
        'h' => Some(DurationUnit::Hours),
        'm' => Some(DurationUnit::Minutes),
        's' => Some(DurationUnit::Seconds),
        'f' | 'S' => Some(DurationUnit::Milliseconds),
        _ => None,
    });
    let first = units.next()?;
    let last = units.next_back().unwrap_or(first);
    Some((first.min(last), first.max(last)))
}

/// A rule of conditional formatting of Pages '09 as one of tables
/// (TAB-21): none for a kind of condition whose code the project's files
/// do not show (B-050).
fn cell_rule(rule: &iwork::CellRule) -> Option<desk_model::table::Rule> {
    use desk_model::table::{Condition, Num, Operand, Rule, RuleKind, RuleStyle};
    let operand = |i: usize| match rule.operands.get(i)? {
        iwork::RuleOperand::Number(n) => Some(Operand::Number(Num(*n))),
        iwork::RuleOperand::Text(t) => Some(Operand::Text(t.clone())),
    };
    let condition = match rule.kind {
        // tab-21: the rule that Pages saved as not equal to 50.
        6 => Condition::NotEqual(operand(0)?),
        _ => return None,
    };
    Some(Rule {
        kind: RuleKind::Number,
        condition,
        style: RuleStyle {
            text_color: rule.font_color.map(rgba),
            bold: rule.bold,
            italic: rule.italic,
            underline: rule.underline,
            strike: rule.strike,
            fill: rule.fill.map(rgba),
        },
    })
}

/// The look of a table of Pages '09 on a table of the model (B-049).
fn table_look(source: &iwork::Table, table: &mut desk_model::Table) {
    use desk_model::table::{Border, CellFill, HAlign, LineStyle, VAlign};
    let look = |i: Option<usize>| i.and_then(|i| source.looks.get(i));
    let color_of = |i: Option<usize>| match look(i).and_then(cell_fill) {
        Some(CellFill::Color(color)) => Some(color),
        _ => None,
    };
    // The parts of the table, from its table style.
    let [header_row, header_column, footer, body] = source.part_looks;
    if source.part_looks.iter().any(Option::is_some) {
        table.style.header_row_fill = color_of(header_row);
        table.style.header_column_fill = color_of(header_column);
        table.style.footer_fill = color_of(footer);
        table.style.body_fill = color_of(body);
    }
    table.style.alternating = source.banded.map(rgba);
    let body_look = look(body);
    let (font, size) = match body_look {
        Some(l) => (
            l.text
                .string("fontName")
                .filter(|n| !n.is_empty())
                .map(|n| super::font_face(n).0),
            l.text.number("fontSize").filter(|s| *s > 0.0),
        ),
        None => (None, None),
    };
    if let Some(font) = &font {
        table.style.font = font.clone();
    }
    if let Some(size) = size {
        table.style.font_size = (size * 1000.0).round() as u32;
    }
    if let Some(Value::Padding { left, .. }) = body_look.and_then(|l| l.layout.get("padding")) {
        table.style.padding = (left.max(0.0) * 1000.0).round() as u32;
    }
    let of_table = table.style.padding;
    let (rows, cols) = (source.rows(), source.cols());
    for r in 0..rows {
        for c in 0..cols {
            let index = source
                .cell_looks
                .get((r * cols + c) as usize)
                .copied()
                .flatten();
            let Some(look) = look(index) else { continue };
            let area_fill = match table.region(r, c) {
                desk_table::Region::HeaderRow => table.style.header_row_fill,
                desk_table::Region::HeaderColumn => table.style.header_column_fill,
                desk_table::Region::Footer => table.style.footer_fill,
                desk_table::Region::Body => table.style.body_fill,
            };
            let style = &mut table.cell_mut(r, c).style;
            let fill = cell_fill(look);
            if fill != area_fill.map(CellFill::Color) {
                // A cell without a fill in a part that has one shows the
                // page through it, which is white: the fill of a cell of
                // the model is none for that of its part.
                style.fill = fill.or_else(|| {
                    area_fill.map(|_| CellFill::Color(desk_model::table::Rgba::rgb(255, 255, 255)))
                });
            }
            let text = &look.text;
            let bold = |on: bool| on.then_some(FontWeight::BOLD);
            style.text.change_letters(|letters| {
                if let Some(name) = text.string("fontName").filter(|n| !n.is_empty()) {
                    let (family, weight, italic) = super::font_face(name);
                    letters.weight = bold(weight.is_bold());
                    letters.italic = italic.then_some(true);
                    if Some(&family) != font.as_ref() {
                        letters.font_family = Some(family.into());
                    }
                }
                if let Some(on) = text.number("bold") {
                    letters.weight = bold(on != 0.0);
                }
                if let Some(on) = text.number("italic") {
                    letters.italic = (on != 0.0).then_some(true);
                }
                if let Some(s) = text.number("fontSize").filter(|s| *s > 0.0)
                    && Some(s) != size
                {
                    letters.font_size = Some(Length::from_pt(s));
                }
                if let Some(Value::Color(color)) = text.get("fontColor") {
                    let color = rgba(*color);
                    letters.color = Some(color).filter(|color| *color != desk_model::Rgba::BLACK);
                }
            });
            style.h_align = match text.number("alignment").map(|a| a as i64) {
                Some(0) => HAlign::Left,
                Some(1) => HAlign::Right,
                Some(2) => HAlign::Center,
                Some(3) => HAlign::Justify,
                // Natural, by the kind of the value.
                Some(4) => HAlign::Auto,
                // A style that does not say is left aligned, as Pages
                // shows the numbers of tab-14.
                _ => HAlign::Left,
            };
            style.v_align = match look.layout.number("verticalAlignment").map(|a| a as i64) {
                Some(1) => VAlign::Middle,
                Some(2) => VAlign::Bottom,
                _ => VAlign::Top,
            };
            if let Some(Value::Padding { left, .. }) = look.layout.get("padding") {
                let inset = (left.max(0.0) * 1000.0).round() as u32;
                style.inset = Some(inset).filter(|inset| *inset != of_table);
            }
            if let Some(wrap) = look.cell.number("SFTCellTextWrapProperty") {
                style.wrap = wrap != 0.0;
            }
            let format = cell_format(&look.format);
            let rules: Vec<_> = look.rules.iter().filter_map(cell_rule).collect();
            let cell = table.cell_mut(r, c);
            cell.format = format;
            if !rules.is_empty() {
                cell.rules = rules.into();
            }
        }
    }
    // The lines.
    let border = |stroke: &Option<desk_iwork::sf::Stroke>| {
        stroke.as_ref().and_then(|s| {
            let style = match &s.pattern {
                desk_iwork::sf::StrokePattern::Empty => return None,
                desk_iwork::sf::StrokePattern::Solid => LineStyle::Solid,
                desk_iwork::sf::StrokePattern::Dashes(d) if d.first().is_some_and(|d| *d < 1.5) => {
                    LineStyle::Dotted
                }
                desk_iwork::sf::StrokePattern::Dashes(_) => LineStyle::Dashed,
            };
            Some(Border {
                width: (s.width * 1000.0).round().clamp(1.0, 100_000.0) as u32,
                color: rgba(s.color),
                style,
            })
        })
    };
    if source.h_lines.len() == ((rows + 1) * cols) as usize {
        for i in 0..=rows {
            for c in 0..cols {
                table.set_h_border(i, c, border(&source.h_lines[(i * cols + c) as usize]));
            }
        }
    }
    if source.v_lines.len() == (rows * (cols + 1)) as usize {
        for r in 0..rows {
            for j in 0..=cols {
                table.set_v_border(r, j, border(&source.v_lines[(r * (cols + 1) + j) as usize]));
            }
        }
    }
    table.settle_lines();
}

/// Puts on the cells of a table the comments of Pages '09 on them, which
/// name the object ID of the cell in `sl:cell-annotations` (W149,
/// TAB-27).
fn comment_cells(
    importer: &mut Importer<'_>,
    source: &iwork::PagesDocument,
    drawable: &Drawable,
    object: &mut Object,
) -> Result<(), FilterError> {
    let (DrawableKind::Table(cells), ObjectKind::Table(table)) = (&drawable.kind, &mut object.kind)
    else {
        return Ok(());
    };
    for (row, col, target) in &cells.comments {
        let Some(annotation) = source.annotations.iter().find(|a| &a.target == target) else {
            continue;
        };
        let (row, col) = (table.span(*row, *col).row, table.span(*row, *col).col);
        if Arc::make_mut(table).cell(row, col).comment.is_some() {
            continue;
        }
        let id = importer.document.new_id();
        importer.document.apply(Op::SetComment {
            id,
            comment: Some(desk_model::Comment {
                id,
                author: "".into(),
                date: None,
                text: annotation.text.as_str().into(),
                replies: std::sync::Arc::new([]),
                surface: None,
            }),
        })?;
        Arc::make_mut(table).cell_mut(row, col).comment = std::num::NonZeroU64::new(id.get());
        importer.comments_on_objects.insert(target.clone());
    }
    Ok(())
}

/// Takes out of the body the mark of an object that is left out.
fn remove_mark(document: &mut desk_model::Document, id: NodeId) -> Result<(), FilterError> {
    let found = document.body().iter().find_map(|paragraph| {
        let mut offset = 0;
        for run in paragraph.runs() {
            if let Some(Some(desk_model::Field::ObjectMark { object })) = &run.attrs.field
                && *object == id
            {
                return Some((paragraph.id(), offset..offset + run.len()));
            }
            offset += run.len();
        }
        None
    });
    if let Some((paragraph, range)) = found {
        document.apply(Op::ReplaceText {
            paragraph,
            range,
            runs: Vec::new(),
        })?;
        return Ok(());
    }
    // A mark in a header or a footer.
    let Some((desk_model::Story::Margin { section, place }, at)) =
        document.story_object_marks().get(&id).copied()
    else {
        return Ok(());
    };
    let Some(paragraphs) = document
        .all_headers_footers()
        .into_iter()
        .find(|(s, _)| *s == section)
        .map(|(_, margins)| margins.get(place).to_vec())
    else {
        return Ok(());
    };
    let mark = |run: &desk_model::Run| matches!(&run.attrs.field, Some(Some(desk_model::Field::ObjectMark { object })) if *object == id);
    let paragraphs = paragraphs
        .into_iter()
        .map(|p| {
            if p.id() != at.paragraph {
                return Ok(p);
            }
            let runs: Vec<desk_model::Run> = p.runs().filter(|r| !mark(r)).cloned().collect();
            desk_model::Paragraph::from_runs(p.id(), p.style(), p.attrs().clone(), runs)
        })
        .collect::<Result<Vec<_>, _>>()?;
    document.apply(Op::SetHeaderFooter {
        section,
        place,
        paragraphs,
    })?;
    Ok(())
}

/// The yaw, pitch and roll of a 3D object, in hundredths of a degree, from
/// its turns in degrees about its Y, X and Z axes (B-093).
fn model_turn((yaw, pitch, roll): (f64, f64, f64)) -> (i32, i32, i32) {
    // Within a half turn each way, as 300 degrees is -60.
    let within = |d: f64| (d + 180.0).rem_euclid(360.0) - 180.0;
    let hundredths = |d: f64| (within(d) * 100.0).round() as i32;
    // A pitch past a quarter turn is the same turn as half a turn of yaw
    // and roll with the pitch less than a quarter.
    let p = within(pitch);
    if p.abs() > 90.0 {
        let pitch = p.signum() * 180.0 - p;
        return (
            hundredths(yaw + 180.0),
            hundredths(pitch),
            hundredths(roll + 180.0),
        );
    }
    (hundredths(yaw), hundredths(p), hundredths(roll))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn obj_35_the_ends_and_the_patterns_of_a_line_are_the_nearest() {
        let end = |name: &str| line_end(Some(&Value::LineEnd(name.into())));
        for (name, expected) in [
            ("filled arrow", LineEnd::Arrow),
            ("Open Arrow", LineEnd::OpenArrow),
            ("filled circle", LineEnd::Circle),
            ("open circle", LineEnd::OpenCircle),
            ("filled diamond", LineEnd::Diamond),
            ("filled square", LineEnd::Square),
            ("open square", LineEnd::OpenSquare),
            ("inverted arrow", LineEnd::ReversedArrow),
            ("line", LineEnd::Bar),
            ("none", LineEnd::None),
        ] {
            assert_eq!(end(name), expected, "{name}");
        }
        let dashes = |dashes: &[f64]| pattern(&StrokePattern::Dashes(dashes.to_vec()));
        assert_eq!(dashes(&[1.0, 1.0]), BorderStyle::Dotted);
        assert_eq!(dashes(&[2.0, 2.0]), BorderStyle::Dashed);
        assert_eq!(dashes(&[4.0, 2.0]), BorderStyle::LongDashed);
        assert_eq!(dashes(&[0.001, 2.0]), BorderStyle::RoundDots);
        assert_eq!(pattern(&StrokePattern::Solid), BorderStyle::Solid);
    }

    #[test]
    fn b093_a_pitch_past_a_quarter_turn_turns_the_model_over() {
        assert_eq!(model_turn((45.0, 30.0, -60.0)), (4500, 3000, -6000));
        assert_eq!(model_turn((0.0, 150.0, 0.0)), (-18000, 3000, -18000));
        assert_eq!(model_turn((10.0, -120.0, 20.0)), (-17000, -6000, -16000));
    }

    #[test]
    fn obj_17_the_traced_outline_of_a_picture_is_placed_in_its_mask() {
        let whole = Frame::from_pt(0.0, 0.0, 100.0, 50.0);
        // A triangle over the picture, in its natural size of 200 by 100.
        let traced = "M 0 0 L 200 0 L 100 100 Z";
        let outline = traced_outline(traced, (200.0, 100.0), whole, whole).unwrap();
        assert_eq!(&*outline, &[(0, 0), (10_000, 0), (5_000, 10_000)]);
        // Its right half shows: the outline is kept inside it.
        let shown = Frame::from_pt(50.0, 0.0, 50.0, 50.0);
        let outline = traced_outline(traced, (200.0, 100.0), whole, shown).unwrap();
        assert_eq!(&*outline, &[(0, 0), (10_000, 0), (0, 10_000)]);
        assert!(traced_outline("M 0 0 L 1 1", (0.0, 1.0), whole, whole).is_none());
    }

    #[test]
    fn a_formula_of_an_unknown_function_keeps_its_value() {
        assert!(computable("=SUM(A1:B1)*2"));
        assert!(!computable("=STOCK(\"AAPL\",0)"));
        assert!(!computable("=SUM(STOCK(\"AAPL\",0))"));
        let cell = |content, value| iwork::TableCell {
            content,
            value,
            rows: 1,
            cols: 1,
            ..iwork::TableCell::default()
        };
        let source = iwork::Table {
            widths: vec![50.0],
            heights: vec![20.0],
            cells: vec![cell(
                iwork::CellContent::Formula("=STOCK(\"AAPL\",0)".into()),
                iwork::CellContent::Number(3.0),
            )],
            ..iwork::Table::default()
        };
        let table = table_of(&source);
        assert_eq!(
            table.cell(0, 0).content,
            desk_model::table::Content::Number(desk_model::table::Num(3.0))
        );
    }
}

// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The objects in the display list: shapes, pictures, drawings, galleries,
//! movies, equations and charts (OBJ-01, OBJ-08).

use desk_layout::{PlacedLine, PlacedObject};
use desk_model::chart::PathOp;
use desk_model::{LineEnd, ObjectKind, Rgba, ShadowKind, Shape};

use crate::display::{DisplayList, Item, Paint, PathStroke, tagged, untagged};
use crate::fills::{faded, fill_paint};
use crate::frames::frame_items;
use crate::line_items::{line_items, smooth_path};
use crate::shadow_shape::shadow_caster;
use crate::table_items::table_items;
use crate::tags::{self, Around, Path};

/// The part of half the side of a sound that its round button takes: the
/// ring of a selected one is around it, in the frame.
pub const SOUND_BUTTON: f32 = 0.8;

/// The items that draw an object, and its title and caption upright
/// above and below it (W122), with the elements they are `around` in a
/// tagged PDF.
pub(crate) fn object_item(placed: &PlacedObject, around: Option<Around>) -> Item {
    let path = around.and_then(|around| around.object(&placed.object));
    let body = object_body_item(placed, around, path.as_ref());
    if placed.title.is_empty() && placed.caption.is_empty() {
        return body;
    }
    let mut list = DisplayList::default();
    list.items.push(body);
    let order = around.map_or(0, |around| around.order);
    let [title, caption] = [0, 1].map(|which| Some((tags::caption(path.as_ref()?, which), order)));
    let title = placed.title.iter().map(|line| (line, title.clone()));
    let caption = placed.caption.iter().map(|line| (line, caption.clone()));
    list.lines(title.chain(caption));
    tagged(None, 0, list.items)
}

/// The items that draw an object: its shape, picture or text, with its
/// rotation, flips and opacity (OBJ-01, OBJ-08, OBJ-13). `path` has its
/// own elements in a tagged PDF.
fn object_body_item(placed: &PlacedObject, around: Option<Around>, path: Option<&Path>) -> Item {
    let object = &placed.object;
    let (x, y, w, h) = (placed.x, placed.y, placed.width, placed.height);
    let mut list = DisplayList::default();
    let style = &object.style;
    let fill = style
        .fill
        .clone()
        .map(|fill| fill_paint(fill, (x, y, w, h)));
    // A picture frame takes the place of the line (OBJ-36).
    let stroke = style
        .stroke
        .filter(|_| style.frame.is_none())
        .map(|stroke| {
            let width = stroke.width.to_pt() as f32;
            PathStroke {
                width,
                color: stroke.color,
                dashes: stroke
                    .style
                    .dashes(f64::from(width))
                    .into_iter()
                    .map(|d| d as f32)
                    .collect(),
                brush: stroke.style.brush(),
                round: stroke.style.is_round(),
            }
        });
    let mut flips = true;
    let order = around.map_or(0, |around| around.order);
    // The elements of the paragraphs of its text.
    let text = around
        .zip(path)
        .and_then(|(around, path)| around.text(object, path));
    let text = text.as_deref();
    let cells = path.filter(|_| match &object.kind {
        ObjectKind::Table(table) => around.is_some_and(|around| around.cells(table)),
        _ => false,
    });
    // What has neither text nor cells is one piece, with all it draws.
    let whole = path.filter(|_| text.is_none() && cells.is_none());
    let line = |line: &PlacedLine| Some((text?.get(line.paragraph)?.1.clone(), order));
    let inline = |placed: &PlacedObject| {
        let around = around
            .zip(text)
            .and_then(|(a, text)| a.line(&placed.object, text));
        object_item(placed, around)
    };
    match &object.kind {
        ObjectKind::Shape(Shape::Line { rising }) => {
            let (y0, y1) = if *rising { (y + h, y) } else { (y, y + h) };
            if let (Some(stroke), Some(model)) = (stroke, style.stroke) {
                list.items.extend(line_items(
                    vec![PathOp::Move(x, y0), PathOp::Line(x + w, y1)],
                    stroke,
                    model.start,
                    model.end,
                ));
            }
        }
        ObjectKind::Shape(shape @ Shape::Connection(_)) => {
            if let (Some(stroke), Some(model)) = (stroke, style.stroke) {
                list.items.extend(line_items(
                    shape_path(shape, x, y, w, h),
                    stroke,
                    model.start,
                    model.end,
                ));
            }
        }
        ObjectKind::Shape(shape) => {
            let path = Item::Path {
                path: shape_path(shape, x, y, w, h),
                fill,
                stroke,
            };
            if placed.lines.is_empty() {
                list.items.push(path);
            } else {
                // The shape is flipped around its center, and its text
                // is not (OBJ-08).
                flips = false;
                let (cx, cy) = placed.center();
                let sx = if object.flip_horizontal { -1.0 } else { 1.0 };
                let sy = if object.flip_vertical { -1.0 } else { 1.0 };
                list.items.push(Item::Group {
                    transform: [sx, 0.0, 0.0, sy, cx - sx * cx, cy - sy * cy],
                    opacity: 1.0,
                    items: vec![path],
                });
                list.lines(placed.lines.iter().map(|l| (l, line(l))));
                // And the objects in its lines (W106).
                list.items.extend(placed.inline.iter().map(inline));
            }
        }
        ObjectKind::Image(picture) => {
            let settings = &object.picture;
            // Where the whole picture lies; the frame shows a part of it
            // when it masks it.
            let rect = settings.mask.map_or((x, y, w, h), |m| {
                (
                    x + m.x.to_pt() as f32,
                    y + m.y.to_pt() as f32,
                    m.width.to_pt() as f32,
                    m.height.to_pt() as f32,
                )
            });
            let image = if !settings.alpha.is_empty()
                || settings.alpha_kept.is_some()
                || !settings.adjust.is_none()
            {
                Item::AdjustedImage {
                    picture: picture.clone(),
                    alpha: settings.alpha.clone(),
                    kept: settings.alpha_kept.clone(),
                    adjust: settings.adjust,
                    rect,
                }
            } else {
                Item::Image {
                    picture: picture.clone(),
                    x: rect.0,
                    y: rect.1,
                    width: rect.2,
                    height: rect.3,
                }
            };
            // The outline of the mask: a rectangle, or the shape of Mask
            // with Shape (OBJ-04).
            let outline = settings
                .mask_shape
                .as_ref()
                .filter(|_| settings.mask.is_some())
                .map(|shape| shape_path(shape, x, y, w, h));
            list.items.push(match (&outline, settings.mask.is_some()) {
                (Some(path), _) => Item::ClippedTo {
                    path: path.clone(),
                    items: vec![image],
                },
                (None, true) => Item::Clipped {
                    rect: (x, y, w, h),
                    items: vec![image],
                },
                (None, false) => image,
            });
            if stroke.is_some() {
                list.items.push(Item::Path {
                    path: outline.unwrap_or_else(|| shape_path(&Shape::Rectangle, x, y, w, h)),
                    fill: None,
                    stroke,
                });
            }
        }
        ObjectKind::TextBox(_) => {
            // Text is never drawn mirrored.
            flips = false;
            if fill.is_some() || stroke.is_some() {
                list.items.push(Item::Path {
                    path: shape_path(&Shape::Rectangle, x, y, w, h),
                    fill,
                    stroke,
                });
            }
            list.lines(
                placed
                    .lines
                    .iter()
                    .filter(|line| placed.shows_line(line))
                    .map(|l| (l, line(l))),
            );
            // And the objects in those lines (W106).
            list.items.extend(
                placed
                    .inline
                    .iter()
                    .filter(|o| placed.shows_inline(o))
                    .map(inline),
            );
        }
        ObjectKind::Group(_) if object.flip_horizontal || object.flip_vertical => {
            // Each object is flipped, and not its text, as in a shape
            // flipped by itself (OBJ-08, D-154). The turn is that of the
            // whole.
            flips = false;
            let mut upright = placed.clone();
            upright.object.rotation = 0;
            let members = upright.members();
            list.items
                .extend(members.iter().map(|child| object_item(child, around)));
        }
        ObjectKind::Group(_) => {
            let children = placed.children.iter();
            list.items
                .extend(children.map(|child| object_item(child, around)));
        }
        ObjectKind::Table(table) => {
            flips = false;
            if let Some(laid) = &placed.table {
                list.items
                    .extend(table_items(table, laid, x, y, cells, order));
            }
            // And the objects in the lines of its cells (W106).
            let of_cell = |object: &PlacedObject| {
                let (laid, path) = placed.table.as_ref().zip(cells)?;
                let has = |cell: &&std::sync::Arc<desk_layout::CellLayout>| {
                    cell.objects.iter().any(|(id, _)| *id == object.object.id)
                };
                let cell = laid.cells.iter().find(has)?;
                Some(tags::cell(path, table, cell.row, cell.col))
            };
            list.items.extend(placed.inline.iter().map(|object| {
                let path = of_cell(object);
                let around = around.zip(path.as_deref());
                object_item(object, around.map(|(a, path)| Around { path, ..a }))
            }));
        }
        ObjectKind::Chart(_) => {
            if fill.is_some() || stroke.is_some() {
                list.items.push(Item::Path {
                    path: shape_path(&Shape::Rectangle, x, y, w, h),
                    fill: fill.clone(),
                    stroke: stroke.clone(),
                });
            }
            if let Some(laid) = &placed.chart {
                list.items.extend(chart_items(laid, x, y));
            }
        }
        ObjectKind::Equation(_) => {
            // Text is never drawn mirrored.
            flips = false;
            if fill.is_some() || stroke.is_some() {
                list.items.push(Item::Path {
                    path: shape_path(&Shape::Rectangle, x, y, w, h),
                    fill: fill.clone(),
                    stroke: stroke.clone(),
                });
            }
            if let Some(laid) = &placed.equation {
                list.items.extend(equation_items(laid, x, y, w, h));
            }
        }
        ObjectKind::Media(media) => {
            match &media.poster {
                Some(poster) if !media.is_sound() => list.items.push(Item::Image {
                    picture: poster.clone(),
                    x,
                    y,
                    width: w,
                    height: h,
                }),
                _ => list.items.extend(media_icon(media.is_sound(), x, y, w, h)),
            }
            if stroke.is_some() {
                list.items.push(Item::Path {
                    path: shape_path(&Shape::Rectangle, x, y, w, h),
                    fill: None,
                    stroke,
                });
            }
        }
        ObjectKind::Model(model) => {
            if fill.is_some() {
                list.items.push(Item::Path {
                    path: shape_path(&Shape::Rectangle, x, y, w, h),
                    fill,
                    stroke: None,
                });
            }
            list.items.push(Item::Model {
                model: model.clone(),
                rect: (x, y, w, h),
            });
            if stroke.is_some() {
                list.items.push(Item::Path {
                    path: shape_path(&Shape::Rectangle, x, y, w, h),
                    fill: None,
                    stroke,
                });
            }
        }
        ObjectKind::Drawing(drawing) => {
            if fill.is_some() {
                list.items.push(Item::Path {
                    path: shape_path(&Shape::Rectangle, x, y, w, h),
                    fill,
                    stroke: None,
                });
            }
            list.items.extend(drawing_items(drawing, (x, y, w, h)));
            if stroke.is_some() {
                list.items.push(Item::Path {
                    path: shape_path(&Shape::Rectangle, x, y, w, h),
                    fill: None,
                    stroke,
                });
            }
        }
        ObjectKind::Gallery(gallery) => {
            list.items
                .extend(gallery_items(gallery, fill, (x, y, w, h)));
            if stroke.is_some() {
                list.items.push(Item::Path {
                    path: shape_path(&Shape::Rectangle, x, y, w, h),
                    fill: None,
                    stroke,
                });
            }
        }
        _ => {}
    }
    if let Some(frame) = style.frame
        && !matches!(&object.kind, ObjectKind::Shape(shape) if shape.is_line())
    {
        list.items.extend(frame_items(frame, (x, y, w, h)));
    }
    // Rotated counterclockwise around the center, and flipped, on a page
    // whose heights go down.
    let (cx, cy) = placed.center();
    let (sin, cos) = (-placed.angle()).sin_cos();
    let sx = if flips && object.flip_horizontal {
        -1.0
    } else {
        1.0
    };
    let sy = if flips && object.flip_vertical {
        -1.0
    } else {
        1.0
    };
    let (xx, yx, xy, yy) = (cos * sx, sin * sx, -sin * sy, cos * sy);
    let transform = [
        xx,
        yx,
        xy,
        yy,
        cx - (xx * cx + xy * cy),
        cy - (yx * cx + yy * cy),
    ];
    let opacity = f32::from(style.opacity.min(100)) / 100.0;
    if let Some(path) = whole {
        list.items = vec![tagged(Some(path.clone()), order, list.items)];
    }
    let object = Item::Group {
        transform,
        opacity: 1.0,
        items: list.items,
    };
    let mut items = Vec::new();
    // The shadow falls on the page the same way however the object is
    // turned, and fades with it.
    if let Some(shadow) = style.shadow {
        let (dx, dy) = shadow.offset_xy();
        let mut color = shadow.color;
        color.a = (u16::from(color.a) * u16::from(shadow.opacity.min(100)) / 100) as u8;
        let upside_down = sy < 0.0;
        let caster = shadow_caster(shadow.kind, &object, transform, (x, y, w, h), upside_down);
        // A curved shadow is softer, and falls as far as it is blurred, so
        // that it shows under the edges that face down and not over the
        // others, as measured in Pages 16.0 (B-115, D-171).
        let (blur, fall) = match (shadow.kind, shadow.blur.to_pt() as f32) {
            (ShadowKind::Curved { .. }, blur) => (blur * 1.3, blur * 1.3),
            (ShadowKind::Drop | ShadowKind::Contact { .. }, blur) => (blur, 0.0),
        };
        items.push(Item::CastShadow {
            items: vec![caster],
            offset: (dx as f32, dy as f32 + fall),
            blur,
            color,
        });
    }
    // The reflection, below the object as it stands on the page.
    if let Some(reflection) = style.reflection.filter(|r| *r > 0) {
        items.push(Item::Reflection {
            items: vec![object.clone()],
            opacity: f32::from(reflection.min(100)) / 100.0,
        });
    }
    if items.is_empty() {
        let Item::Group { items, .. } = object else {
            unreachable!("the object is a group")
        };
        return Item::Group {
            transform,
            opacity,
            items,
        };
    }
    items.push(object);
    Item::Group {
        transform: [1.0, 0.0, 0.0, 1.0, 0.0, 0.0],
        opacity,
        items,
    }
}

/// A drawing (W117): its lines and fills from the first to the last, in
/// its frame. A pen draws a smooth line with round ends; a pencil a
/// thinner, lighter line with the grain of chalk over it; a crayon a
/// light, waxy line with the grain of chalk at its full width, as the
/// brushes of the artistic lines draw it (B-044); a fill fills the area
/// of its points, along the curve its line takes.
pub fn drawing_items(
    drawing: &desk_model::Drawing,
    (x, y, w, h): (f32, f32, f32, f32),
) -> Vec<Item> {
    use desk_model::{Brush, DrawingTool};
    let mut items = Vec::new();
    for stroke in drawing.strokes.iter() {
        let points: Vec<(f32, f32)> = stroke
            .points_in(f64::from(w), f64::from(h))
            .into_iter()
            .map(|(px, py)| (x + px as f32, y + py as f32))
            .collect();
        if points.is_empty() {
            continue;
        }
        let width = stroke.width.to_pt() as f32;
        let path = smooth_path(&points);
        let line = |width: f32, color: Rgba, brush: Option<Brush>| Item::Path {
            path: path.clone(),
            fill: None,
            stroke: Some(PathStroke {
                width,
                color,
                dashes: Vec::new(),
                brush,
                round: brush.is_none(),
            }),
        };
        match stroke.tool {
            DrawingTool::Pen => items.push(line(width, stroke.color, None)),
            DrawingTool::Pencil => {
                items.push(line(width * 0.6, faded(stroke.color, 0.55), None));
                items.push(line(width, faded(stroke.color, 0.8), Some(Brush::Chalk)));
            }
            DrawingTool::Crayon => {
                items.push(line(width * 0.85, faded(stroke.color, 0.35), None));
                items.push(line(width, stroke.color, Some(Brush::Chalk)));
            }
            DrawingTool::Fill => {
                let mut path = path;
                path.push(PathOp::Close);
                items.push(Item::Path {
                    path,
                    fill: Some(Paint::Color(stroke.color)),
                    stroke: None,
                });
            }
        }
    }
    items
}

/// An image gallery (W111): the picture shown, at its size and its place
/// in the frame, over the fill of the object; a light gray frame while it
/// has no pictures yet.
fn gallery_items(
    gallery: &desk_model::Gallery,
    fill: Option<Paint>,
    (x, y, w, h): (f32, f32, f32, f32),
) -> Vec<Item> {
    let mut items = Vec::new();
    let back = match (&fill, gallery.shown_image()) {
        (Some(fill), _) => Some(fill.clone()),
        (None, None) => Some(Paint::Color(Rgba::rgb(0xde, 0xe0, 0xe3))),
        (None, Some(_)) => None,
    };
    if let Some(back) = back {
        items.push(Item::Path {
            path: shape_path(&Shape::Rectangle, x, y, w, h),
            fill: Some(back),
            stroke: None,
        });
    }
    if let Some(image) = gallery.shown_image() {
        let (ix, iy, iw, ih) = image
            .place
            .area(&image.picture, (f64::from(w), f64::from(h)));
        items.push(Item::Clipped {
            rect: (x, y, w, h),
            items: vec![Item::Image {
                picture: image.picture.clone(),
                x: x + ix as f32,
                y: y + iy as f32,
                width: iw as f32,
                height: ih as f32,
            }],
        });
    }
    items
}

/// What stands for a movie without a poster frame, or for a sound: a dark
/// frame with a triangle, or a round dark button with a speaker (OBJ-18, B-124-media AC-13).
fn media_icon(sound: bool, x: f32, y: f32, w: f32, h: f32) -> Vec<Item> {
    use PathOp::{Close, Curve, Line, Move};
    let filled = |path, color| Item::Path {
        path,
        fill: Some(Paint::Color(color)),
        stroke: None,
    };
    let (cx, cy) = (x + w / 2.0, y + h / 2.0);
    if !sound {
        let r = w.min(h) * 0.18;
        return vec![
            filled(
                shape_path(&Shape::Rectangle, x, y, w, h),
                Rgba::rgb(0x2b, 0x2b, 0x2b),
            ),
            filled(
                vec![
                    Move(cx - r * 0.6, cy - r),
                    Line(cx + r, cy),
                    Line(cx - r * 0.6, cy + r),
                    Close,
                ],
                Rgba::rgb(0xee, 0xee, 0xee),
            ),
        ];
    }
    let r = w.min(h) / 2.0 * SOUND_BUTTON;
    let at = |dx: f32, dy: f32| (cx + dx * r, cy + dy * r);
    let line = |dx, dy| {
        let (x, y) = at(dx, dy);
        Line(x, y)
    };
    let wave = |dx: f32, dy: f32| {
        let ((x0, y0), (x1, y1), (x2, y2)) =
            (at(dx, -dy), at(dx + dy * 0.6, -dy * 0.4), at(dx, dy));
        Item::Path {
            path: vec![Move(x0, y0), Curve(x1, y1, x1, 2.0 * cy - y1, x2, y2)],
            fill: None,
            stroke: Some(PathStroke {
                width: r * 0.09,
                color: Rgba::WHITE,
                dashes: Vec::new(),
                brush: None,
                round: false,
            }),
        }
    };
    let (sx, sy) = at(-0.5, -0.18);
    vec![
        filled(
            shape_path(&Shape::Ellipse, cx - r, cy - r, 2.0 * r, 2.0 * r),
            Rgba::rgb(0x46, 0x46, 0x48),
        ),
        filled(
            vec![
                Move(sx, sy),
                line(-0.24, -0.18),
                line(0.08, -0.44),
                line(0.08, 0.44),
                line(-0.24, 0.18),
                line(-0.5, 0.18),
                Close,
            ],
            Rgba::WHITE,
        ),
        wave(0.24, 0.2),
        wave(0.36, 0.34),
    ]
}

/// How far the control points of a Bézier curve that draws a quarter of a
/// circle are from its ends, for a radius of one.
pub(crate) const KAPPA: f32 = 0.552_284_8;

/// The path of a shape in a frame.
pub fn shape_path(shape: &Shape, x: f32, y: f32, w: f32, h: f32) -> Vec<PathOp> {
    shape
        .outline(f64::from(w), f64::from(h))
        .into_iter()
        .map(|segment| segment.moved(|px, py| (x + px as f32, y + py as f32)))
        .collect()
}

/// The lines of text of a table or a chart, moved from its frame onto the
/// page.
pub(crate) fn moved_lines(lines: &[PlacedLine], dx: f32, dy: f32) -> Vec<PlacedLine> {
    lines
        .iter()
        .map(|l| PlacedLine {
            origin: (l.origin.0 + dx, l.origin.1 + dy),
            ..l.clone()
        })
        .collect()
}

fn chart_paint(paint: &desk_model::chart::SeriesFill, bounds: (f32, f32, f32, f32)) -> Paint {
    match paint {
        desk_model::chart::SeriesFill::Fill(fill) => {
            let (left, top, right, bottom) = bounds;
            fill_paint(fill.clone(), (left, top, right - left, bottom - top))
        }
        desk_model::chart::SeriesFill::Color(c) => Paint::Color(*c),
        desk_model::chart::SeriesFill::Gradient(a, b) => Paint::Linear {
            start: (bounds.0, bounds.1),
            end: (bounds.0, bounds.3),
            stops: vec![(0.0, *a), (1.0, *b)],
        },
        desk_model::chart::SeriesFill::Texture(t) => Paint::Linear {
            // The grain of a texture, as bands of its two colors.
            start: (bounds.0, bounds.1),
            end: (bounds.2, bounds.3),
            stops: (t.stops().iter())
                .map(|stop| (f32::from(stop.at) / 1000.0, stop.color))
                .collect(),
        },
    }
}

/// What an equation draws, scaled into its frame at a place on the page
/// (W104).
pub(crate) fn equation_items(
    laid: &desk_layout::EquationLayout,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
) -> Vec<Item> {
    let (scale, dx, dy) = laid.fit(w, h);
    let mut items = Vec::new();
    let mut labels = laid.labels.iter();
    for mark in &laid.drawing.marks {
        match mark {
            desk_math::Mark::Text { .. } => {
                let Some(label) = labels.next() else { continue };
                let mut list = DisplayList::default();
                list.lines(untagged(&moved_lines(&label.lines, label.at.0, label.at.1)));
                items.extend(list.items);
            }
            desk_math::Mark::Rule {
                x,
                y,
                width,
                height,
                color,
            } => items.push(Item::Path {
                path: shape_path(&Shape::Rectangle, *x, *y, *width, *height),
                fill: Some(Paint::Color(Rgba::rgb(color[0], color[1], color[2]))),
                stroke: None,
            }),
            desk_math::Mark::Stroke {
                points,
                width,
                color,
            } => items.push(Item::Stroke {
                points: points.clone(),
                closed: false,
                width: *width,
                color: Rgba::rgb(color[0], color[1], color[2]),
                dashes: Vec::new(),
            }),
        }
    }
    vec![Item::Group {
        transform: [scale, 0.0, 0.0, scale, x + dx, y + dy],
        opacity: 1.0,
        items,
    }]
}

/// A shape of a chart, at a place on the page, without its shadow.
fn chart_shape(mark: &desk_model::chart::Mark, x: f32, y: f32) -> Vec<Item> {
    let desk_model::chart::Mark::Shape {
        path,
        fill,
        stroke,
        opacity,
        ends,
        ..
    } = mark
    else {
        return Vec::new();
    };
    let ops: Vec<PathOp> = path
        .iter()
        .map(|op| op.moved(|a, b| (x + a, y + b)))
        .collect();
    let points: Vec<(f32, f32)> = ops
        .iter()
        .filter_map(|op| match *op {
            PathOp::Move(a, b) | PathOp::Line(a, b) | PathOp::Curve(_, _, _, _, a, b) => {
                Some((a, b))
            }
            PathOp::Close => None,
        })
        .collect();
    let bounds = points
        .iter()
        .fold((f32::MAX, f32::MAX, f32::MIN, f32::MIN), |b, p| {
            (b.0.min(p.0), b.1.min(p.1), b.2.max(p.0), b.3.max(p.1))
        });
    let stroke = stroke.as_ref().map(|(w, c, d)| PathStroke {
        width: *w,
        color: *c,
        dashes: d.clone(),
        brush: None,
        round: false,
    });
    let drawn = match stroke {
        Some(stroke) if *ends != (LineEnd::None, LineEnd::None) => {
            line_items(ops, stroke, ends.0, ends.1)
        }
        stroke => vec![Item::Path {
            path: ops,
            fill: fill.as_ref().map(|f| chart_paint(f, bounds)),
            stroke,
        }],
    };
    if *opacity < 1.0 {
        return vec![Item::Group {
            transform: [1.0, 0.0, 0.0, 1.0, 0.0, 0.0],
            opacity: *opacity,
            items: drawn,
        }];
    }
    drawn
}

/// The shadow that items of a chart cast.
fn chart_shadow(shadow: &desk_model::Shadow, items: Vec<Item>) -> Item {
    let (dx, dy) = shadow.displacement();
    let mut color = shadow.color;
    color.a = (u16::from(color.a) * u16::from(shadow.opacity.min(100)) / 100) as u8;
    Item::CastShadow {
        items,
        offset: (dx as f32, dy as f32),
        blur: shadow.blur.to_pt() as f32,
        color,
    }
}

/// What fills the frame of a text of a chart (T121).
fn behind_text(
    fill: &desk_model::Fill,
    (left, top, width, height): (f32, f32, f32, f32),
    (x, y): (f32, f32),
) -> Item {
    // A little past its first and its last letter.
    let (x0, x1) = (x + left - 2.0, x + left + width + 2.0);
    let (y0, y1) = (y + top, y + top + height);
    let fill = desk_model::chart::SeriesFill::Fill(fill.clone());
    Item::Path {
        path: vec![
            PathOp::Move(x0, y0),
            PathOp::Line(x1, y0),
            PathOp::Line(x1, y1),
            PathOp::Line(x0, y1),
            PathOp::Close,
        ],
        fill: Some(chart_paint(&fill, (x0, y0, x1, y1))),
        stroke: None,
    }
}

/// What a chart draws, at a place on the page (GRF-01).
fn chart_items(laid: &desk_layout::ChartLayout, x: f32, y: f32) -> Vec<Item> {
    use desk_model::chart::Mark;
    let mut items = Vec::new();
    let mut labels = laid.labels.iter();
    for mark in &laid.drawing.marks {
        match mark {
            Mark::Shape { shadow, .. } => {
                let drawn = chart_shape(mark, x, y);
                if let Some(shadow) = shadow {
                    items.push(chart_shadow(shadow, drawn.clone()));
                }
                items.extend(drawn);
            }
            Mark::Shadow { shapes, shadow } => {
                let drawn = shapes.iter().flat_map(|shape| chart_shape(shape, x, y));
                items.push(chart_shadow(shadow, drawn.collect()));
            }
            Mark::Text { background, .. } => {
                let Some(label) = labels.next() else { continue };
                let (ax, ay) = (x + label.at.0, y + label.at.1);
                let lines = moved_lines(&label.lines, ax, ay);
                let mut list = DisplayList::default();
                if let Some(fill) = background {
                    list.items.push(behind_text(fill, label.frame, (ax, ay)));
                }
                list.lines(untagged(&lines));
                if label.angle == 0.0 {
                    items.extend(list.items);
                } else {
                    // Turned counterclockwise around its point.
                    let (sin, cos) = (-label.angle.to_radians()).sin_cos();
                    items.push(Item::Group {
                        transform: [
                            cos,
                            sin,
                            -sin,
                            cos,
                            ax - (cos * ax - sin * ay),
                            ay - (sin * ax + cos * ay),
                        ],
                        opacity: 1.0,
                        items: list.items,
                    });
                }
            }
        }
    }
    items
}

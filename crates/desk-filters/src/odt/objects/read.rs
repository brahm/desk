// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The drawing objects of ODF as objects of the model.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use desk_model::{
    Anchor, Document, Frame, Length, Media, Model3d, NodeId, Object, ObjectKind, Op, POLYGON_SCALE,
    PageSetup, PageTemplate, PageTemplates, Paragraph, Placeholder, PlaceholderKind, Repeat, Shape,
    TextBox, VerticalAlignment, Wrap,
};
use desk_odf as odf;

use super::MAX_SIDE;
use super::captions::{captioned_held, captioned_inner, title_after_object};
use super::drawings::drawing_of_group;
use super::in_text::{
    NESTED_TEXT_DEPTH, ReadParagraph, drop_annotations, has_annotations, import_cell_objects,
    import_cell_texts, import_inline_objects, import_text_objects, story,
};
use super::looks::{
    by_desk, chart_picture, graphic, import_object_styles, model_look, model_wrap, object_style_of,
};
use super::pictures::{gallery_place, model_picture_settings};
use super::places::{group_turn, placement};
use super::shapes::{connector_line, custom_shape, desk_shape_of, join_connectors};
use crate::FilterError;
use crate::odt::chart_import::{Around, import_chart};
use crate::odt::formats::{char_attrs, length, para_attrs};
use crate::odt::source::Source;
use crate::paths::path_shape;

/// The kind of an object, or none when Desk cannot hold it, as a picture
/// that it cannot read.
pub(super) fn kind(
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
            let file = |href: &str| source.file(href).map(|(_, bytes)| Arc::clone(bytes));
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
                file(path).and_then(|bytes| crate::picture::picture_of(path, &bytes, MAX_SIDE))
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
            let mut built = crate::odt::tables::import_table(source, table);
            let styles = document.table_styles();
            let style = table
                .template
                .as_deref()
                .and_then(|name| styles.by_name(name));
            built.follows = style.map(|style| style.id.nonzero());
            // The other programs write the height of every row of a sheet
            // or a slide, also of those that grow.
            if table.desk.is_none() && !document.is_presentation() && !document.is_spreadsheet() {
                built.options.fixed_rows = crate::odt::tables::keeps_heights(source, table);
            }
            crate::odt::comments::import_cell_comments(document, &mut built, table)?;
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
            let locale = crate::odt::source::odf_locale(source);
            let around = Around {
                locale: &locale,
                picture: &|path| {
                    let path = path.strip_prefix("./").unwrap_or(path);
                    crate::odt::tables::picture_at(source, &format!("{href}/{path}"))
                },
                cells: &|cells| source.charts.reference(href, cells),
            };
            match import_chart(desk.as_deref(), chart, &around) {
                Some(mut chart) => {
                    chart.read_pictures(|at| {
                        let image = source.fill_image(&chart_picture(href, at))?;
                        crate::odt::tables::picture_at(source, &image.href)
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

/// How an object style of a file of Desk sets the text of a shape or a text
/// box (PXV-10, B-300).
pub(super) fn object_text(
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

/// An object of ODF, anchored to a paragraph of the body when it is in
/// one, or none when Desk cannot hold it. `setup` is the page setup that
/// positions measured from the margins need.
pub(super) fn import_one(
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
        Some(action) => crate::odt::links::of_action(action, link),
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
    for mut comment in crate::odt::comments::object_comments(&object.annotations) {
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

/// Which objects are not yet where they go: those that a tracked change
/// moved and those with a pin, with what their `desk:moved-from` and their
/// `desk:pin` say, for once the changes are read.
#[derive(Default)]
pub(in crate::odt) struct Later<'a> {
    pub moved: Vec<(NodeId, &'a str)>,
    pub pins: Vec<(NodeId, &'a str)>,
}

/// Adds the drawing objects of an ODF document to a document whose body
/// has its paragraphs, in the order of their `draw:z-index`. Gives those to
/// place once the changes are read (W148).
pub(in crate::odt) fn import_objects<'a>(
    source: &'a Source<'a>,
    document: &mut Document,
    paragraph: &mut ReadParagraph<'_>,
) -> Result<Later<'a>, FilterError> {
    import_object_styles(source, document)?;
    crate::odt::tables::import_table_styles(source, document)?;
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
                .and_then(|f| crate::odt::formats::page_fill(source, f)),
            guides: crate::odt::import::fixed_guides(&template.guides),
        });
    }
    if !templates.templates.is_empty() {
        templates.pages = pages.into_iter().collect();
        document.apply(Op::SetPageTemplates { templates })?;
    }
    Ok(ids)
}

/// The drawing objects of a master page as objects of the master of
/// `section` (INT-05), read with the styles of `styles.xml`; and those
/// that move with the paragraphs of its headers and footers, which Desk
/// puts on the master too, below the top of the header or the footer by
/// `offset`, on the pages of that one, as `framed` gives them.
pub(in crate::odt) fn import_master_objects(
    source: &Source<'_>,
    master: &odf::MasterPage,
    section: Option<NodeId>,
    framed: &[(Vec<odf::DrawObject>, f64, desk_model::MarginPages)],
    document: &mut Document,
    paragraph: &mut ReadParagraph<'_>,
) -> Result<(), FilterError> {
    let on_page: Vec<odf::DrawObject> = master
        .objects
        .iter()
        .map(|o| odf::DrawObject {
            anchor: Some("page".into()),
            anchor_page: None,
            ..o.clone()
        })
        .collect();
    let mut parts = vec![(on_page, None, 0.0)];
    for (frames, offset, pages) in framed {
        let frames = frames
            .iter()
            // Those in the line of the text are not read yet.
            .filter(|o| o.anchor.as_deref() != Some("as-char"))
            .map(|o| odf::DrawObject {
                anchor: Some("paragraph".into()),
                ..o.clone()
            })
            .collect();
        parts.push((frames, Some(*pages), *offset));
    }
    let first = document.body().get(0).map(Paragraph::id);
    for (objects, of_text, offset) in parts {
        let before = document.objects().len();
        let anchor = first.filter(|_| of_text.is_some());
        let objects = objects.iter().map(|o| (o, anchor)).collect();
        place_objects(source, document, objects, &HashMap::new(), paragraph)?;
        let added = document.objects().from(before);
        for mut object in added {
            // The objects in texts and cells of those of the part stay in
            // their lines (W106).
            if object.anchor == Anchor::InText {
                continue;
            }
            let pages = match (of_text, object.anchor) {
                (Some(pages), _) | (None, Anchor::Master(_, pages)) => pages,
                _ => desk_model::MarginPages::Default,
            };
            object.anchor = Anchor::Master(section, pages);
            object.frame.y = object.frame.y + Length::from_pt(offset);
            document.apply(Op::ReplaceObject { object })?;
        }
    }
    Ok(())
}

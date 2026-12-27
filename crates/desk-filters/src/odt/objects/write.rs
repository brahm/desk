// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The objects of the model as drawing objects of ODF.

use std::collections::{HashMap, HashSet};

use desk_model::{
    Anchor, ConnectionKind, Document, Length, Media, Model3d, NodeId, Object, ObjectKind,
    POLYGON_SCALE, Paragraph, PathSegment, PlaceholderKind, Repeat, Shape, TextBox,
    VerticalAlignment, Wrap,
};
use desk_odf as odf;

use super::drawings::group_of_drawing;
use super::in_text::{Nested, collect_placeholders, drop_placeholders, inline_placeholder};
use super::looks::{FRAME, chart_picture, odf_wrap, style_folder};
use super::pictures::odf_picture_settings;
use super::places::{moved_from, pin_of};
use super::shapes::{joined, parametric_shape};
use crate::odt::automatic::{Gradients, Index};
use crate::odt::formats::{odf_length, paragraph_properties, text_properties};
use crate::odt::stories::Stories;

/// Milliseconds as seconds, with up to three decimals.
fn odf_seconds(ms: u32) -> String {
    let text = format!("{:.3}", f64::from(ms) / 1000.0);
    text.trim_end_matches('0').trim_end_matches('.').to_owned()
}

/// The numbers of the objects of a document in its file, in their order
/// from back to front, those of the page templates last. A name made of
/// one is the same each time the document is saved, while the identifiers
/// change when it opens.
pub(in crate::odt) fn numbers(document: &Document) -> HashMap<NodeId, usize> {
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

/// What export needs to name the styles of the objects and their text.
pub(in crate::odt) struct Exporter<'a> {
    pub stories: Stories<'a>,
    /// The numbers of the objects, by [`numbers`].
    numbers: HashMap<NodeId, usize>,
    /// The objects that connection lines join, by [`joined`].
    joined: HashSet<NodeId>,
    /// Where the data styles are.
    data_index: Index,
    /// The common styles of the looks of the rules of the cells.
    pub rule_looks: HashMap<desk_table::RuleStyle, String>,
    /// The gradients that the objects fill with.
    pub(super) gradients: Gradients,
    /// The markers at the ends of their lines.
    pub markers: Vec<odf::Marker>,
    /// The patterns of their dashed lines.
    pub stroke_dashes: Vec<odf::StrokeDash>,
    /// The pictures that the objects fill with.
    pub fill_images: Vec<odf::FillImage>,
    /// The charts, by the folder of each in the package.
    pub charts: Vec<(String, odf::ChartDocument)>,
    /// Where the tables are in the sheets of the file, once a chart shows some.
    places_of_tables: Option<HashMap<NodeId, (String, u32)>>,
    /// The MathML of the equations, by the folder of each (W104).
    pub formulas: Vec<(String, String)>,
    /// The data styles of the cells.
    pub data_styles: Vec<odf::DataStyle>,
    /// What the cells with controls can take, and the name of that of each
    /// format.
    pub validations: (HashMap<desk_table::Format, String>, Vec<odf::Validation>),
}

impl crate::odt::tables::TableStyles for Exporter<'_> {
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
        if !format.is_control() || !self.stories.document.is_spreadsheet() {
            return None;
        }
        let (names, validations) = &mut self.validations;
        if let Some(name) = names.get(format) {
            return Some(name.clone());
        }
        let condition = match format {
            Format::PopUp(choices) => {
                let locale = self.stories.document.locale();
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

    fn data_style(&mut self, written: crate::odt::data_styles::Written) -> String {
        let language = self.stories.document.language();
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
            let index = &mut self.data_index;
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
        track: &mut crate::odt::tracked::Track,
    ) -> Vec<odf::Paragraph> {
        self.stories.story(paragraphs, track)
    }

    fn cell_letters(
        &mut self,
        attrs: &desk_model::CharAttrs,
        resolved: &desk_model::CharFormat,
    ) -> odf::TextProperties {
        text_properties(attrs, resolved, &mut self.stories.fills)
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

impl<'a> Exporter<'a> {
    fn new(stories: Stories<'a>) -> Self {
        let document = stories.document;
        Self {
            stories,
            numbers: numbers(document),
            joined: joined(document),
            data_index: Index::default(),
            rule_looks: HashMap::new(),
            gradients: Gradients::new("Gradient_", Vec::new()),
            markers: Vec::new(),
            stroke_dashes: Vec::new(),
            fill_images: Vec::new(),
            charts: Vec::new(),
            places_of_tables: None,
            formulas: Vec::new(),
            data_styles: Vec::new(),
            validations: Default::default(),
        }
    }

    /// Gives the file what the objects name, and gives back what writes
    /// their texts.
    fn finish(mut self, out: &mut odf::TextDocument) -> Stories<'a> {
        out.gradients = self.gradients.into_gradients();
        out.markers = self.markers;
        out.stroke_dashes = self.stroke_dashes;
        out.fill_images = self.fill_images;
        out.charts.append(&mut self.charts);
        out.formulas.append(&mut self.formulas);
        self.stories
    }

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
    pub(super) fn style(
        &mut self,
        prefix: &'static str,
        family: odf::Family,
        parent: Option<String>,
        list_style: Option<String>,
        properties: odf::Properties,
    ) -> String {
        let styles = &mut self.stories.automatic;
        styles.name(prefix, family, parent, list_style, properties)
    }

    /// The name of the style of a cell that is the automatic style `name`
    /// with rules.
    pub(in crate::odt) fn cell_style_with(
        &mut self,
        name: &str,
        maps: Vec<odf::CellMap>,
    ) -> String {
        let style = self.stories.automatic.get(odf::Family::TableCell, name);
        let mut properties = style.map_or_else(Default::default, |s| s.properties.clone());
        properties.table.maps = maps;
        self.style("Ce", odf::Family::TableCell, None, None, properties)
    }

    /// The path of a movie or a sound in the package, added when it is
    /// not there.
    fn media(&mut self, media: &Media) -> String {
        crate::picture::put(
            &mut self.stories.pictures,
            "Media/object",
            media.format().extension(),
            media.shared_data(),
        )
    }

    /// The path of a 3D model in the package, added when it is not there.
    fn model(&mut self, model: &Model3d) -> String {
        crate::picture::put(
            &mut self.stories.pictures,
            "Models/object",
            model.format().extension(),
            model.shared_data(),
        )
    }

    /// The path of a picture in the package, added when it is not there.
    pub(super) fn picture(&mut self, picture: &desk_model::Picture) -> String {
        crate::picture::put(
            &mut self.stories.pictures,
            "Pictures/object",
            picture.format().extension(),
            picture.shared_data(),
        )
    }

    /// An object as an ODF drawing object, its frame moved by `dx`, as
    /// the margin of the text that a paragraph's objects are measured
    /// from.
    pub(in crate::odt) fn object(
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
                    end.filter(|id| self.stories.document.objects().get(*id).is_some())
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
                let mut track = crate::odt::tracked::Track::new(self.stories.document);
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
                                self.stories.story(caption, &mut track)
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
                        let mut track = crate::odt::tracked::Track::new(self.stories.document);
                        self.stories.story(&text.paragraphs, &mut track)
                    },
                    chain_next: text.next.map(|id| self.text_box_name(id)),
                    thread: text.thread,
                }
            }
            ObjectKind::Table(table) => {
                let locale = self.stories.document.locale();
                let document = self.stories.document;
                odf::DrawKind::Table(crate::odt::tables::export_table(
                    table, &locale, self, document,
                ))
            }
            ObjectKind::Chart(chart) => {
                // Named by the object, apart from those of master pages.
                let folder = format!("Object {}", object.id);
                let href = format!("./{folder}");
                // Other programs find the pictures of a chart only in its
                // folder.
                let mut own = Vec::new();
                let pictures: Vec<_> = chart
                    .pictures()
                    .map(|picture| {
                        let extension = picture.format().extension();
                        let data = picture.shared_data();
                        crate::picture::put(&mut own, "Pictures/", extension, data)
                    })
                    .collect();
                let in_package = |path: &str| format!("{folder}/{path}");
                self.fill_images
                    .extend((0..).zip(&pictures).map(|(at, path)| odf::FillImage {
                        name: chart_picture(&href, at),
                        href: in_package(path),
                    }));
                let own = own.into_iter();
                (self.stories.pictures).extend(own.map(|(path, data)| (in_package(&path), data)));
                let locale = self.stories.document.locale();
                let now = desk_model::table::now();
                let chart = &*self
                    .stories
                    .document
                    .chart_shown(object.id, chart, now, &locale);
                let mut written = crate::odt::tables::export_chart(chart, w, h, &locale, &pictures);
                // LibreOffice loses the amounts of error bars, which are in no
                // sheet, when the rest of the chart is.
                let amounts = |series: &odf::ChartSeries| {
                    let mut look = series.look.iter().flat_map(|look| &look.errors);
                    look.any(|errors| errors.amounts.is_some())
                };
                if chart.cells.is_some() && !written.series.iter().any(amounts) {
                    let document = self.stories.document;
                    let places = (self.places_of_tables)
                        .get_or_insert_with(|| crate::odt::sheets::places_of_tables(document));
                    crate::odt::sheets::link_chart(
                        document,
                        places,
                        (object.id, chart),
                        &mut written,
                    );
                }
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
            let mut track = crate::odt::tracked::Track::new(self.stories.document);
            text = self.stories.story(&inside.paragraphs, &mut track);
        }
        // The object style it took is the parent of its own, which says
        // all of its look, so that nothing of the parent shows through
        // where the object differs from it.
        let parent = object
            .object_style
            .and_then(|id| self.stories.names.get(&id))
            .cloned();
        if parent.is_some() {
            g.shadow.get_or_insert_with(|| "hidden".into());
            g.opacity.get_or_insert(100.0);
        }
        let framed =
            matches!(kind, odf::DrawKind::Table(_)) && !self.stories.document.is_presentation();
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
        if self.stories.document.is_presentation()
            && let Some((action, address)) =
                object.link.as_deref().and_then(crate::odt::links::action)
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
        out.moved_from = object
            .moved
            .and_then(|m| moved_from(self.stories.document, &m));
        out.pin = pin_of(self.stories.document, object.anchor);
        // The comments on the object (W149).
        out.annotations = crate::odt::comments::object_annotations(self.stories.document, object);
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
            || !self.stories.document.is_presentation() && self.stories.document.sheets().is_none()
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
///
/// Gives back what writes the texts, with the styles of the objects.
pub(in crate::odt) fn export_objects<'a>(
    stories: Stories<'a>,
    out: &mut odf::TextDocument,
) -> Stories<'a> {
    let mut written = Exporter::new(stories);
    let exporter = &mut written;
    let document = exporter.stories.document;
    crate::odt::tables::export_table_styles(document, out);
    // The object styles, among the named styles, with the kind of object
    // each is for and the default of each kind (MOD-04, MOD-07).
    let object_styles = document.object_styles();
    for style in object_styles.iter() {
        let name = exporter.stories.names[&style.id].clone();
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
                .and_then(|id| exporter.stories.names.get(&id).cloned());
            let direction = text.paragraph.direction;
            properties.paragraph = paragraph_properties(
                &text.paragraph,
                direction.is_some_and(desk_model::Direction::is_rtl),
            );
            properties.text = text_properties(
                &text.character,
                &desk_model::CharFormat::default(),
                &mut exporter.stories.fills,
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
            crate::odt::sheets::export_object(exporter, out, object, sheet, z, drawn);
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
            match crate::odt::slides::on_slide(out, page, drawn) {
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
    for (place, style) in exporter.stories.document.chart_styles().iter().enumerate() {
        for (at, picture) in style.look.pictures().enumerate() {
            let href = exporter.picture(picture);
            let name = chart_picture(&style_folder(place), at);
            exporter.fill_images.push(odf::FillImage { name, href });
        }
    }
    out.data_styles = std::mem::take(&mut exporter.data_styles);
    out.validations = std::mem::take(&mut exporter.validations.1);
    written.finish(out)
}

/// The page templates of a page layout document, with the pages from 1
/// that come from each (W095, odf-extensions.md). The objects of a
/// template are on page 1, each with the `xml:id` that the objects
/// copied from it name.
fn export_page_templates(exporter: &mut Exporter<'_>, out: &mut odf::TextDocument) {
    let document = exporter.stories.document;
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
            .map(|fill| exporter.stories.fills.page_fill(fill));
        out.page_templates.push(odf::PageTemplate {
            name: template.name.to_string(),
            pages,
            objects,
            background,
            guides: template
                .guides
                .iter()
                .map(crate::odt::export::fixed_guide)
                .collect(),
        });
    }
}

/// Writes the objects of the masters of the sections in their master
/// pages, with their styles among the automatic styles of `styles.xml`
/// (INT-05). `masters` names the master page of each section that has
/// one; the objects of another go on the first.
pub(in crate::odt) fn export_master_objects<'a>(
    stories: Stories<'a>,
    masters: &HashMap<NodeId, String>,
    out: &mut odf::TextDocument,
) -> Stories<'a> {
    let document = stories.document;
    let mut exporter = Exporter {
        gradients: Gradients::new("Gradient_", std::mem::take(&mut out.gradients)),
        markers: std::mem::take(&mut out.markers),
        stroke_dashes: std::mem::take(&mut out.stroke_dashes),
        fill_images: std::mem::take(&mut out.fill_images),
        ..Exporter::new(stories)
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
    let copies = crate::odt::export::background_masters(document);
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
    out.master_data_styles = std::mem::take(&mut exporter.data_styles);
    exporter.finish(out)
}

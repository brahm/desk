// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: MPL-2.0

//! Drawing objects: frames with pictures or text boxes, shapes, lines and
//! groups (`draw:` elements), and the properties of their graphic styles.

use crate::ns::{
    DESK, DRAW, FO, LOEXT, OFFICE, PRESENTATION, SCRIPT, STYLE, SVG, TEXT, XLINK, XML,
};
use crate::text::{Columns, Paragraph};
use crate::units::{Color, Length, decimal, parse_percent};
use crate::xml::{Element, Writer};

/// The properties of a graphic style (`style:graphic-properties`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct GraphicProperties {
    /// `draw:fill`: `none`, `solid`, `gradient`, `hatch` or `bitmap`.
    pub fill: Option<String>,
    /// `draw:fill-color`.
    pub fill_color: Option<Color>,
    /// `draw:fill-gradient-name`: the gradient that fills it, when
    /// `draw:fill` is `gradient`.
    pub fill_gradient_name: Option<String>,
    /// `draw:fill-image-name`: the picture that fills it, when
    /// `draw:fill` is `bitmap`.
    pub fill_image_name: Option<String>,
    /// `style:repeat`: how the picture fills, `no-repeat`, `repeat` or
    /// `stretch`.
    pub repeat: Option<String>,
    /// `desk:fill-image-mode`: `scale-to-fill` or `scale-to-fit`, the
    /// ways of Pages to size a picture that ODF has no value for.
    pub fill_image_mode: Option<String>,
    /// `draw:fill-image-width`: how wide the picture is when it repeats,
    /// when it is given as a length.
    pub fill_image_width: Option<Length>,
    /// `draw:fill-image-height`.
    pub fill_image_height: Option<Length>,
    /// `fo:clip`: the part of a picture that shows, as
    /// `rect(top, right, bottom, left)` cut from its own size.
    pub clip: Option<String>,
    /// `draw:luminance`, in percent: how much lighter a picture is.
    pub luminance: Option<f64>,
    /// `draw:contrast`, in percent.
    pub contrast: Option<f64>,
    /// `draw:gamma`, in percent: 100 is no change.
    pub gamma: Option<f64>,
    /// `desk:mask`: where the whole picture lies from the top left corner
    /// of its frame, as `x y width height` in points.
    pub mask: Option<String>,
    /// `desk:mask-shape`: the shape of the mask, as `desk:shape` gives a
    /// shape, or `ellipse`, `rounded` with its radius in points, or
    /// `outline` with a path in ten-thousandths of the frame.
    pub mask_shape: Option<String>,
    /// `desk:image-adjust`: the changes of Adjust Image, as six numbers
    /// from -100 to 100: brightness, contrast, saturation, exposure,
    /// temperature and tint.
    pub image_adjust: Option<String>,
    /// `desk:image-sharpness`: the sharpness of Adjust Image, from -100 to
    /// 100 (W110).
    pub image_sharpness: Option<String>,
    /// `desk:image-levels`: the levels of Adjust Image, as the values from
    /// 0 to 255 that become black and white (W110).
    pub image_levels: Option<String>,
    /// `desk:image-tone`: the highlights, the shadows and the grain of
    /// Adjust Image, as three numbers from 0 to 100.
    pub image_tone: Option<String>,
    /// `desk:image-enhance`: the exposure and the saturation that Enhance of
    /// Adjust Image adds, as two numbers from -100 to 100.
    pub image_enhance: Option<String>,
    /// `desk:instant-alpha`: where Instant Alpha clicked a picture, in
    /// order, each as `x y tolerance` with `x` and `y` in ten-thousandths
    /// of its width and height, separated by commas.
    pub instant_alpha: Option<String>,
    /// `desk:alpha-kept`: the part of a picture that Instant Alpha keeps,
    /// as Pages saves it: polygons separated by semicolons, each as
    /// `x y` pairs in ten-thousandths of the picture, inside by the
    /// even-odd rule.
    pub alpha_kept: Option<String>,
    /// `draw:stroke`: `none`, `solid` or `dash`.
    pub stroke: Option<String>,
    /// `svg:stroke-color`.
    pub stroke_color: Option<Color>,
    /// `svg:stroke-width`.
    pub stroke_width: Option<Length>,
    /// `draw:stroke-dash`: the name of its [`StrokeDash`].
    pub stroke_dash: Option<String>,
    /// `desk:stroke-style`: the pattern of Desk of a dashed line, as
    /// `dashed`, or the name of an artistic line, as `chalk`
    /// (docs/odf-extensions.md).
    pub stroke_style: Option<String>,
    /// `draw:marker-start`: the marker at the start of a line.
    pub marker_start: Option<String>,
    /// `draw:marker-start-width`.
    pub marker_start_width: Option<Length>,
    /// `draw:marker-end`: the marker at the end of a line.
    pub marker_end: Option<String>,
    /// `draw:marker-end-width`.
    pub marker_end_width: Option<Length>,
    /// `draw:shadow`: `visible` or `hidden`.
    pub shadow: Option<String>,
    /// `draw:shadow-offset-x`.
    pub shadow_offset_x: Option<Length>,
    /// `draw:shadow-offset-y`.
    pub shadow_offset_y: Option<Length>,
    /// `draw:shadow-color`.
    pub shadow_color: Option<Color>,
    /// `draw:shadow-opacity`, in percent.
    pub shadow_opacity: Option<f64>,
    /// `desk:shadow-blur`, or `loext:shadow-blur` as LibreOffice writes
    /// it: the radius of the blur of the shadow.
    pub shadow_blur: Option<Length>,
    /// `desk:shadow-kind`: `contact` or `curved`, the shadows of Pages
    /// 15.4 other than the drop shadow (B-098).
    pub shadow_kind: Option<String>,
    /// `desk:shadow-perspective`: how far above the ground a contact
    /// shadow is seen from, in degrees.
    pub shadow_perspective: Option<f64>,
    /// `desk:shadow-curvature`: how far the foot of a curved shadow bends,
    /// in percent of the height of the object.
    pub shadow_curvature: Option<f64>,
    /// `draw:opacity`, in percent.
    pub opacity: Option<f64>,
    /// `desk:fill-tint`: the color laid over a picture that fills the
    /// object (OBJ-42).
    pub fill_tint: Option<Color>,
    /// `desk:fill-tint-opacity`, in percent.
    pub fill_tint_opacity: Option<f64>,
    /// `desk:reflection`: how opaque the reflection below the object is
    /// where it starts, in percent (OBJ-38).
    pub reflection: Option<f64>,
    /// `desk:object-style`, of a named graphic style: the kind of object
    /// that it is an object style of, `shape`, `line`, `text-box` or
    /// `image` (MOD-04).
    pub object_style: Option<String>,
    /// `desk:default-object-style`, of an object style: whether new
    /// objects of its kind take it.
    pub default_object_style: Option<bool>,
    /// `desk:text-box-paragraph-style`, of the default text box style: the
    /// paragraph style of the text of new text boxes (PXV-10).
    pub text_box_paragraph_style: Option<String>,
    /// `desk:picture-frame`: the picture frame of the library of Desk
    /// around the object, by its name.
    pub picture_frame: Option<String>,
    /// `desk:picture-frame-scale`: how thick the picture frame is, in
    /// percent.
    pub picture_frame_scale: Option<f64>,
    /// `desk:master-pages`: the pages of its section that an object of a
    /// master page shows on, `first` or `left`, when not all (EST-19).
    pub master_pages: Option<String>,
    /// `style:wrap`: `none`, `left`, `right`, `parallel`, `dynamic`,
    /// `run-through` or `biggest`.
    pub wrap: Option<String>,
    /// `style:wrap-contour`: whether the text goes around the outline of
    /// the object rather than its box.
    pub wrap_contour: Option<bool>,
    /// `style:run-through`: `foreground` or `background`.
    pub run_through: Option<String>,
    /// `fo:margin-left`, which Desk writes on every side: the room
    /// between the object and the text around it.
    pub margin: Option<Length>,
    /// `desk:wrap-threshold`: how opaque a pixel of a picture must be,
    /// in percent, for the text that wraps tightly to go around it.
    pub wrap_threshold: Option<f64>,
    /// `fo:padding`: the room between the frame and its text.
    pub padding: Option<Length>,
    /// `style:protect`, as `position size`.
    pub protect: Option<String>,
    /// `style:mirror`, as `horizontal vertical`.
    pub mirror: Option<String>,
    /// `style:horizontal-pos`, as `from-left`.
    pub horizontal_pos: Option<String>,
    /// `style:horizontal-rel`, as `page` or `paragraph`.
    pub horizontal_rel: Option<String>,
    /// `style:vertical-pos`, as `from-top`.
    pub vertical_pos: Option<String>,
    /// `style:vertical-rel`, as `page` or `paragraph`.
    pub vertical_rel: Option<String>,
    /// `draw:textarea-vertical-align`: `top`, `middle`, `bottom` or
    /// `justify`, where the text of a text box sits.
    pub textarea_vertical_align: Option<String>,
    /// `style:writing-mode`: the way of the lines of its text.
    pub writing_mode: Option<crate::WritingMode>,
    /// `draw:auto-grow-height`: whether the height follows the text.
    pub auto_grow_height: Option<bool>,
    /// `draw:auto-grow-width`: whether the width does, that of vertical text.
    pub auto_grow_width: Option<bool>,
    /// `style:columns`: the columns of its text.
    pub columns: Option<Columns>,
}

/// A gradient that graphic styles fill with (`draw:gradient`, in
/// `office:styles`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Gradient {
    /// `draw:name`.
    pub name: String,
    /// `draw:style`: `linear`, `axial`, `radial`, `ellipsoid`, `square`
    /// or `rectangular`.
    pub style: String,
    /// `draw:start-color`.
    pub start_color: Option<Color>,
    /// `draw:end-color`.
    pub end_color: Option<Color>,
    /// `desk:start-opacity`, in percent.
    pub start_opacity: Option<f64>,
    /// `desk:end-opacity`, in percent.
    pub end_opacity: Option<f64>,
    /// `draw:angle`, in degrees counterclockwise: at 0 the gradient goes
    /// from the top down.
    pub angle: f64,
    /// `draw:border`, in percent: how much of the way at each end has the
    /// color of that end.
    pub border: Option<f64>,
    /// `draw:cx` and `draw:cy`, in percent of the width and the height:
    /// the center of a radial gradient.
    pub center: Option<(f64, f64)>,
    /// `desk:gradient-stop` children: the colors of an advanced gradient
    /// of Desk, between the start color and the end color (OBJ-41).
    pub stops: Vec<GradientStop>,
}

/// A color of an advanced gradient of Desk (`desk:gradient-stop`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct GradientStop {
    /// `svg:offset`: where it is, from 0 to 1.
    pub offset: f64,
    /// `desk:color`.
    pub color: Option<Color>,
    /// `desk:opacity`, in percent.
    pub opacity: Option<f64>,
    /// `desk:blend`: where it is half blended into the next color, from 0
    /// to 1 of the way to it.
    pub blend: Option<f64>,
}

/// A picture that graphic styles fill with (`draw:fill-image`, in
/// `office:styles`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FillImage {
    /// `draw:name`.
    pub name: String,
    /// `xlink:href`: the path of the picture in the package.
    pub href: String,
}

pub(crate) fn fill_image(e: &Element) -> Option<FillImage> {
    if !e.name.is(DRAW, "fill-image") {
        return None;
    }
    Some(FillImage {
        name: e.attr(DRAW, "name")?.to_owned(),
        href: e.attr(XLINK, "href")?.to_owned(),
    })
}

/// The size of a picture that repeats, on a graphic style or on a page.
pub(crate) fn write_fill_image_size(w: &mut Writer, width: Option<Length>, height: Option<Length>) {
    for (name, side) in [
        ("draw:fill-image-width", width),
        ("draw:fill-image-height", height),
    ] {
        if let Some(side) = side {
            w.attr(name, &side.to_string());
        }
    }
}

pub(crate) fn write_fill_image(w: &mut Writer, image: &FillImage) {
    w.start("draw:fill-image")
        .attr("draw:name", &image.name)
        .attr("xlink:href", &image.href)
        .attr("xlink:type", "simple")
        .attr("xlink:show", "embed")
        .attr("xlink:actuate", "onLoad")
        .end();
}

/// A shape drawn at an end of a line (`draw:marker`, in
/// `office:styles`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Marker {
    /// `draw:name`.
    pub name: String,
    /// `svg:viewBox`.
    pub view_box: String,
    /// `svg:d`: the path, which points at the end of the line from the
    /// top of the box.
    pub d: String,
}

/// How long a dash or the gap after it is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum DashLength {
    /// So many times the width of the line, from a percentage.
    Widths(f64),
    /// The same for a line of any width.
    Length(Length),
}

/// How a dashed line goes (`draw:stroke-dash`, in `office:styles`). Of
/// one with two kinds of dashes, only the first is read.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct StrokeDash {
    /// `draw:name`.
    pub name: String,
    /// `draw:style`: whether it is `round`, with round ends.
    pub round: bool,
    /// `draw:dots1-length`: how long a dash is; none for a dot.
    pub length: Option<DashLength>,
    /// `draw:distance`: how long a gap is.
    pub distance: Option<DashLength>,
}

/// An angle of ODF: a number of tenths of a degree, or a number with a
/// unit, `deg`, `grad` or `rad`; in degrees.
pub(crate) fn parse_angle(value: &str) -> Option<f64> {
    let value = value.trim();
    let (number, factor) = if let Some(n) = value.strip_suffix("deg") {
        (n, 1.0)
    } else if let Some(n) = value.strip_suffix("grad") {
        (n, 0.9)
    } else if let Some(n) = value.strip_suffix("rad") {
        (n, 180.0 / std::f64::consts::PI)
    } else {
        (value, 0.1)
    };
    let angle = number.trim().parse::<f64>().ok()? * factor;
    angle.is_finite().then_some(angle)
}

pub(crate) fn gradient(e: &Element) -> Option<Gradient> {
    if !e.name.is(DRAW, "gradient") {
        return None;
    }
    Some(Gradient {
        name: e.attr(DRAW, "name")?.to_owned(),
        style: e.attr(DRAW, "style").unwrap_or("linear").to_owned(),
        start_color: e.attr(DRAW, "start-color").and_then(Color::parse),
        end_color: e.attr(DRAW, "end-color").and_then(Color::parse),
        start_opacity: e.attr(DESK, "start-opacity").and_then(parse_percent),
        end_opacity: e.attr(DESK, "end-opacity").and_then(parse_percent),
        angle: e.attr(DRAW, "angle").and_then(parse_angle).unwrap_or(0.0),
        border: e.attr(DRAW, "border").and_then(parse_percent),
        center: e
            .attr(DRAW, "cx")
            .and_then(parse_percent)
            .zip(e.attr(DRAW, "cy").and_then(parse_percent)),
        stops: e
            .children_named(DESK, "gradient-stop")
            .filter_map(|stop| {
                let offset: f64 = stop.attr(SVG, "offset")?.trim().parse().ok()?;
                let number = |name| {
                    stop.attr(DESK, name)
                        .and_then(|v| v.trim().parse::<f64>().ok())
                        .filter(|v| v.is_finite())
                };
                offset.is_finite().then(|| GradientStop {
                    offset: offset.clamp(0.0, 1.0),
                    color: stop.attr(DESK, "color").and_then(Color::parse),
                    opacity: stop.attr(DESK, "opacity").and_then(parse_percent),
                    blend: number("blend"),
                })
            })
            .collect(),
    })
}

pub(crate) fn marker(e: &Element) -> Option<Marker> {
    if !e.name.is(DRAW, "marker") {
        return None;
    }
    Some(Marker {
        name: e.attr(DRAW, "name")?.to_owned(),
        view_box: e.attr(SVG, "viewBox").unwrap_or_default().to_owned(),
        d: e.attr(SVG, "d").unwrap_or_default().to_owned(),
    })
}

pub(crate) fn stroke_dash(e: &Element) -> Option<StrokeDash> {
    if !e.name.is(DRAW, "stroke-dash") {
        return None;
    }
    let long = |name| {
        let value = e.attr(DRAW, name)?;
        parse_percent(value)
            .map(|percent| DashLength::Widths(percent / 100.0))
            .or_else(|| Length::parse(value).map(DashLength::Length))
    };
    Some(StrokeDash {
        name: e.attr(DRAW, "name")?.to_owned(),
        round: e.attr(DRAW, "style") == Some("round"),
        length: long("dots1-length"),
        distance: long("distance"),
    })
}

pub(crate) fn write_stroke_dash(w: &mut Writer, dash: &StrokeDash) {
    let long = |length: DashLength| match length {
        DashLength::Widths(widths) => format!("{}%", decimal(widths * 100.0)),
        DashLength::Length(length) => length.to_string(),
    };
    w.start("draw:stroke-dash")
        .attr("draw:name", &dash.name)
        .attr("draw:style", if dash.round { "round" } else { "rect" })
        .attr("draw:dots1", "1");
    if let Some(length) = dash.length {
        w.attr("draw:dots1-length", &long(length));
    }
    if let Some(distance) = dash.distance {
        w.attr("draw:distance", &long(distance));
    }
    w.end();
}

pub(crate) fn write_gradient(w: &mut Writer, g: &Gradient) {
    w.start("draw:gradient")
        .attr("draw:name", &g.name)
        .attr("draw:style", &g.style);
    if let Some(color) = g.start_color {
        w.attr("draw:start-color", &color.to_string());
    }
    if let Some(color) = g.end_color {
        w.attr("draw:end-color", &color.to_string());
    }
    let opacities = [
        ("desk:start-opacity", g.start_opacity),
        ("desk:end-opacity", g.end_opacity),
    ];
    for (name, opacity) in opacities {
        if let Some(opacity) = opacity {
            w.attr(name, &format!("{}%", decimal(opacity)));
        }
    }
    // In tenths of a degree, as ODF 1.2 counts them.
    w.attr(
        "draw:angle",
        &((g.angle * 10.0).round() as i64)
            .rem_euclid(3600)
            .to_string(),
    );
    if let Some(border) = g.border {
        w.attr("draw:border", &format!("{}%", decimal(border)));
    }
    if let Some((cx, cy)) = g.center {
        w.attr("draw:cx", &format!("{}%", decimal(cx)))
            .attr("draw:cy", &format!("{}%", decimal(cy)));
    }
    for stop in &g.stops {
        w.start("desk:gradient-stop")
            .attr("svg:offset", &decimal(stop.offset));
        if let Some(color) = stop.color {
            w.attr("desk:color", &color.to_string());
        }
        if let Some(opacity) = stop.opacity {
            w.attr("desk:opacity", &format!("{}%", decimal(opacity)));
        }
        if let Some(blend) = stop.blend {
            w.attr("desk:blend", &decimal(blend));
        }
        w.end();
    }
    w.end();
}

pub(crate) fn write_marker(w: &mut Writer, m: &Marker) {
    w.start("draw:marker")
        .attr("draw:name", &m.name)
        .attr("svg:viewBox", &m.view_box)
        .attr("svg:d", &m.d)
        .end();
}

/// A drawing object.
#[derive(Clone, Debug, PartialEq)]
pub struct DrawObject {
    /// What it is.
    pub kind: DrawKind,
    /// `draw:style-name`: its graphic style.
    pub style: Option<String>,
    /// `draw:name`.
    pub name: Option<String>,
    /// `xml:id`, or `draw:id` as older files have it, which connectors
    /// name the shapes they join by.
    pub id: Option<String>,
    /// `text:anchor-type`: `page`, `paragraph`, `char` or `as-char`.
    pub anchor: Option<String>,
    /// `text:anchor-page-number`, from 1, of an object anchored to a page.
    pub anchor_page: Option<u32>,
    /// `svg:x`.
    pub x: Option<Length>,
    /// `svg:y`.
    pub y: Option<Length>,
    /// `svg:width`.
    pub width: Option<Length>,
    /// `svg:height`.
    pub height: Option<Length>,
    /// `draw:transform`, as written.
    pub transform: Option<String>,
    /// `draw:z-index`.
    pub z_index: Option<u32>,
    /// The paragraphs of the text inside a shape, as `text:p` and
    /// `text:h` children of a `draw:rect`, `draw:ellipse`,
    /// `draw:polygon` or `draw:custom-shape`.
    pub text: Vec<Paragraph>,
    /// The `draw:contour-polygon` of a frame: the points of the outline
    /// that text wraps around, in ten-thousandths of the frame.
    pub contour: Option<Vec<(i32, i32)>>,
    /// The other parts of the outline, for a picture whose opaque parts
    /// are apart: then the outline is written as the subpaths of a
    /// `draw:contour-path`, the first of them `contour` (B-047).
    pub contour_parts: Vec<Vec<(i32, i32)>>,
    /// `desk:origin`: what the copies of one object share, which Magic
    /// Move of Desk Slides matches (IOP-33).
    pub origin: Option<String>,
    /// `desk:moved-from`: where a floating object was before a tracked
    /// change moved or resized it, as Desk writes it (W148, REV-01,
    /// odf-extensions.md).
    pub moved_from: Option<String>,
    /// `desk:pin`: where in its paragraph an object that moves with the
    /// text is pinned, as Desk writes it (B-313, odf-extensions.md).
    pub pin: Option<String>,
    /// The `desk:annotation`s in it: the comments on the object itself,
    /// each with its replies after it (W149, odf-extensions.md).
    pub annotations: Vec<crate::Annotation>,
    /// `xlink:href` of the `draw:a` around the object: where a click on
    /// it goes (W102).
    pub link: Option<String>,
    /// `presentation:action` of the `presentation:event-listener` of a
    /// click on the object, as `next-page`, or `show` for the slide that
    /// `link` names (S202).
    pub action: Option<String>,
    /// `desk:keep-proportions`: Constrain Proportions, when it is not what
    /// the kind of the object starts with (odf-extensions.md).
    pub keep_proportions: Option<bool>,
    /// `desk:placeholder`: `text` or `media` for a placeholder of a page
    /// template (W095, odf-extensions.md).
    pub placeholder: Option<String>,
    /// `desk:placeholder-tag`: the tag of a placeholder (W095).
    pub placeholder_tag: Option<String>,
    /// `desk:placeholder-filled`: that the text of a placeholder was typed
    /// over (INT-04).
    pub placeholder_filled: bool,
    /// `desk:template-object`: the `xml:id` of the object of the page
    /// template that this object of a page copies (W095).
    pub template_object: Option<String>,
    /// `desk:drawing` of a `draw:g` that is a drawing of Pages 15.4: the
    /// tool of each of its paths, in order, separated by spaces (W117,
    /// odf-extensions.md).
    pub drawing: Option<String>,
    /// `desk:animation-duration` of a drawing: how long it is animated
    /// over, in seconds (W117).
    pub animation_duration: Option<String>,
    /// `desk:animation-repeat` of a drawing: whether its animation starts
    /// again when it ends (W117).
    pub animation_repeat: bool,
    /// `desk:turn` of a `draw:g`: how far the group was turned, in
    /// degrees, and the ways that it was flipped (odf-extensions.md).
    pub turn: Option<String>,
    /// `desk:captions` of a frame that Desk writes around an object with
    /// a title or a caption: the parts of its text in order, `title=N`,
    /// `object` and `caption=N`, each with its number of paragraphs (W122,
    /// odf-extensions.md).
    pub captions: Option<String>,
    /// Whether a frame is as high as its text, and `height` at the least.
    pub grows: bool,
    /// Whether it does not show, as `drawooo:display` says; only written.
    pub hidden: bool,
}

/// The `svg:viewBox` side that Desk writes a `draw:contour-polygon` in.
pub const CONTOUR_SCALE: i32 = 10_000;

/// Every number read is finite, so equality is reflexive.
impl Eq for DrawObject {}

impl DrawObject {
    /// An object of a kind with nothing else set.
    pub fn new(kind: DrawKind) -> Self {
        Self {
            kind,
            style: None,
            name: None,
            id: None,
            anchor: None,
            anchor_page: None,
            x: None,
            y: None,
            width: None,
            height: None,
            transform: None,
            z_index: None,
            text: Vec::new(),
            contour: None,
            contour_parts: Vec::new(),
            origin: None,
            moved_from: None,
            pin: None,
            annotations: Vec::new(),
            link: None,
            action: None,
            placeholder: None,
            placeholder_tag: None,
            placeholder_filled: false,
            template_object: None,
            keep_proportions: None,
            drawing: None,
            animation_duration: None,
            animation_repeat: false,
            turn: None,
            captions: None,
            grows: false,
            hidden: false,
        }
    }

    /// Whether it is a shape that holds text of its own.
    pub fn holds_text(&self) -> bool {
        matches!(
            self.kind,
            DrawKind::Rect { .. }
                | DrawKind::Ellipse
                | DrawKind::Polygon { .. }
                | DrawKind::CustomShape { .. }
        )
    }

    /// Adds the lists that its text is in, and that of the objects of a
    /// group.
    pub(crate) fn list_members<'a>(&'a self, found: &mut Vec<&'a crate::text::ListMember>) {
        let inside: Vec<&Paragraph> = match &self.kind {
            DrawKind::TextBox { paragraphs, .. } => paragraphs.iter().collect(),
            DrawKind::Gallery { images, .. } => images.iter().flat_map(|i| &i.caption).collect(),
            DrawKind::Table(table) => {
                let cells = table.rows.iter().flat_map(|r| &r.cells);
                cells.flat_map(|c| &c.paragraphs).collect()
            }
            DrawKind::Group(objects) => {
                for object in objects {
                    object.list_members(found);
                }
                Vec::new()
            }
            _ => Vec::new(),
        };
        for paragraph in inside.into_iter().chain(&self.text) {
            paragraph.list_members(found);
        }
    }

    /// The embedded objects of the package, as charts, that it and the
    /// objects of a group link to.
    pub(crate) fn embedded(&self) -> Vec<&str> {
        match &self.kind {
            DrawKind::Object { href, .. } => vec![href.as_str()],
            DrawKind::Group(objects) => objects.iter().flat_map(Self::embedded).collect(),
            DrawKind::TextBox { paragraphs, .. } => paragraphs
                .iter()
                .flat_map(Paragraph::objects)
                .flat_map(Self::embedded)
                .collect(),
            DrawKind::Table(table) => table.objects().flat_map(Self::embedded).collect(),
            _ => Vec::new(),
        }
    }

    /// The pictures of the package that it, the objects of a group and
    /// those in its text or its cells link to.
    pub fn hrefs(&self) -> Vec<&str> {
        match &self.kind {
            DrawKind::Image { href, fallback, .. } => std::iter::once(href.as_str())
                .chain(fallback.as_deref())
                .collect(),
            DrawKind::Gallery { poster, images, .. } => poster
                .iter()
                .map(String::as_str)
                .chain(images.iter().map(|i| i.href.as_str()))
                .chain(
                    images
                        .iter()
                        .flat_map(|i| &i.caption)
                        .flat_map(Paragraph::objects)
                        .flat_map(Self::hrefs),
                )
                .collect(),
            DrawKind::Media { href, poster, .. } => std::iter::once(href.as_str())
                .chain(poster.as_deref())
                .collect(),
            DrawKind::Group(objects) => objects.iter().flat_map(Self::hrefs).collect(),
            DrawKind::Object { href, .. } => vec![href.as_str()],
            DrawKind::Table(table) => table.objects().flat_map(Self::hrefs).collect(),
            _ if !self.text.is_empty() => self
                .text
                .iter()
                .flat_map(Paragraph::objects)
                .flat_map(Self::hrefs)
                .collect(),
            DrawKind::TextBox { paragraphs, .. } => paragraphs
                .iter()
                .flat_map(Paragraph::objects)
                .flat_map(Self::hrefs)
                .collect(),
            _ => Vec::new(),
        }
    }
}

/// A `desk:gallery-image`: a picture of an image gallery (W111).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct GalleryImage {
    /// `xlink:href`: the path of the picture in the package.
    pub href: String,
    /// `desk:description`: its description.
    pub description: String,
    /// `desk:file-name`: the name of the file it came from.
    pub file_name: Option<String>,
    /// The `text:p` children: its own caption.
    pub caption: Vec<Paragraph>,
    /// `desk:image-scale`, in percent of the size that shows it whole.
    pub scale: Option<f64>,
    /// `desk:image-x`: how far its middle is to the right of that of the
    /// frame, in percent of the width of the frame.
    pub x: Option<f64>,
    /// `desk:image-y`: how far down it is, in percent of the height.
    pub y: Option<f64>,
}

/// The most pictures of a gallery that are read, against hostile files.
pub const MAX_GALLERY_IMAGES: usize = 1000;

/// What a drawing object is.
#[derive(Clone, Debug, PartialEq)]
pub enum DrawKind {
    /// `draw:rect`.
    Rect {
        /// `draw:corner-radius`.
        corner_radius: Option<Length>,
    },
    /// `draw:ellipse` or `draw:circle`.
    Ellipse,
    /// `draw:line`, from one end to the other.
    Line {
        /// `svg:x1`.
        x1: Length,
        /// `svg:y1`.
        y1: Length,
        /// `svg:x2`.
        x2: Length,
        /// `svg:y2`.
        y2: Length,
    },
    /// `draw:polygon`: its points (`svg:points`) in the units of its
    /// `svg:viewBox`, as left, top, width and height.
    Polygon {
        /// The points.
        points: Vec<(f64, f64)>,
        /// The view box.
        view_box: Option<(f64, f64, f64, f64)>,
    },
    /// `draw:custom-shape`, by the `draw:type` of its geometry, as
    /// `rectangle` or `isosceles-triangle`.
    CustomShape {
        /// The type.
        shape: String,
        /// `svg:viewBox` of the geometry: the units of its path, as left,
        /// top, width and height.
        view_box: Option<(f64, f64, f64, f64)>,
        /// `draw:enhanced-path`: the outline, in the units of the view
        /// box, in the commands of ODF (`M`, `L`, `C`, `Z`, `N`).
        path: Option<String>,
        /// `desk:shape`: the kind and settings of a shape of Desk, which
        /// the path draws for other programs.
        desk_shape: Option<String>,
    },
    /// `draw:connector`, a line that joins two shapes, from one end to
    /// the other.
    Connector {
        /// `svg:x1`.
        x1: Length,
        /// `svg:y1`.
        y1: Length,
        /// `svg:x2`.
        x2: Length,
        /// `svg:y2`.
        y2: Length,
        /// `draw:start-shape`: the id of the shape it starts at.
        start_shape: Option<String>,
        /// `draw:end-shape`: the id of the shape it ends at.
        end_shape: Option<String>,
        /// `draw:type`: `standard`, `lines`, `line` or `curve`.
        line_type: Option<String>,
        /// `desk:bend`: how far its middle is pulled aside, to the left of
        /// the way from start to end, as Desk bends it.
        bend: Option<Length>,
        /// `desk:slide`: how far its middle is moved along the way, as Desk
        /// moves it.
        slide: Option<Length>,
        /// `desk:start-offset` and `desk:end-offset`: how far from the
        /// shapes it joins it starts and ends.
        offsets: [Option<Length>; 2],
        /// `svg:viewBox`: the units of its path, as left, top, width and
        /// height.
        view_box: Option<(f64, f64, f64, f64)>,
        /// `svg:d`: the way it goes, in the units of the view box.
        path: Option<String>,
    },
    /// `draw:frame` with a `draw:image`.
    Image {
        /// `xlink:href`: the path of the picture in the package.
        href: String,
        /// The `xlink:href` of a second `draw:image` of the frame: a
        /// picture in a format that more programs read, which stands for
        /// the first in those that cannot read it, as for an SVG or HEIC
        /// one (W108).
        fallback: Option<String>,
        /// The `svg:desc` of the frame: what the picture shows, for those
        /// who cannot see it (W163).
        description: Option<String>,
        /// `desk:file-name`: the name of the file it came from.
        file_name: Option<String>,
    },
    /// `draw:frame` with a `desk:gallery`: several pictures shown one at a
    /// time, with a `draw:image` of the one shown for other programs
    /// (W111).
    Gallery {
        /// The `xlink:href` of the `draw:image`: the picture shown, in a
        /// format that other programs read.
        poster: Option<String>,
        /// `desk:shown`: the index of the picture shown.
        shown: usize,
        /// `desk:each-caption`: whether each picture has its own caption.
        each_caption: bool,
        /// The `desk:gallery-image` children.
        images: Vec<GalleryImage>,
    },
    /// `draw:frame` with a `draw:plugin` that plays a movie or a sound,
    /// and the `draw:image` that stands for it.
    Media {
        /// `xlink:href` of the plugin: the path of the file in the
        /// package.
        href: String,
        /// `draw:mime-type`.
        mime_type: Option<String>,
        /// The `draw:param` children, by `draw:name` and `draw:value`, as
        /// `Loop` and `VolumeDB`.
        params: Vec<(String, String)>,
        /// `xlink:href` of the image: the poster frame.
        poster: Option<String>,
        /// `desk:media-start`, `desk:media-stop`, `desk:poster-time` and
        /// `desk:repeat`: where it starts and stops and the poster frame
        /// was taken, in seconds, and how it repeats, as Desk plays it.
        start: Option<String>,
        /// See `start`.
        stop: Option<String>,
        /// See `start`.
        poster_time: Option<String>,
        /// See `start`.
        repeat: Option<String>,
        /// `desk:duration`: how long it lasts, in seconds, as Desk found.
        duration: Option<String>,
        /// The `svg:desc` of the frame: what it shows or says, for those
        /// who cannot see or hear it (W118).
        description: Option<String>,
        /// `desk:file-name`: the name of the file it came from.
        file_name: Option<String>,
    },
    /// `draw:frame` with a `draw:text-box`.
    TextBox {
        /// The text.
        paragraphs: Vec<Paragraph>,
        /// `draw:chain-next-name`: the `draw:name` of the frame that the
        /// text goes on in.
        chain_next: Option<String>,
        /// `desk:thread`: whether the box is in a thread of Pages, which
        /// a box alone in one needs.
        thread: bool,
    },
    /// `draw:g`.
    Group(Vec<DrawObject>),
    /// `draw:frame` with a `table:table` in its `draw:text-box`, as Desk
    /// writes a table that floats; or a `table:table` in the text, which
    /// is read as a table in a paragraph of its own.
    Table(crate::table::Table),
    /// `draw:frame` with a `draw:object`: an object of its own in the
    /// package, as a chart.
    Object {
        /// `xlink:href`: the folder of the object in the package, as
        /// `./Object 1`.
        href: String,
        /// `desk:chart`: all that Desk keeps of a chart, which the object
        /// shows to other programs.
        desk: Option<String>,
        /// `desk:latex`: the LaTeX that an equation was written in, whose
        /// MathML the object holds (W104).
        latex: Option<String>,
    },
}

pub(crate) fn graphic_properties(e: &Element) -> GraphicProperties {
    let text = |ns, name| e.attr(ns, name).map(str::to_owned);
    let length = |ns, name| e.attr(ns, name).and_then(Length::parse);
    GraphicProperties {
        fill: text(DRAW, "fill"),
        fill_color: e.attr(DRAW, "fill-color").and_then(Color::parse),
        fill_gradient_name: text(DRAW, "fill-gradient-name"),
        fill_image_name: text(DRAW, "fill-image-name"),
        repeat: text(STYLE, "repeat"),
        fill_image_mode: text(DESK, "fill-image-mode"),
        fill_image_width: length(DRAW, "fill-image-width"),
        fill_image_height: length(DRAW, "fill-image-height"),
        clip: text(FO, "clip"),
        luminance: e.attr(DRAW, "luminance").and_then(parse_percent),
        contrast: e.attr(DRAW, "contrast").and_then(parse_percent),
        gamma: e.attr(DRAW, "gamma").and_then(parse_percent),
        mask: text(DESK, "mask"),
        mask_shape: text(DESK, "mask-shape"),
        image_adjust: text(DESK, "image-adjust"),
        image_sharpness: text(DESK, "image-sharpness"),
        image_levels: text(DESK, "image-levels"),
        image_tone: text(DESK, "image-tone"),
        image_enhance: text(DESK, "image-enhance"),
        instant_alpha: text(DESK, "instant-alpha"),
        alpha_kept: text(DESK, "alpha-kept"),
        stroke: text(DRAW, "stroke"),
        stroke_color: e.attr(SVG, "stroke-color").and_then(Color::parse),
        stroke_width: length(SVG, "stroke-width"),
        stroke_dash: text(DRAW, "stroke-dash"),
        stroke_style: text(DESK, "stroke-style"),
        marker_start: text(DRAW, "marker-start"),
        marker_start_width: length(DRAW, "marker-start-width"),
        marker_end: text(DRAW, "marker-end"),
        marker_end_width: length(DRAW, "marker-end-width"),
        shadow: text(DRAW, "shadow"),
        shadow_offset_x: length(DRAW, "shadow-offset-x"),
        shadow_offset_y: length(DRAW, "shadow-offset-y"),
        shadow_color: e.attr(DRAW, "shadow-color").and_then(Color::parse),
        shadow_opacity: e.attr(DRAW, "shadow-opacity").and_then(parse_percent),
        shadow_blur: length(DESK, "shadow-blur").or_else(|| length(LOEXT, "shadow-blur")),
        shadow_kind: text(DESK, "shadow-kind"),
        shadow_perspective: e
            .attr(DESK, "shadow-perspective")
            .and_then(|v| v.trim().trim_end_matches("deg").parse().ok())
            .filter(|v: &f64| v.is_finite()),
        shadow_curvature: e.attr(DESK, "shadow-curvature").and_then(parse_percent),
        opacity: e.attr(DRAW, "opacity").and_then(parse_percent),
        reflection: e.attr(DESK, "reflection").and_then(parse_percent),
        picture_frame: text(DESK, "picture-frame"),
        object_style: text(DESK, "object-style"),
        default_object_style: e.attr(DESK, "default-object-style").map(|v| v == "true"),
        text_box_paragraph_style: text(DESK, "text-box-paragraph-style"),
        master_pages: text(DESK, "master-pages"),
        picture_frame_scale: e.attr(DESK, "picture-frame-scale").and_then(parse_percent),
        fill_tint: e.attr(DESK, "fill-tint").and_then(Color::parse),
        fill_tint_opacity: e.attr(DESK, "fill-tint-opacity").and_then(parse_percent),
        wrap: text(STYLE, "wrap"),
        wrap_contour: text(STYLE, "wrap-contour").map(|v| v == "true"),
        run_through: text(STYLE, "run-through"),
        margin: length(FO, "margin-left").or_else(|| length(FO, "margin")),
        wrap_threshold: e.attr(DESK, "wrap-threshold").and_then(parse_percent),
        padding: length(FO, "padding").or_else(|| length(FO, "padding-left")),
        protect: text(STYLE, "protect"),
        mirror: text(STYLE, "mirror"),
        horizontal_pos: text(STYLE, "horizontal-pos"),
        horizontal_rel: text(STYLE, "horizontal-rel"),
        vertical_pos: text(STYLE, "vertical-pos"),
        vertical_rel: text(STYLE, "vertical-rel"),
        textarea_vertical_align: text(DRAW, "textarea-vertical-align"),
        writing_mode: (e.attr(STYLE, "writing-mode")).and_then(crate::WritingMode::parse),
        auto_grow_height: text(DRAW, "auto-grow-height").map(|v| v == "true"),
        auto_grow_width: text(DRAW, "auto-grow-width").map(|v| v == "true"),
        // One column of its own hides the columns of the style before it.
        columns: e
            .child(STYLE, "columns")
            .map(|c| crate::read::columns(c).unwrap_or_default()),
    }
}

pub(crate) fn write_graphic_properties(w: &mut Writer, g: &GraphicProperties) {
    if g == &GraphicProperties::default() {
        return;
    }
    w.start("style:graphic-properties");
    w.attr_opt("draw:fill", g.fill.as_deref());
    if let Some(color) = g.fill_color {
        w.attr("draw:fill-color", &color.to_string());
    }
    w.attr_opt("draw:fill-gradient-name", g.fill_gradient_name.as_deref());
    w.attr_opt("draw:fill-image-name", g.fill_image_name.as_deref());
    w.attr_opt("style:repeat", g.repeat.as_deref());
    w.attr_opt("desk:fill-image-mode", g.fill_image_mode.as_deref());
    write_fill_image_size(w, g.fill_image_width, g.fill_image_height);
    w.attr_opt("fo:clip", g.clip.as_deref());
    for (name, value) in [
        ("draw:luminance", g.luminance),
        ("draw:contrast", g.contrast),
        ("draw:gamma", g.gamma),
    ] {
        if let Some(value) = value {
            w.attr(name, &format!("{}%", decimal(value)));
        }
    }
    w.attr_opt("desk:mask", g.mask.as_deref());
    w.attr_opt("desk:mask-shape", g.mask_shape.as_deref());
    w.attr_opt("desk:image-adjust", g.image_adjust.as_deref());
    w.attr_opt("desk:image-sharpness", g.image_sharpness.as_deref());
    w.attr_opt("desk:image-levels", g.image_levels.as_deref());
    w.attr_opt("desk:image-tone", g.image_tone.as_deref());
    w.attr_opt("desk:image-enhance", g.image_enhance.as_deref());
    w.attr_opt("desk:instant-alpha", g.instant_alpha.as_deref());
    w.attr_opt("desk:alpha-kept", g.alpha_kept.as_deref());
    w.attr_opt("draw:stroke", g.stroke.as_deref());
    if let Some(color) = g.stroke_color {
        w.attr("svg:stroke-color", &color.to_string());
    }
    if let Some(width) = g.stroke_width {
        w.attr("svg:stroke-width", &width.to_string());
    }
    w.attr_opt("draw:stroke-dash", g.stroke_dash.as_deref());
    w.attr_opt("desk:stroke-style", g.stroke_style.as_deref());
    for (name, marker, width) in [
        ("start", &g.marker_start, g.marker_start_width),
        ("end", &g.marker_end, g.marker_end_width),
    ] {
        if let Some(marker) = marker {
            w.attr(&format!("draw:marker-{name}"), marker);
        }
        if let Some(width) = width {
            w.attr(&format!("draw:marker-{name}-width"), &width.to_string());
        }
    }
    w.attr_opt("draw:shadow", g.shadow.as_deref());
    for (name, length) in [
        ("draw:shadow-offset-x", g.shadow_offset_x),
        ("draw:shadow-offset-y", g.shadow_offset_y),
        ("desk:shadow-blur", g.shadow_blur),
    ] {
        if let Some(length) = length {
            w.attr(name, &length.to_string());
        }
    }
    w.attr_opt("desk:shadow-kind", g.shadow_kind.as_deref());
    if let Some(perspective) = g.shadow_perspective {
        w.attr(
            "desk:shadow-perspective",
            &format!("{}deg", decimal(perspective)),
        );
    }
    if let Some(curvature) = g.shadow_curvature {
        w.attr("desk:shadow-curvature", &format!("{}%", decimal(curvature)));
    }
    if let Some(color) = g.shadow_color {
        w.attr("draw:shadow-color", &color.to_string());
    }
    if let Some(opacity) = g.shadow_opacity {
        w.attr("draw:shadow-opacity", &format!("{}%", decimal(opacity)));
    }
    if let Some(tint) = g.fill_tint {
        w.attr("desk:fill-tint", &tint.to_string());
    }
    if let Some(opacity) = g.fill_tint_opacity {
        w.attr("desk:fill-tint-opacity", &format!("{}%", decimal(opacity)));
    }
    w.attr_opt("desk:picture-frame", g.picture_frame.as_deref());
    w.attr_opt("desk:master-pages", g.master_pages.as_deref());
    if let Some(scale) = g.picture_frame_scale {
        w.attr("desk:picture-frame-scale", &format!("{}%", decimal(scale)));
    }
    if let Some(reflection) = g.reflection {
        w.attr("desk:reflection", &format!("{}%", decimal(reflection)));
    }
    w.attr_opt("desk:object-style", g.object_style.as_deref());
    if let Some(default) = g.default_object_style {
        w.attr(
            "desk:default-object-style",
            if default { "true" } else { "false" },
        );
    }
    w.attr_opt(
        "desk:text-box-paragraph-style",
        g.text_box_paragraph_style.as_deref(),
    );
    if let Some(opacity) = g.opacity {
        w.attr("draw:opacity", &format!("{}%", decimal(opacity)));
    }
    w.attr_opt("style:wrap", g.wrap.as_deref());
    if let Some(contour) = g.wrap_contour {
        w.attr("style:wrap-contour", if contour { "true" } else { "false" });
    }
    w.attr_opt("style:run-through", g.run_through.as_deref());
    if let Some(threshold) = g.wrap_threshold {
        w.attr("desk:wrap-threshold", &format!("{}%", decimal(threshold)));
    }
    if let Some(margin) = g.margin {
        let margin = margin.to_string();
        for side in [
            "fo:margin-left",
            "fo:margin-right",
            "fo:margin-top",
            "fo:margin-bottom",
        ] {
            w.attr(side, &margin);
        }
    }
    if let Some(padding) = g.padding {
        w.attr("fo:padding", &padding.to_string());
    }
    w.attr_opt("style:protect", g.protect.as_deref());
    w.attr_opt("style:mirror", g.mirror.as_deref());
    w.attr_opt("style:horizontal-pos", g.horizontal_pos.as_deref());
    w.attr_opt("style:horizontal-rel", g.horizontal_rel.as_deref());
    w.attr_opt("style:vertical-pos", g.vertical_pos.as_deref());
    w.attr_opt("style:vertical-rel", g.vertical_rel.as_deref());
    w.attr_opt(
        "draw:textarea-vertical-align",
        g.textarea_vertical_align.as_deref(),
    );
    w.attr_opt("style:writing-mode", g.writing_mode.map(|mode| mode.name()));
    if let Some(grows) = g.auto_grow_width {
        w.attr("draw:auto-grow-width", if grows { "true" } else { "false" });
    }
    if let Some(grows) = g.auto_grow_height {
        w.attr(
            "draw:auto-grow-height",
            if grows { "true" } else { "false" },
        );
    }
    if let Some(columns) = g.columns.as_ref().filter(|c| c.count > 1) {
        crate::write::write_columns(w, columns);
    }
    w.end();
}

/// The numbers of a list such as `0 0 100 50` or `1,2 3,4`.
fn numbers(value: &str) -> Vec<f64> {
    value
        .split(|c: char| c.is_whitespace() || c == ',')
        .filter(|s| !s.is_empty())
        .filter_map(|s| s.parse().ok())
        .filter(|n: &f64| n.is_finite())
        .collect()
}

/// How many objects a group may hold, deep, against hostile files.
const MAX_DEPTH: usize = 16;

/// The longest name of a page template or tag of a placeholder that is
/// read, in characters, against hostile files (W095).
pub(crate) const MAX_NAME: usize = 256;

/// A drawing object, if the element is one Desk reads. `flow` reads
/// the paragraphs of a text box.
pub(crate) fn draw_object(
    e: &Element,
    flow: &dyn Fn(&Element) -> Vec<Paragraph>,
) -> Option<DrawObject> {
    draw_object_at(e, flow, 0)
}

fn draw_object_at(
    e: &Element,
    flow: &dyn Fn(&Element) -> Vec<Paragraph>,
    depth: usize,
) -> Option<DrawObject> {
    if e.name.ns != DRAW || depth > MAX_DEPTH {
        return None;
    }
    if e.name.local == "a" {
        // A linked object: the first object in the link (W102).
        let link = e.attr(XLINK, "href").map(str::to_owned);
        let mut object = e
            .elements()
            .find_map(|child| draw_object_at(child, flow, depth + 1))?;
        object.link = link.or(object.link);
        return Some(object);
    }
    let kind = match e.name.local.as_str() {
        "rect" => DrawKind::Rect {
            corner_radius: e.attr(DRAW, "corner-radius").and_then(Length::parse),
        },
        "ellipse" | "circle" => DrawKind::Ellipse,
        "line" => {
            let at = |name| {
                e.attr(SVG, name)
                    .and_then(Length::parse)
                    .unwrap_or_default()
            };
            DrawKind::Line {
                x1: at("x1"),
                y1: at("y1"),
                x2: at("x2"),
                y2: at("y2"),
            }
        }
        "connector" => {
            let at = |name| {
                e.attr(SVG, name)
                    .and_then(Length::parse)
                    .unwrap_or_default()
            };
            let text = |ns, name| e.attr(ns, name).map(str::to_owned);
            DrawKind::Connector {
                x1: at("x1"),
                y1: at("y1"),
                x2: at("x2"),
                y2: at("y2"),
                start_shape: text(DRAW, "start-shape"),
                end_shape: text(DRAW, "end-shape"),
                line_type: text(DRAW, "type"),
                bend: e.attr(DESK, "bend").and_then(Length::parse),
                slide: e.attr(DESK, "slide").and_then(Length::parse),
                offsets: ["start-offset", "end-offset"]
                    .map(|name| e.attr(DESK, name).and_then(Length::parse)),
                view_box: match numbers(e.attr(SVG, "viewBox").unwrap_or_default())[..] {
                    [x, y, w, h] => Some((x, y, w, h)),
                    _ => None,
                },
                path: text(SVG, "d"),
            }
        }
        "polygon" => {
            let flat = numbers(e.attr(DRAW, "points").unwrap_or_default());
            let view_box = match numbers(e.attr(SVG, "viewBox").unwrap_or_default())[..] {
                [x, y, w, h] => Some((x, y, w, h)),
                _ => None,
            };
            DrawKind::Polygon {
                points: flat
                    .as_chunks::<2>()
                    .0
                    .iter()
                    .map(|p| (p[0], p[1]))
                    .collect(),
                view_box,
            }
        }
        "custom-shape" => {
            let geometry = e.child(DRAW, "enhanced-geometry");
            let attr = |ns, name| geometry.and_then(|g| g.attr(ns, name));
            DrawKind::CustomShape {
                shape: attr(DRAW, "type").unwrap_or("rectangle").to_owned(),
                view_box: match numbers(attr(SVG, "viewBox").unwrap_or_default())[..] {
                    [x, y, w, h] => Some((x, y, w, h)),
                    _ => None,
                },
                path: attr(DRAW, "enhanced-path").map(str::to_owned),
                desk_shape: attr(DESK, "shape").map(str::to_owned),
            }
        }
        "frame" => {
            let holder = e.child(DRAW, "text-box").unwrap_or(e);
            let table = holder.child(crate::ns::TABLE, "table");
            if let Some(object) = e.child(DRAW, "object") {
                DrawKind::Object {
                    href: object.attr(XLINK, "href")?.to_owned(),
                    desk: object.attr(DESK, "chart").map(str::to_owned),
                    latex: object.attr(DESK, "latex").map(str::to_owned),
                }
            } else if let Some(table) = table {
                DrawKind::Table(crate::table::read_table(table, flow))
            } else if let Some(gallery) = e.child(DESK, "gallery") {
                // docs/odf-extensions.md: desk:gallery.
                let written = gallery
                    .attr(DESK, "shown")
                    .and_then(|s| s.trim().parse::<usize>().ok())
                    .unwrap_or(0);
                // The index of the picture shown among those kept: the
                // first when it is not one of them.
                let mut shown = 0;
                let mut images = Vec::new();
                for (at, i) in gallery
                    .children_named(DESK, "gallery-image")
                    .take(MAX_GALLERY_IMAGES)
                    .enumerate()
                {
                    let Some(href) = i.attr(XLINK, "href") else {
                        continue;
                    };
                    if at == written {
                        shown = images.len();
                    }
                    images.push(GalleryImage {
                        href: href.to_owned(),
                        description: i.attr(DESK, "description").unwrap_or_default().to_owned(),
                        file_name: i.attr(DESK, "file-name").map(str::to_owned),
                        caption: flow(i),
                        scale: i.attr(DESK, "image-scale").and_then(parse_percent),
                        x: i.attr(DESK, "image-x").and_then(parse_percent),
                        y: i.attr(DESK, "image-y").and_then(parse_percent),
                    });
                }
                DrawKind::Gallery {
                    poster: e
                        .child(DRAW, "image")
                        .and_then(|i| i.attr(XLINK, "href"))
                        .map(str::to_owned),
                    shown,
                    each_caption: gallery.attr(DESK, "each-caption") == Some("true"),
                    images,
                }
            } else if let Some(plugin) = e.child(DRAW, "plugin") {
                let text = |ns, name| plugin.attr(ns, name).map(str::to_owned);
                DrawKind::Media {
                    href: plugin.attr(XLINK, "href")?.to_owned(),
                    mime_type: text(DRAW, "mime-type"),
                    params: plugin
                        .children_named(DRAW, "param")
                        .filter_map(|p| {
                            Some((
                                p.attr(DRAW, "name")?.to_owned(),
                                p.attr(DRAW, "value").unwrap_or_default().to_owned(),
                            ))
                        })
                        .collect(),
                    poster: e
                        .child(DRAW, "image")
                        .and_then(|i| i.attr(XLINK, "href"))
                        .map(str::to_owned),
                    start: text(DESK, "media-start"),
                    stop: text(DESK, "media-stop"),
                    poster_time: text(DESK, "poster-time"),
                    repeat: text(DESK, "repeat"),
                    duration: text(DESK, "duration"),
                    file_name: text(DESK, "file-name"),
                    description: e
                        .child(SVG, "desc")
                        .map(|d| d.text())
                        .filter(|d| !d.trim().is_empty()),
                }
            } else if let Some(image) = e.child(DRAW, "image") {
                DrawKind::Image {
                    href: image.attr(XLINK, "href")?.to_owned(),
                    file_name: image.attr(DESK, "file-name").map(str::to_owned),
                    fallback: e
                        .elements()
                        .filter(|i| i.name.is(DRAW, "image"))
                        .nth(1)
                        .and_then(|i| i.attr(XLINK, "href"))
                        .map(str::to_owned),
                    description: e
                        .child(SVG, "desc")
                        .map(|d| d.text())
                        .filter(|d| !d.trim().is_empty()),
                }
            } else {
                let text = e.child(DRAW, "text-box")?;
                DrawKind::TextBox {
                    paragraphs: flow(text),
                    chain_next: text.attr(DRAW, "chain-next-name").map(str::to_owned),
                    thread: text.attr(DESK, "thread") == Some("true"),
                }
            }
        }
        "g" => DrawKind::Group(
            e.elements()
                .filter_map(|c| draw_object_at(c, flow, depth + 1))
                .collect(),
        ),
        _ => return None,
    };
    let length = |ns, name| e.attr(ns, name).and_then(Length::parse);
    // A text box takes its height from its text when it has only the
    // least height.
    let least = |name| {
        let text = e.child(DRAW, "text-box").and_then(|t| t.attr(FO, name));
        text.and_then(Length::parse).or_else(|| length(FO, name))
    };
    let height = length(SVG, "height").or_else(|| least("min-height"));
    let shape = matches!(
        kind,
        DrawKind::Rect { .. }
            | DrawKind::Ellipse
            | DrawKind::Polygon { .. }
            | DrawKind::CustomShape { .. }
    );
    let text = if shape { flow(e) } else { Vec::new() };
    // What a click on it does, of the events that it answers (S202).
    let listener = e.child(OFFICE, "event-listeners").and_then(|events| {
        let mut listeners = events.children_named(PRESENTATION, "event-listener");
        listeners.find(|l| {
            let event = l.attr(SCRIPT, "event-name").unwrap_or_default();
            event.rsplit(':').next() == Some("click")
        })
    });
    let (contour, contour_parts) = match e.child(DRAW, "contour-polygon") {
        Some(polygon) => (contour_polygon(polygon), Vec::new()),
        None => {
            let mut parts = e
                .child(DRAW, "contour-path")
                .map(contour_path)
                .unwrap_or_default()
                .into_iter();
            (parts.next(), parts.collect())
        }
    };
    Some(DrawObject {
        kind,
        style: e.attr(DRAW, "style-name").map(str::to_owned),
        name: e.attr(DRAW, "name").map(str::to_owned),
        id: e
            .attr(XML, "id")
            .or_else(|| e.attr(DRAW, "id"))
            .map(str::to_owned),
        anchor: e.attr(TEXT, "anchor-type").map(str::to_owned),
        anchor_page: e
            .attr(TEXT, "anchor-page-number")
            .and_then(|n| n.trim().parse().ok()),
        x: length(SVG, "x"),
        y: length(SVG, "y"),
        width: length(SVG, "width").or_else(|| least("min-width")),
        height,
        transform: e.attr(DRAW, "transform").map(str::to_owned),
        z_index: e.attr(DRAW, "z-index").and_then(|n| n.trim().parse().ok()),
        text,
        contour,
        contour_parts,
        origin: e.attr(DESK, "origin").map(str::to_owned),
        moved_from: e.attr(DESK, "moved-from").map(str::to_owned),
        pin: e.attr(DESK, "pin").map(str::to_owned),
        annotations: e
            .elements()
            .filter(|c| c.name.is(DESK, "annotation"))
            .map(crate::read::read_annotation)
            .collect(),
        link: listener.and_then(|l| l.attr(XLINK, "href").map(str::to_owned)),
        action: listener.and_then(|l| l.attr(PRESENTATION, "action").map(str::to_owned)),
        keep_proportions: match e.attr(DESK, "keep-proportions") {
            Some("true") => Some(true),
            Some("false") => Some(false),
            _ => None,
        },
        // A placeholder of a page template (W095).
        placeholder: e
            .attr(DESK, "placeholder")
            .filter(|k| matches!(*k, "text" | "media"))
            .map(str::to_owned),
        placeholder_tag: e
            .attr(DESK, "placeholder-tag")
            .filter(|t| !t.is_empty())
            .map(|t| t.chars().take(MAX_NAME).collect()),
        placeholder_filled: e.attr(DESK, "placeholder-filled") == Some("true"),
        template_object: e.attr(DESK, "template-object").map(str::to_owned),
        // A drawing of Pages 15.4 (W117).
        drawing: e
            .attr(DESK, "drawing")
            .filter(|_| e.name.is(DRAW, "g"))
            .map(str::to_owned),
        animation_duration: e.attr(DESK, "animation-duration").map(str::to_owned),
        animation_repeat: e.attr(DESK, "animation-repeat") == Some("true"),
        turn: e
            .attr(DESK, "turn")
            .filter(|_| e.name.is(DRAW, "g"))
            .map(str::to_owned),
        captions: e.attr(DESK, "captions").map(str::to_owned),
        grows: false,
        hidden: false,
    })
}

/// The points of a `draw:contour-polygon`, brought to a side of
/// [`CONTOUR_SCALE`] from its `svg:viewBox`.
fn contour_polygon(e: &Element) -> Option<Vec<(i32, i32)>> {
    let flat = numbers(e.attr(DRAW, "points").unwrap_or_default());
    let (x0, y0, w, h) = match numbers(e.attr(SVG, "viewBox").unwrap_or_default())[..] {
        [x, y, w, h] if w > 0.0 && h > 0.0 => (x, y, w, h),
        _ => return None,
    };
    let scale = f64::from(CONTOUR_SCALE);
    let points: Vec<(i32, i32)> = flat
        .as_chunks::<2>()
        .0
        .iter()
        .map(|p| {
            (
                ((p[0] - x0) / w * scale).round() as i32,
                ((p[1] - y0) / h * scale).round() as i32,
            )
        })
        .collect();
    (points.len() >= 3).then_some(points)
}

/// The subpaths of a `draw:contour-path`, each the points of a polygon in
/// ten-thousandths of the frame: lines are taken as they are, and curves by
/// their ends.
fn contour_path(e: &Element) -> Vec<Vec<(i32, i32)>> {
    let (x0, y0, w, h) = match numbers(e.attr(SVG, "viewBox").unwrap_or_default())[..] {
        [x, y, w, h] if w > 0.0 && h > 0.0 => (x, y, w, h),
        _ => return Vec::new(),
    };
    let scale = f64::from(CONTOUR_SCALE);
    let d = e.attr(SVG, "d").unwrap_or_default();
    // The path as commands, each with its numbers.
    let mut commands: Vec<(char, Vec<f64>)> = Vec::new();
    let mut number = String::new();
    let flush = |number: &mut String, commands: &mut Vec<(char, Vec<f64>)>| {
        if let (Ok(n), Some(last)) = (number.parse::<f64>(), commands.last_mut())
            && n.is_finite()
        {
            last.1.push(n);
        }
        number.clear();
    };
    for c in d.chars() {
        if c.is_ascii_alphabetic() && c != 'e' && c != 'E' {
            flush(&mut number, &mut commands);
            commands.push((c, Vec::new()));
        } else if c == '-' && !number.is_empty() && !number.ends_with(['e', 'E']) {
            flush(&mut number, &mut commands);
            number.push(c);
        } else if c.is_whitespace() || c == ',' {
            flush(&mut number, &mut commands);
        } else {
            number.push(c);
        }
    }
    flush(&mut number, &mut commands);
    let mut parts: Vec<Vec<(i32, i32)>> = Vec::new();
    let mut part: Vec<(i32, i32)> = Vec::new();
    let (mut at, mut start) = ((0.0, 0.0), (0.0, 0.0));
    let close = |part: &mut Vec<(i32, i32)>, parts: &mut Vec<Vec<(i32, i32)>>| {
        part.dedup();
        if part.len() >= 3 {
            parts.push(std::mem::take(part));
        }
        part.clear();
    };
    // Against hostile files.
    for (command, values) in commands.into_iter().take(1 << 16) {
        let relative = command.is_ascii_lowercase();
        let step = match command.to_ascii_uppercase() {
            'M' | 'L' | 'T' => 2,
            'H' | 'V' => 1,
            'C' => 6,
            'S' | 'Q' => 4,
            'A' => 7,
            'Z' => {
                close(&mut part, &mut parts);
                at = start;
                continue;
            }
            _ => continue,
        };
        for (k, v) in values.chunks_exact(step).enumerate() {
            let base = if relative { at } else { (0.0, 0.0) };
            // A chunk has `step` values, the last two the point it goes to.
            let value = |i: usize| v.get(i).copied().unwrap_or(0.0);
            at = match command.to_ascii_uppercase() {
                'H' => (base.0 + value(0), at.1),
                'V' => (at.0, base.1 + value(0)),
                _ => (base.0 + value(step - 2), base.1 + value(step - 1)),
            };
            if command.eq_ignore_ascii_case(&'M') && k == 0 {
                close(&mut part, &mut parts);
                start = at;
            }
            part.push((
                ((at.0 - x0) / w * scale).round() as i32,
                ((at.1 - y0) / h * scale).round() as i32,
            ));
        }
    }
    close(&mut part, &mut parts);
    parts
}

/// Writes a drawing object. `flow` writes the paragraphs of a text
/// box.
pub(crate) fn write_draw_object(
    w: &mut Writer,
    object: &DrawObject,
    flow: &dyn Fn(&mut Writer, &[Paragraph]),
) {
    // A linked object goes in a `draw:a` (W102), but one that goes to a
    // slide, which a listener inside it answers (S202).
    if let Some(link) = object.link.as_ref().filter(|_| object.action.is_none()) {
        w.start("draw:a")
            .attr("xlink:type", "simple")
            .attr("xlink:href", link);
        write_shape(w, object, flow);
        w.end();
    } else {
        write_shape(w, object, flow);
    }
}

/// Writes what a click on an object of a slide does (S202).
fn write_listener(w: &mut Writer, object: &DrawObject) {
    let Some(action) = &object.action else {
        return;
    };
    w.start("office:event-listeners")
        .start("presentation:event-listener")
        .attr("script:event-name", "dom:click")
        .attr("presentation:action", action);
    if let Some(link) = &object.link {
        w.attr("xlink:href", link)
            .attr("xlink:type", "simple")
            .attr("xlink:show", "embed")
            .attr("xlink:actuate", "onRequest");
    }
    w.end();
    w.end();
}

fn write_shape(w: &mut Writer, object: &DrawObject, flow: &dyn Fn(&mut Writer, &[Paragraph])) {
    let name = match &object.kind {
        DrawKind::Rect { .. } => "draw:rect",
        DrawKind::Ellipse => "draw:ellipse",
        DrawKind::Line { .. } => "draw:line",
        DrawKind::Connector { .. } => "draw:connector",
        DrawKind::Polygon { .. } => "draw:polygon",
        DrawKind::CustomShape { .. } => "draw:custom-shape",
        DrawKind::Image { .. }
        | DrawKind::Gallery { .. }
        | DrawKind::Media { .. }
        | DrawKind::TextBox { .. }
        | DrawKind::Table(_)
        | DrawKind::Object { .. } => "draw:frame",
        DrawKind::Group(_) => "draw:g",
    };
    w.start(name);
    w.attr_opt("draw:style-name", object.style.as_deref());
    w.attr_opt("draw:name", object.name.as_deref());
    if let Some(id) = &object.id {
        // Both, as other programs read one or the other.
        w.attr("xml:id", id).attr("draw:id", id);
    }
    w.attr_opt("text:anchor-type", object.anchor.as_deref());
    if let Some(page) = object.anchor_page {
        w.attr("text:anchor-page-number", &page.to_string());
    }
    if let Some(z) = object.z_index {
        w.attr("draw:z-index", &z.to_string());
    }
    w.attr_opt("desk:origin", object.origin.as_deref());
    w.attr_opt("desk:moved-from", object.moved_from.as_deref());
    w.attr_opt("desk:pin", object.pin.as_deref());
    if let Some(keep) = object.keep_proportions {
        w.attr("desk:keep-proportions", if keep { "true" } else { "false" });
    }
    w.attr_opt("desk:placeholder", object.placeholder.as_deref());
    w.attr_opt("desk:placeholder-tag", object.placeholder_tag.as_deref());
    if object.placeholder.is_some() && object.placeholder_filled {
        w.attr("desk:placeholder-filled", "true");
    }
    w.attr_opt("desk:template-object", object.template_object.as_deref());
    w.attr_opt("desk:captions", object.captions.as_deref());
    if object.hidden {
        w.attr("drawooo:display", "none");
    }
    // The table of a page is as high as LibreOffice makes its rows.
    let in_text = matches!(object.kind, DrawKind::Table(_)) && object.anchor.is_some();
    let grows = object.grows || in_text;
    let least_height = object.height.filter(|_| grows).map(|h| h.to_string());
    if let DrawKind::Group(_) = &object.kind {
        w.attr_opt("desk:turn", object.turn.as_deref());
    }
    // docs/odf-extensions.md: desk:drawing (W117).
    if let (DrawKind::Group(_), Some(tools)) = (&object.kind, &object.drawing) {
        w.attr("desk:drawing", tools);
        w.attr_opt(
            "desk:animation-duration",
            object.animation_duration.as_deref(),
        );
        if object.animation_repeat {
            w.attr("desk:animation-repeat", "true");
        }
    }
    if !matches!(
        object.kind,
        DrawKind::Line { .. } | DrawKind::Connector { .. } | DrawKind::Group(_)
    ) {
        for (attr, value) in [
            ("svg:x", object.x),
            ("svg:y", object.y),
            ("svg:width", object.width),
            ("svg:height", object.height.filter(|_| !grows)),
        ] {
            if let Some(value) = value {
                w.attr(attr, &value.to_string());
            }
        }
        w.attr_opt("draw:transform", object.transform.as_deref());
    }
    match &object.kind {
        DrawKind::Rect { corner_radius } => {
            if let Some(radius) = corner_radius {
                w.attr("draw:corner-radius", &radius.to_string());
            }
        }
        DrawKind::Ellipse | DrawKind::Group(_) => {}
        DrawKind::Line { x1, y1, x2, y2 } => {
            w.attr("svg:x1", &x1.to_string())
                .attr("svg:y1", &y1.to_string())
                .attr("svg:x2", &x2.to_string())
                .attr("svg:y2", &y2.to_string());
        }
        DrawKind::Connector {
            x1,
            y1,
            x2,
            y2,
            start_shape,
            end_shape,
            line_type,
            bend,
            slide,
            offsets,
            view_box,
            path,
        } => {
            w.attr_opt("draw:type", line_type.as_deref());
            if let Some((x, y, width, height)) = view_box {
                let numbers = [x, y, width, height].map(|n| decimal(*n));
                w.attr("svg:viewBox", &numbers.join(" "));
            }
            w.attr_opt("svg:d", path.as_deref());
            w.attr("svg:x1", &x1.to_string())
                .attr("svg:y1", &y1.to_string())
                .attr("svg:x2", &x2.to_string())
                .attr("svg:y2", &y2.to_string());
            w.attr_opt("draw:start-shape", start_shape.as_deref());
            w.attr_opt("draw:end-shape", end_shape.as_deref());
            for (name, pulled) in [("desk:bend", bend), ("desk:slide", slide)] {
                if let Some(pulled) = pulled {
                    w.attr(name, &pulled.to_string());
                }
            }
            for (name, offset) in ["desk:start-offset", "desk:end-offset"].iter().zip(offsets) {
                if let Some(offset) = offset {
                    w.attr(name, &offset.to_string());
                }
            }
        }
        DrawKind::Polygon { points, view_box } => {
            if let Some((x, y, width, height)) = view_box {
                let numbers = [x, y, width, height].map(|n| decimal(*n));
                w.attr("svg:viewBox", &numbers.join(" "));
            }
            let points: Vec<String> = points
                .iter()
                .map(|(x, y)| format!("{},{}", decimal(*x), decimal(*y)))
                .collect();
            w.attr("draw:points", &points.join(" "));
        }
        DrawKind::CustomShape {
            shape,
            view_box,
            path,
            desk_shape,
        } => {
            write_listener(w, object);
            // The text comes before the geometry.
            flow(w, &object.text);
            w.start("draw:enhanced-geometry");
            if let Some((x, y, width, height)) = view_box {
                let numbers = [x, y, width, height].map(|n| decimal(*n));
                w.attr("svg:viewBox", &numbers.join(" "));
            }
            w.attr("draw:type", shape);
            w.attr_opt("draw:enhanced-path", path.as_deref());
            w.attr_opt("desk:shape", desk_shape.as_deref());
            w.end();
        }
        DrawKind::Image {
            href,
            fallback,
            description,
            file_name,
        } => {
            // docs/odf-extensions.md: desk:file-name, on the first.
            let named = [(href, file_name.as_deref())];
            for (href, name) in named.into_iter().chain(fallback.iter().map(|f| (f, None))) {
                w.start("draw:image")
                    .attr("xlink:href", href)
                    .attr("xlink:type", "simple")
                    .attr("xlink:show", "embed")
                    .attr("xlink:actuate", "onLoad");
                w.attr_opt("desk:file-name", name);
                w.end();
            }
            // After the content of the frame, before its contour.
            write_listener(w, object);
            if let Some(description) = description {
                w.text_element("svg:desc", description);
            }
        }
        DrawKind::Gallery {
            poster,
            shown,
            each_caption,
            images,
        } => {
            // What other programs show: the picture shown.
            if let Some(poster) = poster {
                w.start("draw:image")
                    .attr("xlink:href", poster)
                    .attr("xlink:type", "simple")
                    .attr("xlink:show", "embed")
                    .attr("xlink:actuate", "onLoad")
                    .end();
            }
            // docs/odf-extensions.md: desk:gallery.
            w.start("desk:gallery")
                .attr("desk:shown", &shown.to_string());
            if *each_caption {
                w.attr("desk:each-caption", "true");
            }
            for image in images {
                w.start("desk:gallery-image")
                    .attr("xlink:href", &image.href)
                    .attr("xlink:type", "simple");
                if !image.description.is_empty() {
                    w.attr("desk:description", &image.description);
                }
                w.attr_opt("desk:file-name", image.file_name.as_deref());
                for (name, value) in [
                    ("desk:image-scale", image.scale),
                    ("desk:image-x", image.x),
                    ("desk:image-y", image.y),
                ] {
                    if let Some(value) = value {
                        w.attr(name, &format!("{}%", decimal(value)));
                    }
                }
                flow(w, &image.caption);
                w.end();
            }
            w.end();
        }
        DrawKind::Media {
            href,
            mime_type,
            params,
            poster,
            start,
            stop,
            poster_time,
            repeat,
            duration,
            description,
            file_name,
        } => {
            w.start("draw:plugin")
                .attr("xlink:href", href)
                .attr("xlink:type", "simple")
                .attr("xlink:show", "embed")
                .attr("xlink:actuate", "onLoad");
            w.attr_opt("draw:mime-type", mime_type.as_deref());
            for (name, value) in [
                ("desk:media-start", start),
                ("desk:media-stop", stop),
                ("desk:poster-time", poster_time),
                ("desk:repeat", repeat),
                ("desk:duration", duration),
                ("desk:file-name", file_name),
            ] {
                w.attr_opt(name, value.as_deref());
            }
            for (name, value) in params {
                w.start("draw:param")
                    .attr("draw:name", name)
                    .attr("draw:value", value)
                    .end();
            }
            w.end();
            // What other programs show for it, and print.
            if let Some(poster) = poster {
                w.start("draw:image")
                    .attr("xlink:href", poster)
                    .attr("xlink:type", "simple")
                    .attr("xlink:show", "embed")
                    .attr("xlink:actuate", "onLoad")
                    .end();
            }
            // After the content of the frame, before its contour.
            write_listener(w, object);
            if let Some(description) = description {
                w.text_element("svg:desc", description);
            }
        }
        // A table of a slide is in its frame, and one of a page in a text box,
        // each where LibreOffice looks for it. A paragraph is after the one of
        // a page, as LibreOffice asks.
        DrawKind::Table(table) if object.anchor.is_none() => {
            crate::table::write_table(w, table, flow);
        }
        DrawKind::Table(table) => {
            w.start("draw:text-box");
            w.attr_opt("fo:min-height", least_height.as_deref());
            crate::table::write_table(w, table, flow);
            w.start("text:p").end();
            w.end();
        }
        DrawKind::Object { href, desk, latex } => {
            w.start("draw:object")
                .attr("xlink:href", href)
                .attr("xlink:type", "simple")
                .attr("xlink:show", "embed")
                .attr("xlink:actuate", "onLoad");
            w.attr_opt("desk:chart", desk.as_deref());
            w.attr_opt("desk:latex", latex.as_deref());
            w.end();
        }
        DrawKind::TextBox {
            paragraphs,
            chain_next,
            thread,
        } => {
            w.start("draw:text-box");
            w.attr_opt("draw:chain-next-name", chain_next.as_deref());
            w.attr_opt("fo:min-height", least_height.as_deref());
            if *thread {
                // docs/odf-extensions.md: desk:thread.
                w.attr("desk:thread", "true");
            }
            flow(w, paragraphs);
            w.end();
        }
    }
    // Those wrote it before their text or their description.
    if !matches!(
        object.kind,
        DrawKind::CustomShape { .. } | DrawKind::Image { .. } | DrawKind::Media { .. }
    ) {
        write_listener(w, object);
    }
    if let Some(contour) = object
        .contour
        .as_ref()
        .filter(|_| name == "draw:frame" && !object.contour_parts.is_empty())
    {
        // An outline of several parts, as the subpaths of a path.
        let d: Vec<String> = std::iter::once(contour)
            .chain(&object.contour_parts)
            .map(|part| {
                let points: Vec<String> = part.iter().map(|(x, y)| format!("{x} {y}")).collect();
                format!("M {} Z", points.join(" L "))
            })
            .collect();
        w.start("draw:contour-path");
        if let (Some(width), Some(height)) = (object.width, object.height) {
            w.attr("svg:width", &width.to_string())
                .attr("svg:height", &height.to_string());
        }
        w.attr(
            "svg:viewBox",
            &format!("0 0 {CONTOUR_SCALE} {CONTOUR_SCALE}"),
        )
        .attr("svg:d", &d.join(" "))
        .attr("draw:recreate-on-edit", "false")
        .end();
    } else if let Some(contour) = object.contour.as_ref().filter(|_| name == "draw:frame") {
        let points: Vec<String> = contour.iter().map(|(x, y)| format!("{x},{y}")).collect();
        w.start("draw:contour-polygon");
        if let (Some(width), Some(height)) = (object.width, object.height) {
            w.attr("svg:width", &width.to_string())
                .attr("svg:height", &height.to_string());
        }
        w.attr(
            "svg:viewBox",
            &format!("0 0 {CONTOUR_SCALE} {CONTOUR_SCALE}"),
        )
        .attr("draw:points", &points.join(" "))
        .attr("draw:recreate-on-edit", "false")
        .end();
    }
    if let DrawKind::Group(objects) = &object.kind {
        for child in objects {
            write_draw_object(w, child, flow);
        }
    }
    if object.holds_text() && !matches!(object.kind, DrawKind::CustomShape { .. }) {
        flow(w, &object.text);
    }
    for annotation in &object.annotations {
        crate::write::write_annotation(w, true, annotation);
    }
    w.end();
}

/// The rotation, counterclockwise in radians, and the translation that a
/// `draw:transform` sets: `rotate (a) translate (x y)`, as other programs
/// write it.
pub fn parse_transform(value: &str) -> (f64, Length, Length) {
    let mut angle = 0.0;
    let (mut x, mut y) = (Length::default(), Length::default());
    for part in value.split(')') {
        let Some((name, args)) = part.split_once('(') else {
            continue;
        };
        let args: Vec<&str> = args
            .split(|c: char| c.is_whitespace() || c == ',')
            .filter(|s| !s.is_empty())
            .collect();
        match name.trim() {
            "rotate" => {
                if let Some(a) = args.first().and_then(|a| a.parse::<f64>().ok()) {
                    angle += a;
                }
            }
            "translate" => {
                let at = |i: usize| {
                    args.get(i)
                        .and_then(|v| Length::parse(v).or_else(|| v.parse().ok().map(Length)))
                        .unwrap_or_default()
                };
                x = Length(x.0 + at(0).0);
                y = Length(y.0 + at(1).0);
            }
            _ => {}
        }
    }
    if !angle.is_finite() {
        angle = 0.0;
    }
    (angle, x, y)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn transforms_rotate_then_translate() {
        let (angle, x, y) = parse_transform("rotate (1.5707963) translate (1in 2cm)");
        assert!((angle - std::f64::consts::FRAC_PI_2).abs() < 1e-6);
        assert_eq!(x, Length(72.0));
        assert!((y.0 - 56.693).abs() < 0.01);
        assert_eq!(parse_transform("skewX(1)"), (0.0, Length(0.0), Length(0.0)));
    }
}

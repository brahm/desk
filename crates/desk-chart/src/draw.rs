// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Drawing a chart: the shapes and the text it is made of, in points from
//! the top left corner of its frame, for the display list to draw.

use std::f32::consts::PI;

use desk_table::{Border, CellFill, Format, HAlign, LineEnd, Locale, Num, Rgba, Shadow};

use crate::model::{
    AxisId, AxisSide, BarShape, Chart, ChartKind, ChartLine, ChartPart, DEFAULT_SHADOW,
    DataSetName, ErrorBars, ErrorDirection, LabelPosition, LeaderLines, Lighting, NumberStyle,
    PointPlace, PointValue, RadarStyle, Scale, Scene, SeriesFill, SeriesKind, SeriesStyle, Symbol,
    TickPlace, TrendKind, Trendline, ValueAxis, ValueLabels, darker, lighter,
};
use crate::stats;

/// How much of its opacity the area of a radar shows, so that the others are
/// seen through it.
pub const RADAR_OPACITY: f32 = 0.35;

/// A step of a path, the one of all of Desk: in `f32` as it is drawn, and in
/// `f64` in the outlines of `desk-model`, which are edited.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PathOp<T = f32> {
    /// Starts a new part at a point.
    Move(T, T),
    /// A straight line to a point.
    Line(T, T),
    /// A cubic Bézier curve, by its two control points and its end.
    Curve(T, T, T, T, T, T),
    /// Closes the part, back to where it started.
    Close,
}

impl<T> PathOp<T> {
    /// The step with each of its points moved by `place`.
    pub fn moved<U>(self, place: impl Fn(T, T) -> (U, U)) -> PathOp<U> {
        match self {
            Self::Move(x, y) => {
                let (x, y) = place(x, y);
                PathOp::Move(x, y)
            }
            Self::Line(x, y) => {
                let (x, y) = place(x, y);
                PathOp::Line(x, y)
            }
            Self::Curve(ax, ay, bx, by, x, y) => {
                let ((ax, ay), (bx, by), (x, y)) = (place(ax, ay), place(bx, by), place(x, y));
                PathOp::Curve(ax, ay, bx, by, x, y)
            }
            Self::Close => PathOp::Close,
        }
    }
}

/// Where a text sits on its point.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Align {
    /// Starting at the point.
    Start,
    /// Centered on the point.
    Middle,
    /// Ending at the point.
    End,
}

/// Something a chart draws.
#[derive(Clone, Debug, PartialEq)]
pub enum Mark {
    /// A shape: a bar, a slice, an area, a line or a mark.
    Shape {
        /// The outline.
        path: Vec<PathOp>,
        /// The fill; none for a line.
        fill: Option<SeriesFill>,
        /// The line: width, color and dashes.
        stroke: Option<(f32, Rgba, Vec<f32>)>,
        /// How opaque, from 0 to 1.
        opacity: f32,
        /// The shadow it casts, if any.
        shadow: Option<Shadow>,
        /// What the start and the end of a line end in.
        ends: (LineEnd, LineEnd),
        /// What a click on it chooses, if it is of a part of the chart.
        element: Option<Element>,
    },
    /// The one shadow that several shapes cast together, without the shapes
    /// themselves.
    Shadow {
        /// The shapes.
        shapes: Vec<Mark>,
        /// The shadow.
        shadow: Shadow,
    },
    /// A line of text.
    Text {
        /// Where it sits across.
        x: f32,
        /// Its baseline.
        y: f32,
        /// The text.
        text: String,
        /// The font family.
        font: String,
        /// The size, in points.
        size: f32,
        /// The color.
        color: Rgba,
        /// The weight of its face.
        weight: u16,
        /// Italic.
        italic: bool,
        /// Whether a line goes under it.
        underline: bool,
        /// Whether a line goes through it.
        strikethrough: bool,
        /// What fills its frame.
        background: Option<CellFill>,
        /// The shadow it casts.
        shadow: Option<Shadow>,
        /// How it sits on the point.
        align: Align,
        /// The angle, counterclockwise in degrees.
        angle: f32,
        /// What a click on it chooses, if it is of a part of the chart.
        element: Option<Element>,
        /// Which line of its label it is, from 0.
        line: usize,
    },
}

/// A part of a chart that a click chooses, with tabs of its own (B-123).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Element {
    /// A series, or a slice.
    Series(usize),
    /// The legend.
    Legend,
    /// The title of the chart, or the labels that are a part of it.
    Text(ChartPart),
    /// The error bars of a series, and whether they are those of its x values.
    ErrorBars(usize, bool),
    /// The trendline of a series.
    Trendline(usize),
    /// The reference line of an axis with this place among them.
    Reference(AxisId, usize),
}

/// What a click on part of a chart selects: a series, and a category of
/// it for a slice of a pie (GRF-15).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hit {
    /// The series.
    pub series: usize,
    /// The category, for a bar or a point.
    pub category: Option<usize>,
    /// The box it covers.
    pub rect: (f32, f32, f32, f32),
}

/// What a chart draws.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Drawing {
    /// The marks, from back to front.
    pub marks: Vec<Mark>,
    /// The parts that a click selects.
    pub hits: Vec<Hit>,
    /// The frame of the legend, if it shows.
    pub legend: Option<(f32, f32, f32, f32)>,
    /// The slider and the buttons of an interactive chart (W141).
    pub controls: Option<Controls>,
}

/// The slider and the buttons under an interactive chart (W141), as
/// boxes in points from the top left corner of its frame: x, y, width
/// and height.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Controls {
    /// The button of the data set before.
    pub previous: (f32, f32, f32, f32),
    /// The button of the data set after.
    pub next: (f32, f32, f32, f32),
    /// The slider; none with the buttons alone.
    pub slider: Option<(f32, f32, f32, f32)>,
    /// How many data sets there are.
    pub count: usize,
    /// The one shown.
    pub shown: usize,
}

impl Controls {
    /// The data set that a press at a point shows: the one before or
    /// after by a button, or the nearest on the slider. None when the
    /// press misses the controls.
    pub fn press(&self, x: f32, y: f32) -> Option<usize> {
        let inside =
            |r: (f32, f32, f32, f32)| x >= r.0 && x <= r.0 + r.2 && y >= r.1 && y <= r.1 + r.3;
        let last = self.count.checked_sub(1)?;
        if inside(self.previous) {
            return Some(self.shown.saturating_sub(1));
        }
        if inside(self.next) {
            return Some((self.shown + 1).min(last));
        }
        if !self.on_slider(x, y) {
            return None;
        }
        self.slide(x)
    }

    /// Whether a point is on the slider, its knob standing out of its
    /// ends by its radius (B-084).
    pub fn on_slider(&self, x: f32, y: f32) -> bool {
        self.slider.is_some_and(|r| {
            let k = r.3 * 0.35;
            x >= r.0 - k && x <= r.0 + r.2 + k && y >= r.1 && y <= r.1 + r.3
        })
    }

    /// The data set nearest a point along the slider, wherever the point
    /// is across it, as the knob follows a drag (B-084). None without a
    /// slider or data sets.
    pub fn slide(&self, x: f32) -> Option<usize> {
        let last = self.count.checked_sub(1)?;
        let slider = self.slider?;
        let part = if slider.2 > 0.0 && x.is_finite() {
            ((x - slider.0) / slider.2).clamp(0.0, 1.0)
        } else {
            0.0
        };
        Some(((part * last as f32).round() as usize).min(last))
    }
}

/// How wide text is, by its text and size in points.
pub type Measure<'a> = &'a dyn Fn(&str, f32) -> f32;

/// A width of text good enough when no font is at hand.
pub fn rough_width(text: &str, size: f32) -> f32 {
    text.chars().count() as f32 * size * 0.55
}

fn rect(x: f32, y: f32, w: f32, h: f32) -> Vec<PathOp> {
    vec![
        PathOp::Move(x, y),
        PathOp::Line(x + w, y),
        PathOp::Line(x + w, y + h),
        PathOp::Line(x, y + h),
        PathOp::Close,
    ]
}

/// A box with rounded corners, by the radius of each: top left, top
/// right, bottom right and bottom left; a radius is at most half the side.
fn rounded_rect(x: f32, y: f32, w: f32, h: f32, radii: [f32; 4]) -> Vec<PathOp> {
    let most = (w.min(h) / 2.0).max(0.0);
    let [tl, tr, br, bl] = radii.map(|r| r.clamp(0.0, most));
    if tl + tr + br + bl <= 0.0 {
        return rect(x, y, w, h);
    }
    let k = 1.0 - 0.552_284_8;
    let mut path = vec![PathOp::Move(x + tl, y), PathOp::Line(x + w - tr, y)];
    // A corner of no radius stays a corner, with no curve to it.
    let corner = |path: &mut Vec<PathOp>, r: f32, c: [f32; 6]| {
        if r > 0.0 {
            path.push(PathOp::Curve(c[0], c[1], c[2], c[3], c[4], c[5]));
        }
    };
    corner(
        &mut path,
        tr,
        [x + w - tr * k, y, x + w, y + tr * k, x + w, y + tr],
    );
    path.push(PathOp::Line(x + w, y + h - br));
    corner(
        &mut path,
        br,
        [
            x + w,
            y + h - br * k,
            x + w - br * k,
            y + h,
            x + w - br,
            y + h,
        ],
    );
    path.push(PathOp::Line(x + bl, y + h));
    corner(
        &mut path,
        bl,
        [x + bl * k, y + h, x, y + h - bl * k, x, y + h - bl],
    );
    path.push(PathOp::Line(x, y + tl));
    corner(&mut path, tl, [x, y + tl * k, x + tl * k, y, x + tl, y]);
    path.push(PathOp::Close);
    path
}

/// The radii of the corners of a 2D bar, as [`rounded_rect`] takes them
/// (W145): all four corners, or with Outside Corners Only those of the
/// end away from the axis, and in a stack only at its outer end;
/// `negative` is whether that end is at the bottom or the left.
fn bar_corners(
    chart: &Chart,
    thickness: f32,
    negative: bool,
    horizontal: bool,
    outermost: bool,
) -> [f32; 4] {
    let r = thickness * f32::from(chart.corner_radius.min(50)) / 100.0;
    if !chart.kind.has_bars() || r <= 0.0 {
        return [0.0; 4];
    }
    if !chart.outside_corners_only {
        return [r; 4];
    }
    if !outermost {
        return [0.0; 4];
    }
    match (horizontal, negative) {
        (false, false) => [r, r, 0.0, 0.0],
        (false, true) => [0.0, 0.0, r, r],
        (true, false) => [0.0, r, r, 0.0],
        (true, true) => [r, 0.0, 0.0, r],
    }
}

fn polygon(points: &[(f32, f32)]) -> Vec<PathOp> {
    let mut path: Vec<PathOp> = points
        .iter()
        .enumerate()
        .map(|(i, p)| {
            if i == 0 {
                PathOp::Move(p.0, p.1)
            } else {
                PathOp::Line(p.0, p.1)
            }
        })
        .collect();
    path.push(PathOp::Close);
    path
}

fn polyline(points: &[(f32, f32)], curved: bool) -> Vec<PathOp> {
    let mut path = Vec::new();
    let Some(first) = points.first() else {
        return path;
    };
    path.push(PathOp::Move(first.0, first.1));
    if !curved || points.len() < 3 {
        path.extend(points[1..].iter().map(|p| PathOp::Line(p.0, p.1)));
        return path;
    }
    // Catmull-Rom through the points, as Bézier curves.
    for i in 0..points.len() - 1 {
        let p0 = points[i.saturating_sub(1)];
        let p1 = points[i];
        let p2 = points[i + 1];
        let p3 = points[(i + 2).min(points.len() - 1)];
        let c1 = (p1.0 + (p2.0 - p0.0) / 6.0, p1.1 + (p2.1 - p0.1) / 6.0);
        let c2 = (p2.0 - (p3.0 - p1.0) / 6.0, p2.1 - (p3.1 - p1.1) / 6.0);
        path.push(PathOp::Curve(c1.0, c1.1, c2.0, c2.1, p2.0, p2.1));
    }
    path
}

/// The path around points, straight or curved, back to the first.
fn ring(points: &[(f32, f32)], curved: bool) -> Vec<PathOp> {
    let n = points.len();
    if !curved || n < 3 {
        return polygon(points);
    }
    // The curve of `polyline`, over the points with those around its ends.
    let around: Vec<(f32, f32)> = (0..n + 3).map(|i| points[(i + n - 1) % n]).collect();
    let mut path = polyline(&around, true);
    path.truncate(n + 2);
    path.drain(..2);
    path.insert(0, PathOp::Move(points[0].0, points[0].1));
    path.push(PathOp::Close);
    path
}

fn shade(fill: &SeriesFill, f: fn(Rgba) -> Rgba) -> SeriesFill {
    match fill {
        SeriesFill::Color(c) => SeriesFill::Color(f(*c)),
        SeriesFill::Gradient(a, b) => SeriesFill::Gradient(f(*a), f(*b)),
        SeriesFill::Texture(t) => SeriesFill::Color(f(t.base())),
        SeriesFill::Fill(fill) => SeriesFill::Fill(match fill {
            CellFill::Color(c) => CellFill::Color(f(*c)),
            CellFill::Gradient { from, to, angle } => CellFill::Gradient {
                from: f(*from),
                to: f(*to),
                angle: *angle,
            },
            CellFill::Advanced(gradient) => {
                let mut gradient = gradient.clone();
                for stop in &mut gradient.stops {
                    stop.color = f(stop.color);
                }
                CellFill::Advanced(gradient)
            }
            CellFill::Image { .. } => fill.clone(),
        }),
    }
}

/// A scale of values along an axis.
#[derive(Clone, Copy, Debug)]
struct Range {
    min: f64,
    max: f64,
    step: f64,
    log: bool,
}

impl Range {
    /// Where a value falls along the axis, from 0 at its minimum to 1 at
    /// its maximum; a value far outside it stays at most a thousand lengths
    /// of the axis away, which the plot clips, rather than at coordinates
    /// too large for Cairo.
    fn fraction(&self, v: f64) -> f32 {
        let f = if self.log {
            let lv = v.max(self.min).log10();
            (lv - self.min.log10()) / (self.max.log10() - self.min.log10())
        } else {
            (v - self.min) / (self.max - self.min)
        };
        if f.is_nan() {
            0.0
        } else {
            f.clamp(-1000.0, 1000.0) as f32
        }
    }

    fn ticks(&self) -> Vec<f64> {
        let mut out = Vec::new();
        if self.log {
            let mut v = self.min;
            // A decade each, as many as a double has at most.
            while v <= self.max * 1.000_001 && v.is_finite() && out.len() < 700 {
                out.push(v);
                v *= 10.0;
            }
            return out;
        }
        let n = ((self.max - self.min) / self.step).round() as i64;
        for i in 0..=n.clamp(0, 100) {
            out.push(self.min + self.step * i as f64);
        }
        out
    }
}

/// A step of 1, 2, 2.5 or 5 times a power of 10 that splits a span in
/// about `count` parts.
fn nice_step(span: f64, count: f64) -> f64 {
    if span <= 0.0 || !span.is_finite() {
        return 1.0;
    }
    let raw = span / count;
    let p = 10f64.powf(raw.log10().floor());
    // A span so small or so large that its powers of ten underflow or
    // overflow has no nice step.
    if !(p.is_finite() && p > 0.0) {
        return 1.0;
    }
    let f = raw / p;
    let n = if f <= 1.0 {
        1.0
    } else if f <= 2.0 {
        2.0
    } else if f <= 2.5 {
        2.5
    } else if f <= 5.0 {
        5.0
    } else {
        10.0
    };
    n * p
}

/// The range of a value axis, finite and with its maximum above its
/// minimum, whatever the values and the limits a file gives.
fn value_range(axis: &ValueAxis, lo: f64, hi: f64, zero: bool) -> Range {
    let range = any_value_range(axis, lo, hi, zero);
    let finite = [range.min, range.max, range.step]
        .iter()
        .all(|v| v.is_finite());
    if finite && range.min < range.max && range.step > 0.0 {
        return range;
    }
    fallback_range(range.log, lo, hi)
}

/// A range around the values and as wide as they spread, so that they
/// still fall on the axis: as when they and the minimum are all 1e16,
/// which adding 1 does not change. The limits of the file are left out.
fn fallback_range(log: bool, lo: f64, hi: f64) -> Range {
    let (lo, hi) = if lo.is_finite() && hi.is_finite() && lo <= hi {
        (lo, hi)
    } else {
        (0.0, 0.0)
    };
    if log {
        // Decades from the smallest value a log axis shows to a decade
        // below the largest double.
        let lo = lo.clamp(1e-12, 1e300);
        let min = 10f64.powf(lo.log10().floor());
        let max = 10f64.powf(hi.clamp(lo, 1e306).log10().ceil());
        Range {
            min,
            max: if max <= min { min * 10.0 } else { max },
            step: 10.0,
            log: true,
        }
    } else {
        // Halves, so that neither the spread nor the ends overflow.
        let limit = f64::MAX / 4.0;
        let mid = (lo / 2.0 + hi / 2.0).clamp(-limit, limit);
        let half = (hi / 2.0 - lo / 2.0)
            .max(mid.abs() / 2.0)
            .max(0.5)
            .min(limit);
        Range {
            min: mid - half,
            max: mid + half,
            step: half / 2.5,
            log: false,
        }
    }
}

fn any_value_range(axis: &ValueAxis, lo: f64, hi: f64, zero: bool) -> Range {
    if axis.scale == Scale::Logarithmic {
        // A decade below the largest double, for the axis to end on one.
        let lo = axis.min.map_or(lo, |m| m.0).clamp(1e-12, 1e300);
        let min = 10f64.powf(lo.log10().floor());
        let hi = axis.max.map_or(hi, |m| m.0).max(min * 10.0).min(1e307);
        let max = 10f64.powf(hi.log10().ceil());
        return Range {
            min,
            max: if max <= min { min * 10.0 } else { max },
            step: 10.0,
            log: true,
        };
    }
    let (mut lo, mut hi) = (lo, hi);
    if zero {
        lo = lo.min(0.0);
        hi = hi.max(0.0);
    }
    if let Some(m) = axis.min {
        lo = m.0;
    }
    if let Some(m) = axis.max {
        hi = m.0;
    }
    if hi <= lo {
        hi = lo + 1.0;
    }
    let steps = f64::from(axis.steps.unwrap_or(0));
    let step = if steps > 0.0 && axis.min.is_some() && axis.max.is_some() {
        (hi - lo) / steps
    } else {
        nice_step(hi - lo, if steps > 0.0 { steps } else { 5.0 })
    };
    let min = if axis.min.is_some() {
        lo
    } else {
        (lo / step).floor() * step
    };
    let max = if axis.max.is_some() {
        hi
    } else {
        (hi / step).ceil() * step
    };
    Range {
        min,
        max: if max <= min { min + step } else { max },
        step,
        log: false,
    }
}

/// The ends of a line that just stops.
const NO_ENDS: (LineEnd, LineEnd) = (LineEnd::None, LineEnd::None);

/// The color of the lines and the tick marks of the axes.
const AXIS_COLOR: Rgba = Rgba::rgb(0x77, 0x76, 0x7b);

struct Ctx<'a> {
    chart: &'a Chart,
    /// The chart with all its data sets, whose values the axes of an
    /// interactive chart span, so that they stay as it steps (W141); the
    /// chart itself otherwise.
    full: &'a Chart,
    /// The categories of `full` that `chart` has, when it is a sample of a
    /// large one (T119).
    kept: Option<Vec<usize>>,
    measure: Measure<'a>,
    size: f32,
    locale: &'a Locale,
    /// The frames of the error bars drawn so far, and whether each goes
    /// along x.
    error_bars: Vec<(bool, (f32, f32, f32, f32))>,
    /// The part whose shapes are drawn now.
    element: Option<Element>,
    out: Drawing,
}

/// The value label of a point, or the sum of a stack, before it is known to
/// have room.
struct Label {
    part: ChartPart,
    /// Where its first line sits.
    at: (f32, f32),
    lines: Vec<String>,
    size: f32,
    align: Align,
    /// Whether it is left out where it would cover another.
    fit: bool,
}

/// How far a line of a label is from the one above it, in sizes of its text.
const LABEL_LINE: f32 = 1.1;

/// How many letters the labels of a chart write: the few in a file for the
/// suffix of a number would be written again for each of thousands of points.
const MOST_LETTERS: usize = 1 << 20;

/// Whether two frames cover a part of each other.
fn overlap(a: (f32, f32, f32, f32), b: (f32, f32, f32, f32)) -> bool {
    a.0 < b.0 + b.2 && b.0 < a.0 + a.2 && a.1 < b.1 + b.3 && b.1 < a.1 + a.3
}

impl Ctx<'_> {
    #[allow(clippy::too_many_arguments)]
    fn text(
        &mut self,
        x: f32,
        y: f32,
        text: impl Into<String>,
        size: f32,
        align: Align,
        angle: f32,
        bold: bool,
    ) {
        self.text_in(ChartPart::Chart, x, y, text, size, align, angle, bold);
    }

    /// A line of text of a part of the chart, in the text of that part
    /// (B-013): its size grows with that of the part as against the
    /// chart's.
    #[allow(clippy::too_many_arguments)]
    fn text_in(
        &mut self,
        part: ChartPart,
        x: f32,
        y: f32,
        text: impl Into<String>,
        size: f32,
        align: Align,
        angle: f32,
        bold: bool,
    ) {
        let size = self.scaled(part, size);
        let t = self.chart.text_of(part);
        self.out.marks.push(Mark::Text {
            x,
            y,
            text: text.into(),
            font: t.font.clone(),
            size,
            color: t.color,
            weight: if bold { t.face().max(700) } else { t.face() },
            italic: t.italic,
            underline: t.underline,
            strikethrough: t.strikethrough,
            background: t.background.clone(),
            shadow: t.shadow,
            align,
            angle,
            element: match part {
                ChartPart::Chart | ChartPart::Legend => None,
                _ => Some(Element::Text(part)),
            },
            line: 0,
        });
    }

    fn shape(
        &mut self,
        path: Vec<PathOp>,
        fill: Option<SeriesFill>,
        stroke: Option<(f32, Rgba, Vec<f32>)>,
        opacity: f32,
        shadow: Option<Shadow>,
    ) {
        // What is not there has no shadow either.
        let nothing = SeriesFill::from(None);
        self.out.marks.push(Mark::Shape {
            path,
            fill: fill.filter(|fill| *fill != nothing),
            stroke,
            opacity,
            shadow,
            ends: NO_ENDS,
            element: self.element,
        });
    }

    /// A line of a chart along a path, as its look says.
    fn ruled(&mut self, path: Vec<PathOp>, look: &ChartLine, ends: (LineEnd, LineEnd)) {
        let width = look.line.width as f32 / 1000.0;
        if width > 0.0 {
            self.out.marks.push(Mark::Shape {
                path,
                fill: None,
                stroke: Some((width, look.line.color, look.line.style.dashes(width))),
                opacity: 1.0,
                shadow: look.shadow,
                ends,
                element: self.element,
            });
        }
    }

    /// What fills the plot, in a frame.
    fn background(&mut self, (x, y, w, h): (f32, f32, f32, f32)) {
        if let Some(fill) = self.chart.background.clone() {
            let fill = Some(SeriesFill::Fill(fill));
            self.shape(rect(x, y, w, h), fill, None, 1.0, None);
        }
    }

    /// The line around the plot.
    fn border(&mut self, (x, y, w, h): (f32, f32, f32, f32)) {
        if let Some(line) = self.chart.border {
            let look = ChartLine { line, shadow: None };
            self.ruled(rect(x, y, w, h), &look, NO_ENDS);
        }
    }

    /// Makes the shapes drawn since `first` cast one shadow, under them all,
    /// when the chart says so. Error bars and trendlines, which are lines,
    /// keep their own.
    fn one_shadow(&mut self, first: usize) {
        if !self.chart.casts_one_shadow() {
            return;
        }
        let mut look = None;
        let mut shapes = Vec::new();
        for mark in &mut self.out.marks[first..] {
            if let Mark::Shape {
                shadow,
                fill: Some(_),
                ..
            } = mark
                && let Some(own) = shadow.take()
            {
                look = look.or(Some(own));
                shapes.push(mark.clone());
            }
        }
        if let Some(shadow) = look {
            self.out
                .marks
                .insert(first, Mark::Shadow { shapes, shadow });
        }
    }

    /// A gridline between two points.
    fn grid_line(&mut self, a: (f32, f32), b: (f32, f32), look: &ChartLine) {
        let path = vec![PathOp::Move(a.0, a.1), PathOp::Line(b.0, b.1)];
        self.ruled(path, look, NO_ENDS);
    }

    /// A tick mark at a point of the edge of the plot, `out` of it.
    fn tick(&mut self, at: (f32, f32), out: (f32, f32), place: TickPlace) {
        self.mark_edge(at, out, place, 3.0);
    }

    /// The tick marks of an axis of values, and those of its minor steps, which
    /// are half as long. `place` gives the point of a value, if it has a mark,
    /// and what is out of the plot there.
    fn value_ticks(
        &mut self,
        axis: &ValueAxis,
        range: &Range,
        place: impl Fn(f64) -> Option<((f32, f32), (f32, f32))>,
    ) {
        let major = match axis.ticks {
            true => range.ticks(),
            false => Vec::new(),
        };
        let minor = axis
            .minor_ticks
            .then(|| minor_values(range, axis.minor_steps));
        for (values, long) in [(major, 3.0), (minor.unwrap_or_default(), 1.5)] {
            for (at, out) in values.into_iter().filter_map(&place) {
                self.mark_edge(at, out, axis.tick_place, long);
            }
        }
    }

    fn mark_edge(&mut self, at: (f32, f32), out: (f32, f32), place: TickPlace, long: f32) {
        let (inside, outside) = match place {
            TickPlace::Inside => (long, 0.0),
            TickPlace::Centered => (long / 2.0, long / 2.0),
            TickPlace::Outside => (0.0, long),
        };
        self.line(
            (at.0 - out.0 * inside, at.1 - out.1 * inside),
            (at.0 + out.0 * outside, at.1 + out.1 * outside),
            0.5,
            AXIS_COLOR,
        );
    }

    fn line(&mut self, a: (f32, f32), b: (f32, f32), width: f32, color: Rgba) {
        self.shape(
            vec![PathOp::Move(a.0, a.1), PathOp::Line(b.0, b.1)],
            None,
            Some((width, color, Vec::new())),
            1.0,
            None,
        );
    }

    fn number(&self, style: &NumberStyle, v: f64) -> String {
        style.write(v, self.locale)
    }

    /// A part of a whole, from 0 to 100, in a format: that of percentages
    /// takes it as a fraction.
    fn part_of_whole(&self, style: &NumberStyle, v: f64) -> String {
        match style.format {
            Some(Format::Percent { .. }) => self.number(style, v / 100.0),
            _ => self.number(style, v),
        }
    }

    /// The value label of a point, `reach` away from it at its place.
    fn point_label(
        &self,
        part: ChartPart,
        labels: &ValueLabels,
        (x, y): (f32, f32),
        reach: f32,
        lines: Vec<String>,
    ) -> Label {
        let size = self.size * 0.9;
        let tall = self.scaled(part, size);
        let below = (lines.len().max(1) - 1) as f32 * tall * LABEL_LINE;
        let (right, down) = labels.place.unwrap_or(PointPlace::Top).way();
        let y = if down < 0.0 {
            y - reach - below
        } else if down > 0.0 {
            y + reach + tall * 0.8
        } else {
            y + tall * 0.35 - below / 2.0
        };
        Label {
            part,
            at: (x + right * reach, y),
            lines,
            size,
            align: match right {
                r if r < 0.0 => Align::End,
                r if r > 0.0 => Align::Start,
                _ => Align::Middle,
            },
            fit: labels.fit,
        }
    }

    /// Writes labels, but those that would cover one written before and are
    /// left out then (T122), and those past [`MOST_LETTERS`].
    fn labels(&mut self, labels: Vec<Label>) {
        let mut taken: Vec<(f32, f32, f32, f32)> = Vec::new();
        let mut unwritten = MOST_LETTERS;
        for label in labels {
            let letters = label.lines.iter().map(String::len).sum();
            let Some(rest) = unwritten.checked_sub(letters) else {
                break;
            };
            unwritten = rest;
            let tall = self.scaled(label.part, label.size);
            let line = tall * LABEL_LINE;
            let wide = label
                .lines
                .iter()
                .map(|text| self.width_in(label.part, text, label.size))
                .fold(0.0, f32::max);
            let (x, y) = label.at;
            let left = match label.align {
                Align::Start => x,
                Align::Middle => x - wide / 2.0,
                Align::End => x - wide,
            };
            let frame = (
                left,
                y - tall * 0.8,
                wide,
                tall + (label.lines.len().max(1) - 1) as f32 * line,
            );
            if label.fit && taken.iter().any(|other| overlap(*other, frame)) {
                continue;
            }
            taken.push(frame);
            for (i, text) in label.lines.into_iter().enumerate() {
                let y = y + i as f32 * line;
                self.text_in(label.part, x, y, text, label.size, label.align, 0.0, false);
                if let Some(Mark::Text { line, .. }) = self.out.marks.last_mut() {
                    *line = i;
                }
            }
        }
    }

    /// An error bar between two points, but one that is left out where it
    /// would cover another that goes the same way. `of_x` says if it is of the
    /// x value of the point.
    fn error_line(
        &mut self,
        errors: &ErrorBars,
        [a, b]: [(f32, f32); 2],
        along_x: bool,
        of_x: bool,
    ) {
        // As far as the bars at its ends reach.
        let half = (errors.line.line.width as f32 / 1000.0 * 1.5).max(3.0);
        let frame = (
            a.0.min(b.0) - half,
            a.1.min(b.1) - half,
            (a.0 - b.0).abs() + 2.0 * half,
            (a.1 - b.1).abs() + 2.0 * half,
        );
        let covers = |(way, other): &(bool, _)| *way == along_x && overlap(*other, frame);
        if errors.fit && self.error_bars.iter().any(covers) {
            return;
        }
        self.error_bars.push((along_x, frame));
        let path = vec![PathOp::Move(a.0, a.1), PathOp::Line(b.0, b.1)];
        let around = self.element;
        if let Some(Element::Series(s)) = around {
            self.element = Some(Element::ErrorBars(s, of_x));
        }
        self.ruled(path, &errors.line, (errors.ends, errors.ends));
        self.element = around;
    }

    /// How wide text of a part is, in the size of that part (B-013).
    fn width_in(&self, part: ChartPart, text: &str, size: f32) -> f32 {
        (self.measure)(text, self.scaled(part, size))
    }

    /// A size of the text of the chart in that of a part.
    fn scaled(&self, part: ChartPart, size: f32) -> f32 {
        let base = self.chart.text.size.max(1) as f32;
        let own = self.chart.text_of(part).size as f32;
        let scaled = size * own / base;
        if scaled.is_finite() { scaled } else { size }
    }
}

/// Draws a chart in a frame of a width and a height in points, with the
/// numbers written as a locale writes them.
pub fn draw(
    chart: &Chart,
    width: f32,
    height: f32,
    measure: Measure<'_>,
    locale: &Locale,
) -> Drawing {
    let chart = &*chart.formatted();
    let size = chart.text.size as f32 / 1000.0;
    // An interactive chart draws the data set it shows (W141).
    let shown = chart.shown_data_set();
    let one = shown.map(|c| {
        let mut one = chart.data_set(c);
        data_set_errors(&mut one, chart, c);
        // Its name shows big under the plot rather than on the axis.
        if chart
            .interactive
            .is_some_and(|i| i.name != DataSetName::None)
        {
            one.category_axis.labels = false;
        }
        one
    });
    let kept = chart.sample();
    let one = one.or_else(|| kept.as_ref().map(|kept| chart.with_categories(kept)));
    let mut cx = Ctx {
        chart: one.as_ref().unwrap_or(chart),
        full: chart,
        kept,
        measure,
        size,
        locale,
        error_bars: Vec::new(),
        element: None,
        out: Drawing::default(),
    };
    let pad = 6.0;
    let mut top = pad;
    let (left, right) = (pad, width - pad);
    let mut bottom = height - pad;
    if let (Some(c), Some(interactive)) = (shown, chart.interactive) {
        bottom = data_set_controls(&mut cx, interactive, c, (left, right, bottom));
    }
    // A donut with no slices has no hole for it.
    let mut slices = (0..chart.series_count()).filter_map(|s| chart.value(s, 0));
    let in_hole = chart.kind == ChartKind::Donut
        && chart.pie.title_in_middle
        && slices.any(|value| value > 0.0);
    if let Some(title) = chart.title.as_ref().filter(|_| !in_hole) {
        let s = size * 1.4;
        let tall = cx.scaled(ChartPart::Title, s);
        top += tall;
        let (x, align) = match chart.title_align {
            HAlign::Auto | HAlign::Center => (width / 2.0, Align::Middle),
            // Its one line is the last one too, which is not spread out.
            HAlign::Left | HAlign::Justify => (left, Align::Start),
            HAlign::Right => (right, Align::End),
        };
        cx.text_in(
            ChartPart::Title,
            x,
            top,
            title.clone(),
            s,
            align,
            0.0,
            chart.title_face() >= 700,
        );
        top += tall * 0.6;
    }
    if chart.legend && chart.series_count() > 0 && chart.legend_look.place.is_none() {
        top = legend(&mut cx, left, right, top + 2.0);
    }
    let area = (left, top + 4.0, right - left, bottom - top - 4.0);
    if area.2 <= 10.0 || area.3 <= 10.0 {
        return cx.out;
    }
    match cx.chart.kind {
        ChartKind::Pie | ChartKind::Donut => pie(&mut cx, area),
        ChartKind::Scatter | ChartKind::Bubble => scatter(&mut cx, area),
        ChartKind::Radar => radar(&mut cx, area),
        _ => cartesian(&mut cx, area),
    }
    cx.element = None;
    let place = (chart.legend_look).placed(f64::from(width), f64::from(height));
    if let Some([x, y, w]) = place
        && chart.legend
        && chart.series_count() > 0
    {
        let [x, y, w] = [x, y, w].map(|v| v as f32);
        legend(&mut cx, x, x + w, y);
    }
    // The category of a part is that of the whole chart.
    for category in cx
        .out
        .hits
        .iter_mut()
        .filter_map(|hit| hit.category.as_mut())
    {
        let whole = cx.kept.as_ref().and_then(|kept| kept.get(*category));
        *category = shown.or(whole.copied()).unwrap_or(*category);
    }
    cx.out
}

/// The error bars of a data set of an interactive chart, as long as
/// those of the whole chart at it (W141): of a standard deviation of all
/// the data sets, of their custom amount at it. Trendlines, of a single
/// value, are left out.
fn data_set_errors(one: &mut Chart, full: &Chart, c: usize) {
    use crate::model::ErrorAmount;
    let fixed = |amount: &ErrorAmount, values: &[Option<f64>], i: usize| {
        let (p, m) = stats::error_lengths(amount, values)
            .get(i)
            .copied()
            .unwrap_or((0.0, 0.0));
        ErrorAmount::Custom(vec![(Num(p), Num(m))].into())
    };
    for style in &mut one.series {
        style.trend = None;
    }
    if full.kind.has_x_values() {
        let points = chart_points(full);
        for (p, ps) in full.point_series().iter().enumerate() {
            let style = full.style(ps.y);
            let Some(pts) = points.get(p) else { continue };
            let Some(i) = pts.iter().position(|q| q.3 == c) else {
                continue;
            };
            let own = series_style_mut(one, ps.y);
            if let (Some(errors), Some(own)) = (&style.errors, own.errors.as_mut()) {
                let along: Vec<_> = pts.iter().map(|q| Some(q.1)).collect();
                own.amount = fixed(&errors.amount, &along, i);
            }
            if let (Some(errors), Some(own)) = (&style.x_errors, own.x_errors.as_mut()) {
                let along: Vec<_> = pts.iter().map(|q| Some(q.0)).collect();
                own.amount = fixed(&errors.amount, &along, i);
            }
        }
        return;
    }
    for s in 0..full.series_count() {
        let style = full.style(s);
        let Some(errors) = &style.errors else {
            continue;
        };
        let values: Vec<_> = (0..full.category_count())
            .map(|k| full.value(s, k))
            .collect();
        let amount = fixed(&errors.amount, &values, c);
        if let Some(e) = series_style_mut(one, s).errors.as_mut() {
            e.amount = amount;
        }
    }
}

/// The look of a series of a chart being changed, made if the chart had
/// none for it.
fn series_style_mut(chart: &mut Chart, s: usize) -> &mut SeriesStyle {
    while chart.series.len() <= s {
        let next = chart.style(chart.series.len());
        chart.series.push(next);
    }
    &mut chart.series[s]
}

/// The slider and the buttons of an interactive chart along the bottom
/// of its frame, with the name of the data set below or above them
/// (W141), as Pages 15.4 draws them; where the rest of the chart ends.
fn data_set_controls(
    cx: &mut Ctx<'_>,
    interactive: crate::model::Interactive,
    shown: usize,
    (left, right, bottom): (f32, f32, f32),
) -> f32 {
    let size = cx.size;
    let count = cx.full.category_count();
    let name_size = size * 1.6;
    let row = size * 2.0;
    let name = cx.full.category_name(shown).to_owned();
    let (name_y, row_y, end) = match interactive.name {
        DataSetName::Below => (
            bottom,
            bottom - name_size * 1.3 - row,
            row + name_size * 1.3,
        ),
        DataSetName::Above => (
            bottom - row - name_size * 0.3,
            bottom - row,
            row + name_size * 1.3,
        ),
        DataSetName::None => (bottom, bottom - row, row),
    };
    if interactive.name != DataSetName::None {
        cx.text(
            (left + right) / 2.0,
            name_y - name_size * 0.25,
            name,
            name_size,
            Align::Middle,
            0.0,
            true,
        );
    }
    let mid = (left + right) / 2.0;
    let cy = row_y + row / 2.0;
    let r = size * 0.75;
    let gray = Rgba::rgb(0x77, 0x76, 0x7b);
    let light = Rgba::rgb(0xd0, 0xd0, 0xd0);
    let accent = Rgba::rgb(0x35, 0x84, 0xe4);
    let white = Rgba::rgb(0xff, 0xff, 0xff);
    let slider_w = if interactive.buttons_only {
        0.0
    } else {
        ((right - left) * 0.6 - 4.0 * r).clamp(0.0, 240.0)
    };
    let gap = r * 0.8;
    let half = slider_w / 2.0 + if slider_w > 0.0 { gap } else { gap / 2.0 };
    let previous = (mid - half - 2.0 * r, cy - r, 2.0 * r, 2.0 * r);
    let next = (mid + half, cy - r, 2.0 * r, 2.0 * r);
    let last = count.saturating_sub(1);
    for (b, ahead, on) in [(previous, false, shown > 0), (next, true, shown < last)] {
        let (bx, by) = (b.0 + r, b.1 + r);
        cx.shape(
            circle(bx, by, r),
            Some(SeriesFill::Color(white)),
            Some((0.75, light, Vec::new())),
            1.0,
            None,
        );
        let k = r * 0.35;
        let d = if ahead { k } else { -k };
        cx.shape(
            vec![
                PathOp::Move(bx - d * 0.6, by - k),
                PathOp::Line(bx + d * 0.6, by),
                PathOp::Line(bx - d * 0.6, by + k),
            ],
            None,
            Some((1.25, if on { gray } else { light }, Vec::new())),
            1.0,
            None,
        );
    }
    let slider = (slider_w > 0.0).then(|| {
        let x0 = mid - slider_w / 2.0;
        let track = size * 0.25;
        cx.shape(
            rounded_rect(x0, cy - track / 2.0, slider_w, track, [track / 2.0; 4]),
            Some(SeriesFill::Color(light)),
            None,
            1.0,
            None,
        );
        let part = if last > 0 {
            shown as f32 / last as f32
        } else {
            0.0
        };
        let kx = x0 + part * slider_w;
        if kx > x0 {
            cx.shape(
                rounded_rect(x0, cy - track / 2.0, kx - x0, track, [track / 2.0; 4]),
                Some(SeriesFill::Color(accent)),
                None,
                1.0,
                None,
            );
        }
        cx.shape(
            circle(kx, cy, r * 0.7),
            Some(SeriesFill::Color(white)),
            Some((0.75, gray, Vec::new())),
            1.0,
            Some(DEFAULT_SHADOW),
        );
        (x0, cy - r, slider_w, 2.0 * r)
    });
    cx.out.controls = Some(Controls {
        previous,
        next,
        slider,
        count,
        shown,
    });
    bottom - end - size * 0.4
}

fn legend(cx: &mut Ctx<'_>, left: f32, right: f32, top: f32) -> f32 {
    let chart = cx.chart;
    let size = cx.size;
    // The swatches and the lines are as big as the text of the legend
    // (B-013).
    let tall = cx.scaled(ChartPart::Legend, size);
    let swatch = tall * 0.8;
    let gap = tall;
    // A scatter or a bubble chart names each plotted series after its y
    // values, and shows its look; other kinds, each series (W142).
    let names: Vec<(usize, usize, String)> = if chart.kind.has_x_values() {
        chart
            .point_series()
            .iter()
            .enumerate()
            .map(|(p, ps)| (p, ps.y, chart.series_name(ps.y).to_owned()))
            .collect()
    } else {
        (0..chart.series_count())
            .map(|s| (s, s, chart.series_name(s).to_owned()))
            .collect()
    };
    let entries: Vec<(usize, usize, String, f32)> = names
        .into_iter()
        .map(|(s, look, n)| {
            let w = swatch + 4.0 + cx.width_in(ChartPart::Legend, &n, size);
            (s, look, n, w)
        })
        .collect();
    // Lines of entries, centered.
    let mut lines: Vec<Vec<&(usize, usize, String, f32)>> = vec![Vec::new()];
    let mut line_w = 0.0;
    for e in &entries {
        if line_w > 0.0 && line_w + gap + e.3 > right - left {
            lines.push(Vec::new());
            line_w = 0.0;
        }
        line_w += if line_w > 0.0 { gap } else { 0.0 } + e.3;
        if let Some(l) = lines.last_mut() {
            l.push(e);
        }
    }
    let first = cx.out.marks.len();
    let mut edges = (f32::MAX, f32::MIN);
    let mut y = top;
    for line in lines {
        let total: f32 =
            line.iter().map(|e| e.3).sum::<f32>() + gap * line.len().saturating_sub(1) as f32;
        let mut x = (left + right - total) / 2.0;
        edges = (edges.0.min(x), edges.1.max(x + total));
        y += tall * 1.2;
        for (s, look, name, w) in line {
            let style = chart.style(*look);
            let sy = y - swatch;
            if chart.drawn_as(*look) == SeriesKind::Line {
                let mid = sy + swatch / 2.0;
                let ends = [(x, mid), (x + swatch, mid)];
                cx.shape(
                    polyline(&ends, false),
                    None,
                    stroke_of(chart.line(&style)),
                    1.0,
                    None,
                );
                if !chart.three_d {
                    let mut mark = style.clone();
                    mark.symbol_size = mark.mark_size().min(swatch as u8);
                    mark.shadow = false;
                    symbol(cx, &mark, style.symbol, x + swatch / 2.0, mid);
                }
            } else {
                let fill = Some(style.fill.clone());
                // As thick as the outline is, it leaves room for the fill.
                let mut stroke = stroke_of(style.stroke.and(chart.outline(&style)));
                if let Some((width, ..)) = &mut stroke {
                    *width = width.min(swatch / 4.0);
                }
                cx.shape(rect(x, sy, swatch, swatch), fill, stroke, 1.0, None);
            }
            cx.out.hits.push(Hit {
                series: *s,
                category: None,
                rect: (x, sy, *w, swatch),
            });
            cx.text_in(
                ChartPart::Legend,
                x + swatch + 4.0,
                y,
                name.clone(),
                size,
                Align::Start,
                0.0,
                false,
            );
            x += w + gap;
        }
    }
    let end = y + tall * 0.4;
    let look = &chart.legend_look;
    // Its frame is as high as its lines need.
    let (x, w) = match look.place {
        Some(_) => (left, right - left),
        None => (edges.0 - LEGEND_PAD, edges.1 - edges.0 + 2.0 * LEGEND_PAD),
    };
    let (y, h) = (top, end - top);
    cx.out.legend = Some((x, y, w, h));
    let stroke = look.stroke.map(|line| {
        let width = line.width as f32 / 1000.0;
        (width, line.color, line.style.dashes(width))
    });
    if look.fill.is_some() || stroke.is_some() {
        let behind = Mark::Shape {
            path: rect(x, y, w, h),
            fill: look.fill.clone().map(SeriesFill::Fill),
            stroke,
            opacity: 1.0,
            shadow: look.shadow,
            ends: NO_ENDS,
            element: None,
        };
        cx.out.marks.insert(first, behind);
    }
    // With nothing that fills it, each of its names and samples casts it.
    if let Some(cast) = look.shadow.filter(|_| look.fill.is_none()) {
        for mark in &mut cx.out.marks[first..] {
            if let Mark::Shape { shadow, .. } | Mark::Text { shadow, .. } = mark {
                *shadow = shadow.or(Some(cast));
            }
        }
    }
    end
}

/// How far the edges of the legend are from its names.
const LEGEND_PAD: f32 = 6.0;

/// The error bars of a series, if its chart shows them: one in 3D has none.
fn shown_errors<'a>(chart: &Chart, style: &'a SeriesStyle) -> Option<&'a ErrorBars> {
    let shows = chart.kind.has_error_bars() && !chart.three_d;
    style.errors.as_ref().filter(|_| shows)
}

/// The values of each series in each category, stacked or as they are;
/// with a percent scale each category adds up to 100. A chart with no
/// categories gets one empty category, as the axes draw one, so that each
/// series has a value for every category the drawing goes through.
fn series_values(chart: &Chart) -> Vec<Vec<Option<f64>>> {
    let ns = chart.series_count();
    let nc = chart.category_count().max(1);
    let mut v: Vec<Vec<Option<f64>>> = (0..ns)
        .map(|s| (0..nc).map(|c| chart.value(s, c)).collect())
        .collect();
    if chart.kind.is_stacked() && chart.value_axis.scale == Scale::Percent {
        for c in 0..nc {
            let total: f64 = (0..ns).filter_map(|s| v[s][c]).map(f64::abs).sum();
            if total > 0.0 {
                for row in v.iter_mut() {
                    if let Some(x) = row[c].as_mut() {
                        *x = *x / total * 100.0;
                    }
                }
            }
        }
    }
    v
}

fn axis_extent(
    chart: &Chart,
    values: &[Vec<Option<f64>>],
    series: impl Fn(usize) -> bool,
) -> (f64, f64) {
    let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
    let nc = chart.category_count();
    // Room for error bars.
    let lengths = |s: usize| {
        let style = chart.style(s);
        let errors = shown_errors(chart, &style)?;
        Some(stats::error_lengths(&errors.amount, &values[s]))
    };
    let errors: Vec<_> = (0..values.len()).map(lengths).collect();
    let room = |s: usize, c: usize| errors[s].as_ref().map_or((0.0, 0.0), |all| all[c]);
    if chart.kind.is_stacked() {
        for c in 0..nc {
            let (mut pos, mut neg) = (0.0, 0.0);
            for (s, row) in values.iter().enumerate() {
                if !series(s) {
                    continue;
                }
                if let Some(v) = row[c] {
                    let sum = if v >= 0.0 { &mut pos } else { &mut neg };
                    *sum += v;
                    let (up, down) = room(s, c);
                    hi = hi.max(*sum + up);
                    lo = lo.min(*sum - down);
                }
            }
            lo = lo.min(neg);
            hi = hi.max(pos);
        }
    } else {
        for (s, row) in values.iter().enumerate() {
            if !series(s) {
                continue;
            }
            for (c, v) in row.iter().enumerate() {
                if let Some(v) = v {
                    let (up, down) = room(s, c);
                    hi = hi.max(v + up);
                    lo = lo.min(v - down);
                }
            }
        }
    }
    if !lo.is_finite() || !hi.is_finite() {
        (0.0, 1.0)
    } else {
        (lo, hi)
    }
}

/// The 3D offset of the depth of the bars: up, and to the right, or to the
/// left when the chart is seen from its left (T129).
fn depth_offset(chart: &Chart, bar: f32) -> (f32, f32) {
    if !chart.three_d {
        return (0.0, 0.0);
    }
    let d = bar * f32::from(chart.scene.depth) / 100.0;
    let yaw = f32::from(chart.scene.yaw).to_radians();
    // A file can have any angle: from below, a box would be inside out.
    let pitch = f32::from(chart.scene.pitch.max(0)).to_radians();
    (d * yaw.sin(), -d * pitch.sin())
}

/// Puts the boxes of a chart in 3D one over the other as they are seen: each
/// covers the side of the one before it. A box has the index of its first mark
/// and its place in that order.
fn back_to_front(marks: &mut Vec<Mark>, boxes: &[(usize, (f32, f32))]) {
    let mut own: Vec<((f32, f32), Vec<Mark>)> = Vec::new();
    for &(start, place) in boxes.iter().rev() {
        own.push((place, marks.split_off(start)));
    }
    own.reverse();
    own.sort_by(|(a, _), (b, _)| a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1)));
    marks.extend(own.into_iter().flat_map(|(_, marks)| marks));
}

/// How the top and the side of what a chart in 3D draws change its color.
type Shades = (fn(Rgba) -> Rgba, fn(Rgba) -> Rgba);

/// The faces of a chart in 3D in the light of its scene (T129).
fn faces(chart: &Chart) -> Shades {
    /// A color halfway to a changed one.
    fn half(c: Rgba, changed: Rgba) -> Rgba {
        let mix = |a: u8, b: u8| ((u16::from(a) + u16::from(b)) / 2) as u8;
        Rgba {
            a: c.a,
            ..Rgba::rgb(
                mix(c.r, changed.r),
                mix(c.g, changed.g),
                mix(c.b, changed.b),
            )
        }
    }
    match chart.scene.lighting {
        Lighting::Default => (lighter, darker),
        Lighting::SoftLight => (|c| half(c, lighter(c)), |c| half(c, darker(c))),
        Lighting::SoftFill => (lighter, |c| half(c, half(c, darker(c)))),
        Lighting::Center => (|c| c, |c| c),
        Lighting::CenterRight => (|c| half(c, lighter(c)), lighter),
        Lighting::CenterLeft => (lighter, |c| darker(darker(c))),
        Lighting::Glossy => (|c| lighter(lighter(c)), darker),
    }
}

/// The light on the front of a bar that shines, along it.
fn shine(cx: &mut Ctx<'_>, (x, y, w, h): (f32, f32, f32, f32)) {
    if cx.chart.scene.lighting == Lighting::Glossy {
        let band = if cx.chart.kind.is_horizontal() {
            rect(x, y + h * 0.15, w, h * 0.25)
        } else {
            rect(x + w * 0.15, y, w * 0.25, h)
        };
        cx.shape(band, Some(SeriesFill::Color(SHINE)), None, 1.0, None);
    }
}

/// The light on what shines.
const SHINE: Rgba = Rgba {
    a: 90,
    ..Rgba::WHITE
};

/// A box with its depth, as the bars of 3D charts: the front, the top
/// and the side, lit as the scene says.
#[allow(clippy::too_many_arguments)]
fn prism(
    cx: &mut Ctx<'_>,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    d: (f32, f32),
    style: &SeriesStyle,
    s: usize,
    c: usize,
) {
    let fill = &style.fill;
    let opacity = f32::from(style.opacity) / 100.0;
    let (top_shade, side_shade) = faces(cx.chart);
    let side = if d.0 < 0.0 { x } else { x + w };
    cx.shape(
        polygon(&[
            (x, y),
            (x + d.0, y + d.1),
            (x + w + d.0, y + d.1),
            (x + w, y),
        ]),
        Some(shade(fill, top_shade)),
        None,
        opacity,
        None,
    );
    cx.shape(
        polygon(&[
            (side, y),
            (side + d.0, y + d.1),
            (side + d.0, y + h + d.1),
            (side, y + h),
        ]),
        Some(shade(fill, side_shade)),
        None,
        opacity,
        None,
    );
    cx.shape(
        rect(x, y, w, h),
        Some(fill.clone()),
        stroke_of(cx.chart.outline(style)),
        opacity,
        style.cast(),
    );
    shine(cx, (x, y, w, h));
    // Beveled edges: the front catches the light on its top and left and
    // falls in shadow on its bottom and right (W145).
    if cx.chart.scene.bevel && w > 2.0 && h > 2.0 {
        let b = (w.min(h) * 0.12).clamp(0.5, 3.0);
        let color = style.color();
        cx.shape(
            polygon(&[
                (x, y + h),
                (x, y),
                (x + w, y),
                (x + w - b, y + b),
                (x + b, y + b),
                (x + b, y + h - b),
            ]),
            Some(SeriesFill::Color(lighter(lighter(color)))),
            None,
            opacity * 0.8,
            None,
        );
        cx.shape(
            polygon(&[
                (x + w, y),
                (x + w, y + h),
                (x, y + h),
                (x + b, y + h - b),
                (x + w - b, y + h - b),
                (x + w - b, y + b),
            ]),
            Some(SeriesFill::Color(darker(color))),
            None,
            opacity * 0.8,
            None,
        );
    }
    cx.out.hits.push(Hit {
        series: s,
        category: Some(c),
        rect: (x + d.0.min(0.0), y + d.1, w + d.0.abs(), h - d.1),
    });
}

/// A quarter of an ellipse round a centre, from the angle `from` to the
/// next quarter, as a cubic curve (angles in quarters, 0 at the right,
/// 1 below, 2 at the left, 3 above).
fn quarter(c: (f32, f32), r: (f32, f32), from: u8, back: bool) -> PathOp {
    const K: f32 = 0.552_284_8;
    let at = |q: u8| -> (f32, f32) {
        match q % 4 {
            0 => (c.0 + r.0, c.1),
            1 => (c.0, c.1 + r.1),
            2 => (c.0 - r.0, c.1),
            _ => (c.0, c.1 - r.1),
        }
    };
    // The way a point of a quarter leaves it, along the ellipse.
    let tangent = |q: u8| -> (f32, f32) {
        match q % 4 {
            0 => (0.0, r.1),
            1 => (-r.0, 0.0),
            2 => (0.0, -r.1),
            _ => (r.0, 0.0),
        }
    };
    let (p, q) = if back {
        (from, (from + 3) % 4)
    } else {
        (from, (from + 1) % 4)
    };
    let sign = if back { -1.0 } else { 1.0 };
    let (a, b) = (at(p), at(q));
    let (ta, tb) = (tangent(p), tangent(q));
    PathOp::Curve(
        a.0 + sign * K * ta.0,
        a.1 + sign * K * ta.1,
        b.0 - sign * K * tb.0,
        b.1 - sign * K * tb.1,
        b.0,
        b.1,
    )
}

/// An ellipse round a centre.
fn ellipse(c: (f32, f32), r: (f32, f32)) -> Vec<PathOp> {
    let mut path = vec![PathOp::Move(c.0 + r.0, c.1)];
    path.extend((0..4).map(|q| quarter(c, r, q, false)));
    path.push(PathOp::Close);
    path
}

/// A column or bar of a 3D chart as a cylinder (B-086): round along its
/// length, in the room the box of its depth would take, with its end
/// lit as the top of a box and the far half of its side in shade.
#[allow(clippy::too_many_arguments)]
fn cylinder(
    cx: &mut Ctx<'_>,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    d: (f32, f32),
    horizontal: bool,
    style: &SeriesStyle,
    s: usize,
    c: usize,
) {
    let fill = &style.fill;
    let opacity = f32::from(style.opacity) / 100.0;
    let (end_shade, side_shade) = faces(cx.chart);
    // The ends are ellipses across the length, as wide as the bar and
    // its depth together.
    let (body, shaded, end) = if horizontal {
        let r = ((d.0.abs() / 2.0).max(1.0), (h - d.1) / 2.0);
        let cy = y + h / 2.0 + d.1 / 2.0;
        let (a, b) = ((x + d.0 / 2.0, cy), (x + w + d.0 / 2.0, cy));
        let mut body = vec![PathOp::Move(a.0, cy - r.1), PathOp::Line(b.0, cy - r.1)];
        body.extend([quarter(b, r, 3, false), quarter(b, r, 0, false)]);
        body.push(PathOp::Line(a.0, cy + r.1));
        body.extend([quarter(a, r, 1, false), quarter(a, r, 2, false)]);
        body.push(PathOp::Close);
        // The lower half, away from the light.
        let mut shaded = vec![PathOp::Move(a.0 - r.0, cy), PathOp::Line(b.0 + r.0, cy)];
        shaded.push(quarter(b, r, 0, false));
        shaded.push(PathOp::Line(a.0, cy + r.1));
        shaded.push(quarter(a, r, 1, false));
        shaded.push(PathOp::Close);
        (body, shaded, ellipse(if d.0 < 0.0 { a } else { b }, r))
    } else {
        let r = ((w + d.0.abs()) / 2.0, (-d.1 / 2.0).max(1.0));
        let cxm = x + w / 2.0 + d.0 / 2.0;
        let (top, bottom) = ((cxm, y + d.1 / 2.0), (cxm, y + h + d.1 / 2.0));
        let mut body = vec![
            PathOp::Move(cxm - r.0, top.1),
            PathOp::Line(cxm - r.0, bottom.1),
        ];
        body.extend([quarter(bottom, r, 2, true), quarter(bottom, r, 1, true)]);
        body.push(PathOp::Line(cxm + r.0, top.1));
        body.extend([quarter(top, r, 0, true), quarter(top, r, 3, true)]);
        body.push(PathOp::Close);
        // The right half, away from the light.
        let mut shaded = vec![
            PathOp::Move(cxm, top.1 - r.1),
            PathOp::Line(cxm, bottom.1 + r.1),
        ];
        shaded.push(quarter(bottom, r, 1, true));
        shaded.push(PathOp::Line(cxm + r.0, top.1));
        shaded.push(quarter(top, r, 0, true));
        shaded.push(PathOp::Close);
        (body, shaded, ellipse(top, r))
    };
    cx.shape(
        body,
        Some(fill.clone()),
        stroke_of(cx.chart.outline(style)),
        opacity,
        style.cast(),
    );
    cx.shape(
        shaded,
        Some(shade(fill, side_shade)),
        None,
        opacity * 0.6,
        None,
    );
    // On the round of the body, which is behind the front of a box.
    shine(cx, (x + d.0 / 2.0, y + d.1 / 2.0, w, h));
    cx.shape(
        end,
        Some(shade(fill, end_shade)),
        stroke_of(cx.chart.outline(style)),
        opacity,
        None,
    );
    cx.out.hits.push(Hit {
        series: s,
        category: Some(c),
        rect: (x + d.0.min(0.0), y + d.1, w + d.0.abs(), h - d.1),
    });
}

/// How a line of the look of a series is drawn.
fn stroke_of(line: Option<Border>) -> Option<(f32, Rgba, Vec<f32>)> {
    line.map(|line| {
        let width = line.width as f32 / 1000.0;
        (width, line.color, line.style.dashes(width))
    })
}

/// The mark of a point of a series, which an area has apart.
fn symbol(cx: &mut Ctx<'_>, style: &SeriesStyle, kind: Symbol, x: f32, y: f32) {
    let size = f32::from(style.mark_size());
    let fill = style.symbol_fill.clone();
    let r = size / 2.0;
    let path = match kind {
        Symbol::None => return,
        Symbol::Circle => circle(x, y, r),
        Symbol::Square => rect(x - r, y - r, size, size),
        Symbol::Triangle => polygon(&[(x, y - r), (x + r, y + r), (x - r, y + r)]),
        Symbol::Diamond => polygon(&[(x, y - r), (x + r, y), (x, y + r), (x - r, y)]),
        Symbol::InvertedTriangle => polygon(&[(x, y + r), (x - r, y - r), (x + r, y - r)]),
    };
    cx.shape(
        path,
        Some(fill.unwrap_or(SeriesFill::Color(style.color()))),
        stroke_of(style.symbol_stroke),
        1.0,
        style.cast(),
    );
}

/// The room the labels of a value axis take from the plot on a side of
/// it, written at their angle (B-087).
fn axis_label_width(cx: &Ctx<'_>, id: AxisId, range: &Range, side: Side) -> f32 {
    let Some(axis) = cx.chart.values_on(id).filter(|axis| axis.labels) else {
        return 0.0;
    };
    let texts: Vec<String> = range
        .ticks()
        .iter()
        .map(|v| axis_text(cx, axis, *v))
        .collect();
    label_room(cx, ChartPart::Axis(id), &texts, value_angle(cx, axis), side)
}

/// The values between two ticks of an axis where its minor gridlines go,
/// so many between each two (B-087); none on a logarithmic scale.
fn minor_values(r: &Range, steps: u8) -> Vec<f64> {
    if r.log {
        return Vec::new();
    }
    let n = steps.clamp(1, 9);
    r.ticks()
        .windows(2)
        .flat_map(|t| (1..=n).map(move |k| t[0] + (t[1] - t[0]) * f64::from(k) / f64::from(n + 1)))
        .collect()
}

/// Which side of the plot labels of an axis go on.
#[derive(Clone, Copy, PartialEq)]
enum Side {
    Below,
    Left,
    Right,
}

/// The angle labels are written at, in degrees from -90 to 90 (B-087).
fn label_angle(angle: i16) -> f32 {
    f32::from(angle.clamp(-90, 90))
}

/// The angle of the labels of an axis of values, which are level in 3D.
fn value_angle(cx: &Ctx<'_>, axis: &ValueAxis) -> i16 {
    if cx.chart.three_d {
        0
    } else {
        axis.label_angle
    }
}

/// How much room labels of an axis take out from the plot, across the
/// axis, written at an angle (B-087): their height below it, their width
/// beside it.
fn label_room(cx: &Ctx<'_>, part: ChartPart, texts: &[String], angle: i16, side: Side) -> f32 {
    let s = cx.scaled(part, cx.size);
    let a = label_angle(angle).to_radians();
    let widest = texts
        .iter()
        .map(|t| cx.width_in(part, t, cx.size))
        .fold(0.0, f32::max);
    match side {
        Side::Below if a == 0.0 => s * 1.3,
        Side::Below => widest * a.sin().abs() + s * a.cos().abs() + 6.0,
        _ if a == 0.0 => widest + 4.0,
        _ => widest * a.cos().abs() + s * a.sin().abs() + 6.0,
    }
}

/// Narrows the plot, from `x0` and of width `w`, so that labels turned
/// below it stay in the area of the chart (B-087): written up to the
/// right they reach left of their tick as far as `widest * cos`, down to
/// the right they reach as far right.
fn keep_turned_labels_in(
    cx: &Ctx<'_>,
    part: ChartPart,
    texts: &[String],
    angle: i16,
    area: (f32, f32, f32, f32),
    x0: &mut f32,
    w: &mut f32,
) {
    let a = label_angle(angle).to_radians();
    if a == 0.0 {
        return;
    }
    let widest = texts
        .iter()
        .map(|t| cx.width_in(part, t, cx.size))
        .fold(0.0, f32::max);
    let reach = widest * a.cos();
    if a > 0.0 {
        let extra = (reach - (*x0 - area.0)).max(0.0);
        *x0 += extra;
        *w -= extra;
    } else {
        let extra = (reach - (area.0 + area.2 - (*x0 + *w))).max(0.0);
        *w -= extra;
    }
}

/// A label of an axis at a point of it, written at an angle (B-087):
/// level labels sit centred below it or ended beside it, as before; a
/// label turned below ends at the point, with its middle on it, and one
/// turned beside the axis is centred on the point, as far out as it
/// takes.
#[allow(clippy::too_many_arguments)]
fn axis_label(
    cx: &mut Ctx<'_>,
    part: ChartPart,
    at: (f32, f32),
    side: Side,
    text: String,
    angle: i16,
) {
    let size = cx.size;
    let s = cx.scaled(part, size);
    let deg = label_angle(angle);
    let (x, y, align) = match side {
        Side::Below if deg == 0.0 => (at.0, at.1 + s * 1.1, Align::Middle),
        Side::Left if deg == 0.0 => (at.0 - 4.0, at.1 + s * 0.35, Align::End),
        Side::Right if deg == 0.0 => (at.0 + 4.0, at.1 + s * 0.35, Align::Start),
        _ => {
            // The baseline sits off the middle of the letters by a third
            // of their size, across the line they are written along.
            let a = deg.to_radians();
            // Beside the axis, the middle of the label is half as far out
            // as the label is wide, turned.
            let half = (cx.width_in(part, &text, size) * a.cos().abs() + s * a.sin().abs()) / 2.0;
            let (tx, ty, align) = match side {
                Side::Below if deg < 0.0 => (at.0, at.1 + 4.0, Align::Start),
                Side::Below => (at.0, at.1 + 4.0, Align::End),
                Side::Left => (at.0 - 4.0 - half, at.1, Align::Middle),
                Side::Right => (at.0 + 4.0 + half, at.1, Align::Middle),
            };
            (tx + s * 0.35 * a.sin(), ty + s * 0.35 * a.cos(), align)
        }
    };
    cx.text_in(part, x, y, text, size, align, deg, false);
}

fn axis_text(cx: &Ctx<'_>, axis: &ValueAxis, v: f64) -> String {
    if axis.scale != Scale::Percent {
        return cx.number(&axis.number, v);
    }
    let mut s = cx.part_of_whole(&axis.number, v);
    if axis.number.suffix.is_empty() && !matches!(axis.number.format, Some(Format::Percent { .. }))
    {
        s.push('%');
    }
    s
}

/// How many categories go from one label of the axis to the next so that
/// none covers another, each `apart` from the next along the axis (T121).
fn label_step(cx: &Ctx<'_>, texts: &[String], angle: i16, side: Side, apart: f32) -> usize {
    let part = ChartPart::Axis(AxisId::Category);
    let tall = cx.scaled(part, cx.size);
    let widest = texts
        .iter()
        .map(|t| cx.width_in(part, t, cx.size))
        .fold(0.0, f32::max);
    let a = label_angle(angle).to_radians();
    // Along the axis a label takes its width or, turned enough, the height
    // of its line.
    let (along, across) = match side {
        Side::Below => (a.cos().abs(), a.sin().abs()),
        _ => (a.sin().abs(), a.cos().abs()),
    };
    let takes = (widest * along + tall * across + tall * 0.3).min(if across > 0.01 {
        tall * 1.2 / across
    } else {
        f32::MAX
    });
    let step = (takes / apart).ceil();
    if step.is_finite() {
        (step as usize).max(1)
    } else {
        1
    }
}

/// Where a category of a large chart goes among those that are kept of it, or
/// between two of them.
pub(crate) fn place_among(kept: &[usize], category: f64) -> f64 {
    let after = kept.partition_point(|c| (*c as f64) < category);
    let at = |i: usize| kept.get(i).map(|c| *c as f64);
    let before = after.checked_sub(1).and_then(|i| Some((i as f64, at(i)?)));
    match (before, at(after)) {
        (Some((i, from)), Some(to)) => i + (category - from) / (to - from),
        (Some((i, from)), None) => i + (category - from).min(0.5),
        (None, _) => 0.0,
    }
}

#[allow(clippy::too_many_lines)]
fn cartesian(cx: &mut Ctx<'_>, area: (f32, f32, f32, f32)) {
    let chart = cx.chart;
    let size = cx.size;
    // The sizes of the names of the axes (B-013, T121).
    let of_name = |cx: &Ctx<'_>, axis| cx.scaled(ChartPart::AxisName(axis), size);
    let v_name = of_name(cx, AxisId::Value);
    let c_name = of_name(cx, AxisId::Category);
    let ns = chart.series_count();
    let nc = chart.category_count().max(1);
    let horizontal = chart.kind.is_horizontal();
    let two_axes = chart.kind == ChartKind::TwoAxis;
    let values = series_values(chart);
    let on_y2 = |s: usize| chart.on_second_axis(s);
    let kind_of = |s: usize| chart.drawn_as(s);
    // The axes span the values of every data set (W141).
    let all = series_values(cx.full);
    // What is computed from the values of a large chart is of all of them.
    let kept = cx.kept.clone();
    let (whole, whole_values) = if kept.is_some() {
        (cx.full, &all)
    } else {
        (chart, &values)
    };
    let r1 = category_range(cx.full, &all, AxisId::Value);
    let r2 = two_axes.then(|| category_range(cx.full, &all, AxisId::Second));
    // Room for the labels and titles of the axes.
    let (mut x0, mut y0, mut w, mut h) = area;
    let cat_labels: Vec<String> = (0..nc).map(|c| chart.category_name(c).to_owned()).collect();
    let (v_line, c_line) = (v_name * 1.3, c_name * 1.3);
    if let Some(t) = &chart.value_axis.title {
        if horizontal {
            h -= v_line;
            cx.text_in(
                ChartPart::AxisName(AxisId::Value),
                x0 + w / 2.0,
                y0 + h + v_line - 2.0,
                t.clone(),
                size,
                Align::Middle,
                0.0,
                false,
            );
        } else {
            cx.text_in(
                ChartPart::AxisName(AxisId::Value),
                x0 + v_name,
                y0 + h / 2.0,
                t.clone(),
                size,
                Align::Middle,
                90.0,
                false,
            );
            x0 += v_line;
            w -= v_line;
        }
    }
    if let Some(t) = &chart.category_axis.title {
        if horizontal {
            cx.text_in(
                ChartPart::AxisName(AxisId::Category),
                x0 + c_name,
                y0 + h / 2.0,
                t.clone(),
                size,
                Align::Middle,
                90.0,
                false,
            );
            x0 += c_line;
            w -= c_line;
        } else {
            h -= c_line;
            cx.text_in(
                ChartPart::AxisName(AxisId::Category),
                x0 + w / 2.0,
                y0 + h + c_line - 2.0,
                t.clone(),
                size,
                Align::Middle,
                0.0,
                false,
            );
        }
    }
    if let (Some(r2), true) = (&r2, two_axes) {
        let lw = axis_label_width(cx, AxisId::Second, r2, Side::Right);
        w -= lw;
        if let Some(t) = &chart.value_axis2.title {
            cx.text_in(
                ChartPart::AxisName(AxisId::Second),
                x0 + w + lw - 2.0,
                y0 + h / 2.0,
                t.clone(),
                size,
                Align::Middle,
                -90.0,
                false,
            );
            w -= of_name(cx, AxisId::Second) * 1.3;
        }
    }
    let (value_side, cat_side) = if horizontal {
        (Side::Below, Side::Left)
    } else {
        (Side::Left, Side::Below)
    };
    let value_label_w = axis_label_width(cx, AxisId::Value, &r1, value_side);
    let ca = &chart.category_axis;
    let stacked = chart.kind.is_stacked();
    let column_series: Vec<usize> = (0..ns)
        .filter(|s| kind_of(*s) == SeriesKind::Column)
        .collect();
    let bars = chart.bars_side_by_side();
    let gap = f32::from(chart.bar_gap) / 100.0;
    let set_gap = f32::from(chart.set_gap) / 100.0;
    let bar_in = |along: f32| along / (bars as f32 + gap * (bars as f32 - 1.0) + set_gap);
    // The sums of stacks have room past the end of the axis.
    let sums = chart.summary.as_ref().filter(|_| stacked);
    let sum_of = |c: usize| {
        let own: Vec<f64> = (0..ns).filter_map(|s| chart.value(s, c)).collect();
        let sums = sums.filter(|_| !own.is_empty())?;
        Some(cx.number(&sums.number, own.iter().sum()))
    };
    let sum_texts: Vec<Option<String>> = (0..nc).map(sum_of).collect();
    if let Some(sums) = sums {
        let offset = f32::from(sums.offset).max(0.0);
        if horizontal {
            let widest = sum_texts
                .iter()
                .flatten()
                .map(|t| cx.width_in(ChartPart::Summary, t, size * 0.9))
                .fold(0.0, f32::max);
            w -= widest + 6.0 + offset;
        } else {
            let room = cx.scaled(ChartPart::Summary, size) * 1.2 + offset;
            y0 += room;
            h -= room;
        }
    }
    // The names of the series, at the foot of their bars, are level where
    // the bars are wide enough for them.
    let foot: Vec<String> = if ca.series_names && !stacked {
        column_series
            .iter()
            .map(|s| chart.series_name(*s).to_owned())
            .collect()
    } else {
        Vec::new()
    };
    let foot_widest = foot
        .iter()
        .map(|t| cx.width_in(ChartPart::Axis(AxisId::Category), t, size))
        .fold(0.0, f32::max);
    let foot_angle = if horizontal || foot_widest <= bar_in((w - value_label_w) / nc as f32) {
        0
    } else {
        90
    };
    let foot_room = if foot.is_empty() {
        0.0
    } else {
        label_room(
            cx,
            ChartPart::Axis(AxisId::Category),
            &foot,
            foot_angle,
            cat_side,
        )
    };
    // The value axis of a chart in 3D can be at its right.
    let to_right = chart.three_d && !horizontal && chart.value_axis.side == AxisSide::Right;
    let cat_label_w = if ca.labels {
        label_room(
            cx,
            ChartPart::Axis(AxisId::Category),
            &cat_labels,
            ca.label_angle,
            cat_side,
        ) + 2.0
    } else {
        0.0
    };
    if horizontal {
        x0 += cat_label_w + foot_room;
        w -= cat_label_w + foot_room;
        h -= value_label_w;
        if chart.value_axis.labels {
            let texts: Vec<String> = r1
                .ticks()
                .iter()
                .map(|v| axis_text(cx, &chart.value_axis, *v))
                .collect();
            let (part, angle) = (
                ChartPart::Axis(AxisId::Value),
                value_angle(cx, &chart.value_axis),
            );
            keep_turned_labels_in(cx, part, &texts, angle, area, &mut x0, &mut w);
        }
    } else {
        if !to_right {
            x0 += value_label_w;
        }
        w -= value_label_w;
        h -= foot_room;
        if ca.labels {
            h -= label_room(
                cx,
                ChartPart::Axis(AxisId::Category),
                &cat_labels,
                ca.label_angle,
                cat_side,
            );
            let (part, angle) = (ChartPart::Axis(AxisId::Category), ca.label_angle);
            keep_turned_labels_in(cx, part, &cat_labels, angle, area, &mut x0, &mut w);
        }
    }
    // Room for the depth of 3D bars.
    let probe_bar = if horizontal { h } else { w } / nc as f32 / 2.0;
    let d = depth_offset(chart, probe_bar.min(40.0));
    w -= d.0.abs();
    // The depth goes past the left of the front, or past its right.
    let (left, right) = (d.0.min(0.0), d.0.max(0.0));
    x0 -= left;
    y0 -= d.1;
    h += d.1;
    if w <= 4.0 || h <= 4.0 {
        return;
    }
    // Where a value sits along the value axis, from the plot's origin.
    let pos = |r: &Range, v: f64| -> f32 {
        let f = r.fraction(v).clamp(-0.05, 1.05);
        if horizontal {
            x0 + f * w
        } else {
            y0 + h - f * h
        }
    };
    if !chart.three_d {
        cx.background((x0, y0, w, h));
    }
    // Gridlines and labels of the value axes.
    for (ri, (r, id, axis)) in [
        (Some(&r1), AxisId::Value, &chart.value_axis),
        (r2.as_ref(), AxisId::Second, &chart.value_axis2),
    ]
    .into_iter()
    .enumerate()
    {
        let Some(r) = r else { continue };
        let at_right = ri == 1 || to_right;
        let ticks = r.ticks();
        // An axis of values in 3D has its labels and its gridlines alone.
        if axis.minor_gridlines && ri == 0 && !chart.three_d {
            for m in minor_values(r, axis.minor_steps) {
                let p = pos(r, m);
                let (a, b) = if horizontal {
                    ((p, y0), (p, y0 + h))
                } else {
                    ((x0, p), (x0 + w, p))
                };
                let (a, b) = ((a.0 + d.0, a.1 + d.1), (b.0 + d.0, b.1 + d.1));
                cx.grid_line(a, b, &axis.minor_grid);
            }
        }
        for (i, t) in ticks.iter().enumerate() {
            let p = pos(r, *t);
            if axis.gridlines && ri == 0 {
                let (a, b) = if horizontal {
                    ((p, y0), (p, y0 + h))
                } else {
                    ((x0, p), (x0 + w, p))
                };
                if chart.three_d {
                    // Along the side in sight.
                    let near = if d.0 < 0.0 && !horizontal { b } else { a };
                    cx.grid_line(near, (near.0 + d.0, near.1 + d.1), &axis.grid);
                }
                let (a, b) = ((a.0 + d.0, a.1 + d.1), (b.0 + d.0, b.1 + d.1));
                cx.grid_line(a, b, &axis.grid);
            }
            if axis.labels && (i > 0 || axis.min_label) {
                let text = axis_text(cx, axis, *t);
                let (at, side) = if horizontal {
                    ((p, y0 + h), Side::Below)
                } else if !at_right {
                    ((x0 + left, p), Side::Left)
                } else {
                    ((x0 + w + right, p), Side::Right)
                };
                let (part, angle) = (ChartPart::Axis(id), value_angle(cx, axis));
                axis_label(cx, part, at, side, text, angle);
            }
        }
        if !chart.three_d {
            cx.value_ticks(axis, r, |v| {
                let p = pos(r, v);
                Some(if horizontal {
                    ((p, y0 + h), (0.0, 1.0))
                } else if at_right {
                    ((x0 + w, p), (1.0, 0.0))
                } else {
                    ((x0, p), (-1.0, 0.0))
                })
            });
        }
        if axis.line && !chart.three_d {
            if horizontal {
                cx.line((x0, y0 + h), (x0 + w, y0 + h), 0.75, AXIS_COLOR);
            } else if !at_right {
                cx.line((x0, y0), (x0, y0 + h), 0.75, AXIS_COLOR);
            } else {
                cx.line((x0 + w, y0), (x0 + w, y0 + h), 0.75, AXIS_COLOR);
            }
        }
    }
    // The category axis.
    let cat_len = if horizontal { h } else { w };
    let cat_w = cat_len / nc as f32;
    let cat_center = |c: usize| -> f32 {
        if horizontal {
            y0 + cat_w * (c as f32 + 0.5)
        } else {
            x0 + cat_w * (c as f32 + 0.5)
        }
    };
    let base = pos(
        &r1,
        if r1.log {
            r1.min
        } else {
            0.0f64.clamp(r1.min, r1.max)
        },
    );
    if ca.line {
        if horizontal {
            cx.line((base, y0), (base, y0 + h), 0.75, AXIS_COLOR);
        } else {
            cx.line((x0, base), (x0 + w, base), 0.75, AXIS_COLOR);
        }
    }
    let every = if ca.fit {
        label_step(cx, &cat_labels, ca.label_angle, cat_side, cat_w)
    } else {
        // An interval counts the categories of the whole chart.
        (usize::from(ca.every) * nc / whole.category_count().max(1)).max(1)
    };
    #[allow(clippy::needless_range_loop)]
    for c in 0..nc {
        if ca.gridlines && c > 0 {
            let p = if horizontal {
                y0 + cat_w * c as f32
            } else {
                x0 + cat_w * c as f32
            };
            let (a, b) = if horizontal {
                ((x0, p), (x0 + w, p))
            } else {
                ((p, y0), (p, y0 + h))
            };
            cx.grid_line(a, b, &ca.grid);
        }
        if ca.ticks {
            let p = if horizontal {
                y0 + cat_w * c as f32
            } else {
                x0 + cat_w * c as f32
            };
            let (at, out) = if horizontal {
                ((x0, p), (-1.0, 0.0))
            } else {
                ((p, y0 + h), (0.0, 1.0))
            };
            cx.tick(at, out, ca.tick_place);
        }
        // The last one takes the place of one too near to it.
        let shown = if ca.last && ca.fit {
            c == nc - 1 || (c % every == 0 && nc - 1 - c >= every)
        } else {
            c % every == 0 || (ca.last && c == nc - 1)
        };
        if ca.labels && shown {
            let p = cat_center(c);
            let at = if horizontal {
                (x0 + left - foot_room, p)
            } else {
                (p, y0 + h + foot_room)
            };
            let text = cat_labels[c].clone();
            axis_label(
                cx,
                ChartPart::Axis(AxisId::Category),
                at,
                cat_side,
                text,
                ca.label_angle,
            );
        }
    }
    // The series.
    let bar = bar_in(cat_w);
    for c in 0..nc {
        for (k, name) in foot.iter().enumerate() {
            let start = cat_center(c) - cat_w / 2.0 + bar * set_gap / 2.0;
            let p = start + k as f32 * bar * (1.0 + gap) + bar / 2.0;
            let at = if horizontal {
                (x0 + left, p)
            } else {
                (p, y0 + h)
            };
            let part = ChartPart::Axis(AxisId::Category);
            axis_label(cx, part, at, cat_side, name.clone(), foot_angle);
        }
    }
    // The ribbons and the areas of a chart in 3D are one behind the other,
    // the last series at the front.
    let ribbons = chart.three_d && matches!(chart.kind, ChartKind::Line | ChartKind::Area);
    let series_gap = f32::from(chart.series_gap) / 100.0;
    let d = if ribbons {
        let deep = ns.max(1) as f32;
        let whole = deep + series_gap * (deep - 1.0);
        (d.0 / whole, d.1 / whole)
    } else if chart.kind == ChartKind::StackedArea {
        d
    } else {
        depth_offset(chart, bar)
    };
    let lane = |s: usize| {
        let behind = if ribbons {
            (ns - 1 - s) as f32 * (1.0 + series_gap)
        } else {
            0.0
        };
        (d.0 * behind, d.1 * behind)
    };
    let mut pos_stack = vec![0.0f64; nc];
    let mut neg_stack = vec![0.0f64; nc];
    // The series at the outer end of each stack, above and below the axis,
    // whose corners Outside Corners Only rounds (W145).
    let outer = |c: usize, negative: bool| -> Option<usize> {
        column_series
            .iter()
            .rev()
            .copied()
            .find(|s| values[*s][c].is_some_and(|v| (v < 0.0) == negative && v != 0.0))
    };
    // A trendline over the categories, numbered from 1.
    let category_trend =
        |cx: &mut Ctx<'_>, s: usize, trend: &Trendline, style: &SeriesStyle, r: &Range| {
            let pts = (1..)
                .zip(&whole_values[s])
                .filter_map(|(x, v)| Some((f64::from(x), (*v)?)));
            let (xs, ys): (Vec<f64>, Vec<f64>) = pts.unzip();
            trendline(cx, s, trend, style, &xs, &ys, &|x: f64, y: f64| {
                let c = kept
                    .as_ref()
                    .map_or(x - 1.0, |kept| place_among(kept, x - 1.0));
                let along = cat_w * (c as f32 + 0.5);
                if horizontal {
                    (pos(r, y), y0 + along)
                } else {
                    (x0 + along, pos(r, y))
                }
            });
        };
    let mut labels: Vec<Label> = Vec::new();
    // The value labels of stacks as parts of a whole.
    let parts_of_whole = stacked && chart.value_axis.scale == Scale::Percent;
    let value_text = |cx: &Ctx<'_>, style: &SeriesStyle, v: f64| {
        if parts_of_whole {
            cx.part_of_whole(&style.labels.number, v)
        } else {
            cx.number(&style.labels.number, v)
        }
    };
    let draw_order: Vec<usize> = (0..ns).collect();
    if !chart.three_d {
        cx.border((x0, y0, w, h));
    }
    let first = cx.out.marks.len();
    // Areas first, then columns, then lines, so lines stay visible.
    for pass in [SeriesKind::Area, SeriesKind::Column, SeriesKind::Line] {
        let mut area_base: Vec<f64> = vec![0.0; nc];
        let mut boxes: Vec<(usize, (f32, f32))> = Vec::new();
        for &s in &draw_order {
            if kind_of(s) != pass {
                continue;
            }
            cx.element = Some(Element::Series(s));
            let style = chart.style(s);
            let r = if on_y2(s) {
                r2.as_ref().unwrap_or(&r1)
            } else {
                &r1
            };
            let opacity = f32::from(style.opacity) / 100.0;
            let errors = shown_errors(chart, &style).map_or(Vec::new(), |errors| {
                let of_all = stats::error_lengths(&errors.amount, &whole_values[s]);
                match &kept {
                    Some(kept) => kept.iter().map(|c| of_all[*c]).collect(),
                    None => of_all,
                }
            });
            match pass {
                SeriesKind::Column => {
                    let k = column_series.iter().position(|x| *x == s).unwrap_or(0);
                    for c in 0..nc {
                        let Some(v) = values[s][c] else { continue };
                        let start = cat_center(c) - cat_w / 2.0 + bar * set_gap / 2.0;
                        let along = if stacked {
                            start
                        } else {
                            start + k as f32 * bar * (1.0 + gap)
                        };
                        let (from, to) = if stacked {
                            let from = if v >= 0.0 { pos_stack[c] } else { neg_stack[c] };
                            let to = from + v;
                            if v >= 0.0 {
                                pos_stack[c] = to;
                            } else {
                                neg_stack[c] = to;
                            }
                            (from, to)
                        } else {
                            (
                                if r.log {
                                    r.min
                                } else {
                                    0.0f64.clamp(r.min, r.max)
                                },
                                v,
                            )
                        };
                        let (a, b) = (pos(r, from), pos(r, to));
                        let (x, y, bw, bh) = if horizontal {
                            (a.min(b), along, (b - a).abs(), bar)
                        } else {
                            (along, a.min(b), bar, (b - a).abs())
                        };
                        let along = if d.0 < 0.0 { -x } else { x };
                        let place = if horizontal { (-y, along) } else { (along, -y) };
                        boxes.push((cx.out.marks.len(), place));
                        if chart.three_d && chart.scene.bar_shape == BarShape::Cylinder {
                            cylinder(cx, x, y, bw, bh, d, horizontal, &style, s, c);
                        } else if chart.three_d {
                            prism(cx, x, y, bw, bh, d, &style, s, c);
                        } else {
                            let outermost = !stacked || outer(c, v < 0.0) == Some(s);
                            // The end of the value is down or left when the
                            // bar grows that way from its base, as a value
                            // under a fixed minimum of the axis does.
                            let toward = if horizontal { b < a } else { b > a };
                            let corners = bar_corners(chart, bar, toward, horizontal, outermost);
                            cx.shape(
                                rounded_rect(x, y, bw, bh, corners),
                                Some(style.fill.clone()),
                                stroke_of(chart.outline(&style)),
                                opacity,
                                style.cast(),
                            );
                            cx.out.hits.push(Hit {
                                series: s,
                                category: Some(c),
                                rect: (x, y, bw, bh),
                            });
                        }
                        error_bar(
                            cx,
                            &style,
                            (to, errors.get(c)),
                            r,
                            &pos,
                            if horizontal {
                                y + bh / 2.0
                            } else {
                                x + bw / 2.0
                            },
                            horizontal,
                        );
                        if style.labels.show {
                            // Out of a part of a stack is the next one, or
                            // the sum.
                            let place = match style.labels.position {
                                LabelPosition::Outside if stacked => LabelPosition::InsideEnd,
                                place => place,
                            };
                            let (lx, ly, align) = bar_label(
                                place,
                                x,
                                y,
                                bw,
                                bh,
                                v < 0.0,
                                horizontal,
                                cx.scaled(ChartPart::Series(s), size),
                            );
                            labels.push(Label {
                                part: ChartPart::Series(s),
                                at: (lx, ly),
                                lines: vec![value_text(cx, &style, v)],
                                size: size * 0.9,
                                align,
                                fit: style.labels.fit,
                            });
                        }
                    }
                }
                SeriesKind::Line | SeriesKind::Area => {
                    let pts: Vec<(usize, f64)> = (0..nc)
                        .filter_map(|c| values[s][c].map(|v| (c, v)))
                        .collect();
                    if pts.is_empty() {
                        continue;
                    }
                    let to_xy = |c: usize, v: f64| -> (f32, f32) {
                        // Lines and areas are never drawn sideways.
                        (cat_center(c) + lane(s).0, pos(r, v) + lane(s).1)
                    };
                    if pass == SeriesKind::Area {
                        let stacked_area = chart.kind == ChartKind::StackedArea;
                        let top: Vec<(f32, f32)> = pts
                            .iter()
                            .map(|(c, v)| {
                                to_xy(*c, if stacked_area { area_base[*c] + v } else { *v })
                            })
                            .collect();
                        let bottom: Vec<(f32, f32)> = pts
                            .iter()
                            .rev()
                            .map(|(c, _)| {
                                to_xy(
                                    *c,
                                    if stacked_area {
                                        area_base[*c]
                                    } else {
                                        0.0f64.clamp(r.min, r.max)
                                    },
                                )
                            })
                            .collect();
                        let mut poly = top.clone();
                        poly.extend(bottom.iter().copied());
                        if chart.three_d {
                            let back: Vec<(f32, f32)> =
                                poly.iter().map(|p| (p.0 + d.0, p.1 + d.1)).collect();
                            cx.shape(
                                polygon(&back),
                                Some(shade(&style.fill, faces(chart).1)),
                                None,
                                opacity,
                                None,
                            );
                            for win in top.windows(2) {
                                let quad = [
                                    win[0],
                                    win[1],
                                    (win[1].0 + d.0, win[1].1 + d.1),
                                    (win[0].0 + d.0, win[0].1 + d.1),
                                ];
                                cx.shape(
                                    polygon(&quad),
                                    Some(shade(&style.fill, faces(chart).0)),
                                    None,
                                    opacity,
                                    None,
                                );
                            }
                        }
                        cx.shape(
                            polygon(&poly),
                            Some(style.fill.clone()),
                            stroke_of(chart.outline(&style)),
                            opacity,
                            style.cast(),
                        );
                        let xs: Vec<f32> = poly.iter().map(|p| p.0).collect();
                        let ys: Vec<f32> = poly.iter().map(|p| p.1).collect();
                        let (minx, maxx) = (
                            xs.iter().copied().fold(f32::MAX, f32::min),
                            xs.iter().copied().fold(f32::MIN, f32::max),
                        );
                        let (miny, maxy) = (
                            ys.iter().copied().fold(f32::MAX, f32::min),
                            ys.iter().copied().fold(f32::MIN, f32::max),
                        );
                        cx.out.hits.push(Hit {
                            series: s,
                            category: None,
                            rect: (minx, miny, maxx - minx, maxy - miny),
                        });
                        for (x, y) in top.iter().filter(|_| !chart.three_d) {
                            symbol(cx, &style, style.area_symbol, *x, *y);
                        }
                        for (c, v) in &pts {
                            let under = if stacked_area { area_base[*c] } else { 0.0 };
                            let end = (under + v, errors.get(*c));
                            error_bar(cx, &style, end, r, &pos, cat_center(*c), horizontal);
                        }
                        if style.labels.show {
                            for (i, (_, v)) in pts.iter().enumerate() {
                                let lines = vec![value_text(cx, &style, *v)];
                                let part = ChartPart::Series(s);
                                let mut own = style.labels.clone();
                                let mut at = top[i];
                                // In the middle of its part of a stack.
                                if stacked_area && own.place.is_none() {
                                    let under = bottom[pts.len() - 1 - i];
                                    at = ((at.0 + under.0) / 2.0, (at.1 + under.1) / 2.0);
                                    own.place = Some(PointPlace::Middle);
                                }
                                labels.push(cx.point_label(part, &own, at, 5.0, lines));
                            }
                        }
                        if stacked_area {
                            for (c, v) in &pts {
                                area_base[*c] += v;
                            }
                        }
                    } else {
                        let xy: Vec<(f32, f32)> = pts.iter().map(|(c, v)| to_xy(*c, *v)).collect();
                        if chart.three_d {
                            for win in xy.windows(2) {
                                let quad = [
                                    win[0],
                                    win[1],
                                    (win[1].0 + d.0, win[1].1 + d.1),
                                    (win[0].0 + d.0, win[0].1 + d.1),
                                ];
                                // Where it goes down it faces the right, as
                                // the side of a bar.
                                let (top, side) = faces(chart);
                                let down = win[1].1 - win[0].1;
                                let face = if down * d.0 > 0.0 { side } else { top };
                                cx.shape(
                                    polygon(&quad),
                                    Some(shade(&style.fill, face)),
                                    None,
                                    opacity,
                                    None,
                                );
                            }
                        }
                        cx.shape(
                            polyline(&xy, style.curved),
                            None,
                            stroke_of(chart.line(&style)),
                            opacity,
                            style.cast(),
                        );
                        for (i, (c, v)) in pts.iter().enumerate() {
                            // The ribbon of a line in 3D has no marks.
                            if !chart.three_d {
                                symbol(cx, &style, style.symbol, xy[i].0, xy[i].1);
                            }
                            cx.out.hits.push(Hit {
                                series: s,
                                category: Some(*c),
                                rect: (xy[i].0 - 4.0, xy[i].1 - 4.0, 8.0, 8.0),
                            });
                            error_bar(
                                cx,
                                &style,
                                (*v, errors.get(*c)),
                                r,
                                &pos,
                                if horizontal { xy[i].1 } else { xy[i].0 },
                                horizontal,
                            );
                            if style.labels.show {
                                let lines = vec![value_text(cx, &style, *v)];
                                let part = ChartPart::Series(s);
                                labels.push(cx.point_label(part, &style.labels, xy[i], 5.0, lines));
                            }
                        }
                    }
                    if let Some(trend) = &style.trend
                        && chart.kind.has_trendlines()
                        && !chart.three_d
                    {
                        category_trend(cx, s, trend, &style, r);
                    }
                }
            }
            if pass == SeriesKind::Column
                && let Some(trend) = &style.trend
                && chart.kind.has_trendlines()
                && !chart.three_d
            {
                category_trend(cx, s, trend, &style, r);
            }
        }
        if chart.three_d {
            back_to_front(&mut cx.out.marks, &boxes);
        }
    }
    cx.one_shadow(first);
    // The reference lines of the value axes, over the series (W144).
    let right = x0 + w + right;
    for (r, axis, on) in [
        (Some(&r1), AxisId::Value, false),
        (r2.as_ref(), AxisId::Second, true),
    ] {
        let Some(r) = r else { continue };
        let shown = shown_values(whole, whole_values, |s| on_y2(s) == on);
        reference_lines(cx, axis, r, &shown, right, &|v| {
            let p = pos(r, v);
            if horizontal {
                ((p + d.0, y0 + h + d.1), (p + d.0, y0 + d.1))
            } else {
                ((x0 + d.0, p + d.1), (x0 + w + d.0, p + d.1))
            }
        });
    }
    if let Some(sums) = sums {
        let tall = cx.scaled(ChartPart::Summary, size * 0.9);
        let offset = f32::from(sums.offset) + 3.0;
        for (c, text) in sum_texts.into_iter().enumerate() {
            let Some(text) = text else { continue };
            // Areas go down where a value does; bars grow both ways.
            let area = chart.kind == ChartKind::StackedArea;
            let end: f64 = values
                .iter()
                .filter_map(|row| row[c])
                .filter(|v| area || *v > 0.0)
                .sum();
            let (end, across) = (pos(&r1, end), cat_center(c));
            let (at, align) = if horizontal {
                let past = d.0.max(0.0) + offset;
                let at = (end + past, across + d.1 / 2.0 + tall * 0.35);
                (at, Align::Start)
            } else {
                ((across + d.0 / 2.0, end + d.1 - offset), Align::Middle)
            };
            labels.push(Label {
                part: ChartPart::Summary,
                at,
                lines: vec![text],
                size: size * 0.9,
                align,
                fit: false,
            });
        }
    }
    cx.labels(labels);
}

/// The values a value axis shows, which its reference lines are of
/// (W144): those of its series, or the total of each category when they
/// are stacked, as the axis then shows the tops of the stacks.
fn shown_values(
    chart: &Chart,
    values: &[Vec<Option<f64>>],
    series: impl Fn(usize) -> bool,
) -> Vec<f64> {
    let on: Vec<&Vec<Option<f64>>> = values
        .iter()
        .enumerate()
        .filter(|(s, _)| series(*s))
        .map(|(_, row)| row)
        .collect();
    if !chart.kind.is_stacked() {
        return on
            .iter()
            .flat_map(|row| row.iter().flatten().copied())
            .collect();
    }
    (0..chart.category_count())
        .filter_map(|c| {
            let cell: Vec<f64> = on
                .iter()
                .filter_map(|row| row.get(c).copied().flatten())
                .collect();
            (!cell.is_empty()).then(|| cell.iter().sum())
        })
        .collect()
}

/// The values that an axis of a chart shows, which its reference lines are of
/// (W144); the Inspector takes one of them as the value of a line made custom.
/// Those of an interactive chart are of the data set it shows (W141).
pub fn axis_values(chart: &Chart, axis: AxisId) -> Vec<f64> {
    if let Some(c) = chart.shown_data_set() {
        return axis_values(&chart.data_set(c), axis);
    }
    if chart.kind.has_x_values() {
        let points = chart_points(chart);
        let of = |p: &Point| if axis == AxisId::X { p.0 } else { p.1 };
        return points.iter().flatten().map(of).collect();
    }
    let values = series_values(chart);
    let second = axis == AxisId::Second;
    shown_values(chart, &values, |s| chart.on_second_axis(s) == second)
}

/// The least and the greatest value that an axis of values goes to, computed or
/// fixed; none for a chart without it.
pub fn axis_limits(chart: &Chart, axis: AxisId) -> Option<(f64, f64)> {
    if !chart.axes().contains(&axis) {
        return None;
    }
    let values = chart.values_on(axis)?;
    let range = if chart.kind.has_x_values() {
        let of = |p: &Point| if axis == AxisId::X { p.0 } else { p.1 };
        let points = chart_points(chart);
        range_of(values, points.iter().flatten().map(of))
    } else if chart.kind == ChartKind::Radar {
        radar_range(chart)
    } else {
        category_range(chart, &series_values(chart), axis)
    };
    Some((range.min, range.max))
}

/// The range of an axis of the values of points or of spokes, which goes to
/// zero.
fn range_of(axis: &ValueAxis, values: impl Iterator<Item = f64>) -> Range {
    let (lo, hi) = values.fold((f64::INFINITY, f64::NEG_INFINITY), |a, v| {
        (a.0.min(v), a.1.max(v))
    });
    let (lo, hi) = if lo.is_finite() { (lo, hi) } else { (0.0, 1.0) };
    value_range(axis, lo, hi, true)
}

fn radar_range(chart: &Chart) -> Range {
    let values = (0..chart.series_count())
        .flat_map(|s| (0..chart.category_count()).filter_map(move |c| chart.value(s, c)));
    range_of(&chart.value_axis, values)
}

/// The range of the first or of the second axis of the values of a chart of
/// categories, whose values are in `all`.
fn category_range(chart: &Chart, all: &[Vec<Option<f64>>], axis: AxisId) -> Range {
    let second = axis == AxisId::Second;
    let (lo, hi) = axis_extent(chart, all, |s| chart.on_second_axis(s) == second);
    if second {
        return value_range(&chart.value_axis2, lo, hi, true);
    }
    let zero = chart.kind != ChartKind::Line || chart.value_axis.min.is_none();
    value_range(&chart.value_axis, lo, hi, zero)
}

/// The reference lines of an axis across the plot (W144): dashed, from
/// the start to the end that `ends` gives for a value, with the name and
/// the value they show written at the end. A line whose value is outside
/// the axis is not drawn.
#[allow(clippy::too_many_arguments)]
fn reference_lines(
    cx: &mut Ctx<'_>,
    id: AxisId,
    range: &Range,
    shown: &[f64],
    right: f32,
    ends: &dyn Fn(f64) -> ((f32, f32), (f32, f32)),
) {
    let chart = cx.chart;
    let Some(axis) = chart.values_on(id) else {
        return;
    };
    let size = cx.size;
    // A little past the ends, for the rounding of the steps.
    let slack = (range.max - range.min).abs() * 1e-9;
    for (i, line) in axis.reference_lines.iter().enumerate() {
        let Some(v) = line.kind.value(shown) else {
            continue;
        };
        if v < range.min - slack || v > range.max + slack {
            continue;
        }
        let (a, b) = ends(v);
        cx.element = Some(Element::Reference(id, i));
        cx.grid_line(a, b, &line.line);
        cx.element = None;
        let mut caption = Vec::new();
        if line.show_name && !line.name.is_empty() {
            caption.push(line.name.clone());
        }
        if line.show_value {
            caption.push(axis_text(cx, axis, v));
        }
        if caption.is_empty() {
            continue;
        }
        let part = ChartPart::Reference(id, i);
        let tall = cx.scaled(part, size);
        // Above the end of a line across, beside the top of one up: on
        // its right, or on its left when that would run past the plot.
        let caption = caption.join(": ");
        let (x, y, align) = if (a.1 - b.1).abs() < f32::EPSILON {
            (b.0, b.1 - 3.0, Align::End)
        } else if b.0 + 3.0 + cx.width_in(part, &caption, size * 0.9) > right {
            (b.0 - 3.0, b.1 + tall, Align::End)
        } else {
            (b.0 + 3.0, b.1 + tall, Align::Start)
        };
        cx.text_in(part, x, y, caption, size * 0.9, align, 0.0, false);
    }
}

#[allow(clippy::too_many_arguments)]
fn bar_label(
    position: LabelPosition,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    negative: bool,
    horizontal: bool,
    size: f32,
) -> (f32, f32, Align) {
    if horizontal {
        let cy = y + h / 2.0 + size * 0.35;
        let (start, end) = if negative { (x + w, x) } else { (x, x + w) };
        let dir = if negative { -1.0 } else { 1.0 };
        return match position {
            LabelPosition::Outside => (
                end + 3.0 * dir,
                cy,
                if negative { Align::End } else { Align::Start },
            ),
            LabelPosition::InsideEnd => (
                end - 3.0 * dir,
                cy,
                if negative { Align::Start } else { Align::End },
            ),
            LabelPosition::Middle => (x + w / 2.0, cy, Align::Middle),
            LabelPosition::InsideBase => (
                start + 3.0 * dir,
                cy,
                if negative { Align::End } else { Align::Start },
            ),
        };
    }
    let cx = x + w / 2.0;
    let (top, bottom) = if negative { (y + h, y) } else { (y, y + h) };
    match position {
        LabelPosition::Outside if negative => (cx, top + size, Align::Middle),
        LabelPosition::Outside => (cx, top - 3.0, Align::Middle),
        LabelPosition::InsideEnd if negative => (cx, top - 3.0, Align::Middle),
        LabelPosition::InsideEnd => (cx, top + size, Align::Middle),
        LabelPosition::Middle => (cx, y + h / 2.0 + size * 0.35, Align::Middle),
        LabelPosition::InsideBase if negative => (cx, bottom + size, Align::Middle),
        LabelPosition::InsideBase => (cx, bottom - 3.0, Align::Middle),
    }
}

/// From where to where an error bar goes at a value, by how long it is
/// above and below it.
fn reach(errors: &ErrorBars, v: f64, (up, down): (f64, f64)) -> (f64, f64) {
    match errors.direction {
        ErrorDirection::Both => (v - down, v + up),
        ErrorDirection::Positive => (v, v + up),
        ErrorDirection::Negative => (v - down, v),
    }
}

#[allow(clippy::too_many_arguments)]
fn error_bar(
    cx: &mut Ctx<'_>,
    style: &SeriesStyle,
    (v, length): (f64, Option<&(f64, f64)>),
    r: &Range,
    pos: &dyn Fn(&Range, f64) -> f32,
    across: f32,
    horizontal: bool,
) {
    let (Some(errors), Some(length)) = (&style.errors, length) else {
        return;
    };
    let (lo, hi) = reach(errors, v, *length);
    let (a, b) = (pos(r, lo), pos(r, hi));
    let (a, b) = if horizontal {
        ((a, across), (b, across))
    } else {
        ((across, a), (across, b))
    };
    cx.error_line(errors, [a, b], horizontal, false);
}

fn trendline(
    cx: &mut Ctx<'_>,
    s: usize,
    trend: &Trendline,
    style: &SeriesStyle,
    xs: &[f64],
    ys: &[f64],
    place: &dyn Fn(f64, f64) -> (f32, f32),
) {
    let (size, part) = (cx.size, ChartPart::Series(s));
    let mut caption = Vec::new();
    let points: Vec<(f32, f32)> = if let TrendKind::MovingAverage(p) = trend.kind {
        stats::moving_average(xs, ys, p)
            .iter()
            .map(|(x, y)| place(*x, *y))
            .collect()
    } else {
        let Some(fit) = stats::fit(trend.kind, xs, ys) else {
            return;
        };
        if trend.show_equation {
            caption.push(fit.equation(cx.locale.decimal));
        }
        if trend.show_r_squared
            && let Some(r2) = fit.r_squared
        {
            caption.push(format!(
                "R² = {}",
                format!("{r2:.4}").replace('.', &cx.locale.decimal.to_string())
            ));
        }
        let (lo, hi) = (
            xs.iter().copied().fold(f64::MAX, f64::min),
            xs.iter().copied().fold(f64::MIN, f64::max),
        );
        (0..=40)
            .map(|i| lo + (hi - lo) * f64::from(i) / 40.0)
            .map(|x| place(x, fit.at(x)))
            .filter(|p| p.0.is_finite() && p.1.is_finite())
            .collect()
    };
    if !trend.label.is_empty() {
        caption.push(trend.label.clone());
    }
    if let Some(last) = points.last() {
        let mut y = last.1 - size * 0.5;
        for line in caption {
            cx.text_in(part, last.0, y, line, size * 0.85, Align::End, 0.0, false);
            // They are of the line, and not of the value labels.
            if let Some(Mark::Text { element, .. }) = cx.out.marks.last_mut() {
                *element = Some(Element::Trendline(s));
            }
            y -= cx.scaled(part, size);
        }
    }
    let around = cx.element.replace(Element::Trendline(s));
    cx.ruled(
        polyline(&points, false),
        &trend.line(style.color()),
        NO_ENDS,
    );
    cx.element = around;
}

/// A point of a scatter or a bubble chart: x, y, for a bubble the size,
/// and the category it comes from.
type Point = (f64, f64, Option<f64>, usize);

/// The points of each series that a scatter or a bubble chart plots, by
/// [`Chart::point_series`]: a category gives a point when it has all the
/// values the point needs (GRF-18, W141, W142).
fn chart_points(chart: &Chart) -> Vec<Vec<Point>> {
    let nc = chart.category_count();
    chart
        .point_series()
        .iter()
        .map(|ps| {
            (0..nc)
                .filter_map(|c| {
                    let size = match ps.size {
                        Some(s) => Some(chart.value(s, c)?),
                        None => None,
                    };
                    // A hidden negative bubble takes no room on the axes
                    // nor in the scale of the others.
                    if size.is_some_and(|v| v < 0.0) && !chart.bubble.negative {
                        return None;
                    }
                    Some((chart.value(ps.x, c)?, chart.value(ps.y, c)?, size, c))
                })
                .collect()
        })
        .collect()
}

/// The radius of each bubble, in points, by its size: by area or by
/// diameter, the largest at `largest` (W141). A bubble of a negative size
/// gets the radius of its magnitude; [`chart_points`] leaves it out when
/// negatives are hidden.
fn bubble_radii(
    chart: &Chart,
    points: &[Vec<Point>],
    every: &[Vec<Point>],
    largest: f32,
) -> Vec<Vec<Option<f32>>> {
    let top = every
        .iter()
        .flatten()
        .filter_map(|p| p.2)
        .map(f64::abs)
        .filter(|v| v.is_finite())
        .fold(0.0, f64::max);
    points
        .iter()
        .map(|pts| {
            pts.iter()
                .map(|p| {
                    let size = p.2?;
                    if !size.is_finite() || (size < 0.0 && !chart.bubble.negative) {
                        return None;
                    }
                    let part = if top > 0.0 { size.abs() / top } else { 0.0 };
                    let part = if chart.bubble.by_diameter {
                        part
                    } else {
                        part.sqrt()
                    };
                    Some((part as f32 * largest).max(1.0))
                })
                .collect()
        })
        .collect()
}

/// The path of a circle.
fn circle(x: f32, y: f32, r: f32) -> Vec<PathOp> {
    let k = 0.552_284_8 * r;
    vec![
        PathOp::Move(x + r, y),
        PathOp::Curve(x + r, y + k, x + k, y + r, x, y + r),
        PathOp::Curve(x - k, y + r, x - r, y + k, x - r, y),
        PathOp::Curve(x - r, y - k, x - k, y - r, x, y - r),
        PathOp::Curve(x + k, y - r, x + r, y - k, x + r, y),
        PathOp::Close,
    ]
}

/// A scatter chart, or a bubble chart, whose points are circles as big
/// as their sizes (GRF-18, W141).
fn scatter(cx: &mut Ctx<'_>, area: (f32, f32, f32, f32)) {
    let chart = cx.chart;
    let size = cx.size;
    // The sizes of the names of the axes (B-013, T121).
    let v_name = cx.scaled(ChartPart::AxisName(AxisId::Value), size);
    let x_name = cx.scaled(ChartPart::AxisName(AxisId::X), size);
    let bubble = chart.kind == ChartKind::Bubble;
    let plotted = chart.point_series();
    let points = chart_points(chart);
    // The axes and the sizes of bubbles are of every data set (W141).
    let every = chart_points(cx.full);
    let all: Vec<&Point> = every.iter().flatten().collect();
    let rx = range_of(&chart.x_axis, all.iter().map(|p| p.0));
    let ry = range_of(&chart.value_axis, all.iter().map(|p| p.1));
    let (mut x0, y0, mut w, mut h) = area;
    let lw = axis_label_width(cx, AxisId::Value, &ry, Side::Left);
    x0 += lw;
    w -= lw;
    // The labels of x take their room at their angle (B-087).
    let x_texts: Vec<String> = rx
        .ticks()
        .iter()
        .map(|v| axis_text(cx, &chart.x_axis, *v))
        .collect();
    // Labels that are off keep the room of a level line, as before.
    let x_angle = if chart.x_axis.labels {
        chart.x_axis.label_angle
    } else {
        0
    };
    let part = ChartPart::Axis(AxisId::X);
    keep_turned_labels_in(cx, part, &x_texts, x_angle, area, &mut x0, &mut w);
    let x_room = label_room(cx, part, &x_texts, x_angle, Side::Below);
    h -= x_room;
    if let Some(t) = &chart.x_axis.title {
        h -= x_name * 1.3;
        cx.text_in(
            ChartPart::AxisName(AxisId::X),
            x0 + w / 2.0,
            y0 + h + x_room + x_name * 1.2,
            t.clone(),
            size,
            Align::Middle,
            0.0,
            false,
        );
    }
    if let Some(t) = &chart.value_axis.title {
        cx.text_in(
            ChartPart::AxisName(AxisId::Value),
            area.0 + v_name,
            y0 + h / 2.0,
            t.clone(),
            size,
            Align::Middle,
            90.0,
            false,
        );
        x0 += v_name * 1.3;
        w -= v_name * 1.3;
    }
    if w <= 4.0 || h <= 4.0 {
        return;
    }
    // The largest bubble is a sixth of the shorter side at a scale of 100;
    // the values keep that far from the sides, so that no bubble spills
    // over the axes.
    let largest = if bubble {
        w.min(h) / 6.0 * f32::from(chart.bubble.scale.clamp(10, 300)) / 100.0
    } else {
        0.0
    };
    let pad = largest.min(w / 4.0).min(h / 4.0);
    let px = |v: f64| x0 + pad + rx.fraction(v) * (w - 2.0 * pad);
    let py = |v: f64| y0 + h - pad - ry.fraction(v) * (h - 2.0 * pad);
    cx.background((x0, y0, w, h));
    // Minor gridlines go between the steps, as many as Minor Steps says
    // (B-087).
    if chart.value_axis.minor_gridlines {
        for v in minor_values(&ry, chart.value_axis.minor_steps) {
            let look = &chart.value_axis.minor_grid;
            cx.grid_line((x0, py(v)), (x0 + w, py(v)), look);
        }
    }
    if chart.x_axis.minor_gridlines {
        for v in minor_values(&rx, chart.x_axis.minor_steps) {
            cx.grid_line((px(v), y0), (px(v), y0 + h), &chart.x_axis.minor_grid);
        }
    }
    cx.value_ticks(&chart.value_axis, &ry, |v| Some(((x0, py(v)), (-1.0, 0.0))));
    cx.value_ticks(&chart.x_axis, &rx, |v| Some(((px(v), y0 + h), (0.0, 1.0))));
    for (i, t) in ry.ticks().into_iter().enumerate() {
        if chart.value_axis.gridlines {
            cx.grid_line((x0, py(t)), (x0 + w, py(t)), &chart.value_axis.grid);
        }
        if chart.value_axis.labels && (i > 0 || chart.value_axis.min_label) {
            let text = axis_text(cx, &chart.value_axis, t);
            let angle = chart.value_axis.label_angle;
            axis_label(
                cx,
                ChartPart::Axis(AxisId::Value),
                (x0, py(t)),
                Side::Left,
                text,
                angle,
            );
        }
    }
    for (i, t) in rx.ticks().into_iter().enumerate() {
        if chart.x_axis.gridlines {
            cx.grid_line((px(t), y0), (px(t), y0 + h), &chart.x_axis.grid);
        }
        if chart.x_axis.labels && (i > 0 || chart.x_axis.min_label) {
            let text = axis_text(cx, &chart.x_axis, t);
            let angle = chart.x_axis.label_angle;
            let at = (px(t), y0 + h);
            axis_label(cx, ChartPart::Axis(AxisId::X), at, Side::Below, text, angle);
        }
    }
    // The lines of the axes, each as its Axis Line says: Pages 15.4
    // draws that of x and not that of y until they are changed.
    if chart.x_axis.line {
        cx.line((x0, y0 + h), (x0 + w, y0 + h), 0.75, AXIS_COLOR);
    }
    if chart.value_axis.line {
        cx.line((x0, y0), (x0, y0 + h), 0.75, AXIS_COLOR);
    }
    cx.border((x0, y0, w, h));
    let radii = bubble_radii(chart, &points, &every, largest);
    let mut labels = Vec::new();
    for (p, pts) in points.iter().enumerate() {
        cx.element = Some(Element::Series(plotted[p].y));
        // A plotted series takes the look of its series of y values, as
        // the inspector and ODT do.
        let style = chart.style(plotted[p].y);
        let xy: Vec<(f32, f32)> = pts.iter().map(|(x, y, ..)| (px(*x), py(*y))).collect();
        if style.connect && xy.len() > 1 && !bubble {
            let mut sorted = xy.clone();
            sorted.sort_by(|a, b| a.0.total_cmp(&b.0));
            cx.shape(
                polyline(&sorted, style.curved),
                None,
                stroke_of(chart.line(&style)),
                1.0,
                style.cast(),
            );
        }
        // The larger bubbles first, so that the smaller stay in sight.
        let mut order: Vec<usize> = (0..xy.len()).collect();
        if bubble {
            order.sort_by(|a, b| {
                let r = |i: usize| radii[p][i].unwrap_or(0.0);
                r(*b).total_cmp(&r(*a))
            });
        }
        let errors: Vec<_> = [(&style.x_errors, true), (&style.errors, false)]
            .into_iter()
            .filter_map(|(errors, along_x)| {
                let errors: &ErrorBars = errors.as_ref()?;
                let along: Vec<_> = pts
                    .iter()
                    .map(|q| Some(if along_x { q.0 } else { q.1 }))
                    .collect();
                let lengths = stats::error_lengths(&errors.amount, &along);
                Some((errors, lengths, along_x))
            })
            .collect();
        for i in order {
            let (x, y) = xy[i];
            if bubble {
                let Some(r) = radii[p][i] else { continue };
                // A negative size shows as a ring.
                let negative = pts[i].2.is_some_and(|v| v < 0.0);
                let bare = style.stroke.is_none_or(|(width, _)| width == 0);
                let ring = (negative && bare).then(|| (1.5, style.color(), Vec::new()));
                cx.shape(
                    circle(x, y, r),
                    (!negative).then(|| style.fill.clone()),
                    ring.or(stroke_of(chart.outline(&style))),
                    f32::from(style.opacity) / 100.0,
                    style.cast(),
                );
                cx.out.hits.push(Hit {
                    series: p,
                    category: Some(pts[i].3),
                    rect: (x - r, y - r, 2.0 * r, 2.0 * r),
                });
            } else {
                symbol(cx, &style, style.symbol, x, y);
                cx.out.hits.push(Hit {
                    series: p,
                    category: Some(pts[i].3),
                    rect: (x - 4.0, y - 4.0, 8.0, 8.0),
                });
            }
            for (errors, lengths, along_x) in &errors {
                let v = if *along_x { pts[i].0 } else { pts[i].1 };
                let (lo, hi) = reach(errors, v, lengths[i]);
                let (a, b) = if *along_x {
                    ((px(lo), y), (px(hi), y))
                } else {
                    ((x, py(lo)), (x, py(hi)))
                };
                cx.error_line(errors, [a, b], *along_x, *along_x);
            }
            let mut own = style.labels.clone();
            let mut lines = Vec::new();
            if own.series_name {
                lines.push(chart.series_name(plotted[p].y).to_owned());
            }
            if own.show {
                // A bubble tells its size, in its middle; a point its y.
                let value = match (own.value, pts[i].2) {
                    (Some(PointValue::X), _) => pts[i].0,
                    (None | Some(PointValue::Size), Some(size)) => size,
                    _ => pts[i].1,
                };
                lines.push(cx.number(&own.number, value));
            }
            if !lines.is_empty() {
                own.place = own.place.or(bubble.then_some(PointPlace::Middle));
                let reach = radii[p][i].map_or(5.0, |r| r + 2.0);
                let part = ChartPart::Series(plotted[p].y);
                labels.push(cx.point_label(part, &own, (x, y), reach, lines));
            }
        }
        if let Some(trend) = &style.trend
            && chart.kind.has_trendlines()
        {
            let xs: Vec<f64> = pts.iter().map(|q| q.0).collect();
            let ys: Vec<f64> = pts.iter().map(|q| q.1).collect();
            let mut order: Vec<usize> = (0..xs.len()).collect();
            order.sort_by(|a, b| xs[*a].total_cmp(&xs[*b]));
            let xs: Vec<f64> = order.iter().map(|i| xs[*i]).collect();
            let ys: Vec<f64> = order.iter().map(|i| ys[*i]).collect();
            trendline(cx, plotted[p].y, trend, &style, &xs, &ys, &|x, y| {
                (px(x), py(y))
            });
        }
    }
    // The reference lines of both axes, over the points (W144), of the
    // data set shown.
    let ys: Vec<f64> = points.iter().flatten().map(|p| p.1).collect();
    reference_lines(cx, AxisId::Value, &ry, &ys, x0 + w, &|v| {
        ((x0, py(v)), (x0 + w, py(v)))
    });
    let xs: Vec<f64> = points.iter().flatten().map(|p| p.0).collect();
    reference_lines(cx, AxisId::X, &rx, &xs, x0 + w, &|v| {
        ((px(v), y0 + h), (px(v), y0))
    });
    cx.labels(labels);
}

/// A radar chart: a spoke for each category from the center, the grid
/// at the steps of the value axis as polygons or circles, and each series
/// as a closed line through its values, filled lightly (W141).
#[allow(clippy::too_many_lines)]
fn radar(cx: &mut Ctx<'_>, area: (f32, f32, f32, f32)) {
    let chart = cx.chart;
    let size = cx.size;
    // The sizes of the text of the axes (B-013).
    let vs = cx.scaled(ChartPart::Axis(AxisId::Value), size);
    let cs = cx.scaled(ChartPart::Axis(AxisId::Category), size);
    let ns = chart.series_count();
    let nc = chart.category_count();
    let mut labels = Vec::new();
    if nc == 0 {
        return;
    }
    let range = radar_range(chart);
    cx.background(area);
    let (x0, y0, w, h) = area;
    let widest = (0..nc)
        .map(|c| {
            cx.width_in(
                ChartPart::Axis(AxisId::Category),
                chart.category_name(c),
                size,
            )
        })
        .fold(0.0, f32::max);
    // How wide and how tall a name is, written at the angle of the axis.
    let deg = label_angle(chart.category_axis.label_angle);
    let (across, along) = deg.to_radians().sin_cos();
    let turned_size = |w: f32| {
        let (across, along) = (across.abs(), along.abs());
        (w * along + cs * across, w * across + cs * along)
    };
    let (label_w, label_h) = if deg == 0.0 {
        (widest, cs * 1.6)
    } else {
        let (w, h) = turned_size(widest);
        (w, h + cs * 0.6)
    };
    // The radial lines can go past the edge of the grid by a tenth of the
    // radius, and the names of the categories are past them.
    let extended: f32 = if chart.radar.extend { 1.1 } else { 1.0 };
    let names_at = extended.max(1.0 + f32::from(chart.radar.label_distance) / 100.0);
    let r = (w / 2.0 - label_w - 6.0).min(h / 2.0 - label_h) / names_at;
    if r <= 4.0 {
        return;
    }
    let (ccx, ccy) = (x0 + w / 2.0, y0 + h / 2.0);
    // The first spoke points up until the chart is turned, and the others go
    // clockwise.
    let turned = f32::from(chart.radar.rotation).to_radians() - PI / 2.0;
    let angle = |c: usize| turned + 2.0 * PI * c as f32 / nc as f32;
    let at = |c: usize, f: f32| {
        let a = angle(c);
        (ccx + r * f * a.cos(), ccy + r * f * a.sin())
    };
    let axis = &chart.value_axis;
    let grid_at = |f: f32| {
        if chart.radar_circular || nc < 3 {
            circle(ccx, ccy, r * f)
        } else {
            polygon(&(0..nc).map(|c| at(c, f)).collect::<Vec<_>>())
        }
    };
    if axis.minor_gridlines {
        for v in minor_values(&range, axis.minor_steps) {
            let f = range.fraction(v).clamp(0.0, 1.0);
            cx.ruled(grid_at(f), &axis.minor_grid, NO_ENDS);
        }
    }
    // The tick marks go across the first spoke, whose left side is the outside.
    let across_spoke = (angle(0).sin(), -angle(0).cos());
    cx.value_ticks(axis, &range, |v| {
        let f = range.fraction(v).clamp(0.0, 1.0);
        (f > 0.0).then(|| (at(0, f), across_spoke))
    });
    for (i, t) in range.ticks().iter().enumerate() {
        let f = range.fraction(*t).clamp(0.0, 1.0);
        if axis.gridlines && f > 0.0 {
            cx.ruled(grid_at(f), &axis.grid, NO_ENDS);
        }
        if axis.labels && (i > 0 || axis.min_label) {
            // A label turned starts at its place as a level one does.
            let (lx, ly) = at(0, f);
            let (deg, text) = (label_angle(axis.label_angle), axis_text(cx, axis, *t));
            let turn = deg.to_radians();
            cx.text_in(
                ChartPart::Axis(AxisId::Value),
                lx + 3.0 + vs * 0.35 * turn.sin(),
                ly + vs * 0.35 * turn.cos(),
                text,
                size * 0.9,
                Align::Start,
                deg,
                false,
            );
        }
    }
    if axis.line {
        cx.line((ccx, ccy), at(0, 1.0), 0.75, AXIS_COLOR);
    }
    // The spokes and the names of the categories at their ends.
    let ca = &chart.category_axis;
    let every = if ca.fit {
        let apart = 2.0 * PI * r * names_at / nc as f32;
        ((cs * 1.2 / apart).ceil() as usize).max(1)
    } else {
        usize::from(ca.every.max(1))
    };
    for c in 0..nc {
        let a = angle(c);
        if ca.line || ca.gridlines {
            cx.grid_line((ccx, ccy), at(c, extended), &ca.radial);
        }
        if ca.ticks {
            cx.tick(at(c, 1.0), (a.cos(), a.sin()), ca.tick_place);
        }
        if ca.labels && (c % every == 0 || (ca.last && c == nc - 1)) {
            let (lx, ly) = at(c, names_at);
            if deg != 0.0 {
                // The middle of a name turned is as far out as it takes.
                let name = chart.category_name(c);
                let (w, h) =
                    turned_size(cx.width_in(ChartPart::Axis(AxisId::Category), name, size));
                cx.text_in(
                    ChartPart::Axis(AxisId::Category),
                    lx + (4.0 + w / 2.0) * a.cos() + cs * 0.35 * across,
                    ly + (4.0 + h / 2.0) * a.sin() + cs * 0.35 * along,
                    name,
                    size,
                    Align::Middle,
                    deg,
                    false,
                );
                continue;
            }
            let align = if a.cos() > 0.2 {
                Align::Start
            } else if a.cos() < -0.2 {
                Align::End
            } else {
                Align::Middle
            };
            cx.text_in(
                ChartPart::Axis(AxisId::Category),
                lx + 4.0 * a.cos(),
                ly + 4.0 * a.sin() + size * (0.35 + 0.5 * a.sin()),
                chart.category_name(c).to_owned(),
                size,
                align,
                0.0,
                false,
            );
        }
    }
    for s in 0..ns {
        cx.element = Some(Element::Series(s));
        let style = chart.style(s);
        let opacity = f32::from(style.opacity) / 100.0;
        let pts: Vec<(f32, f32)> = (0..nc)
            .map(|c| {
                let f = chart
                    .value(s, c)
                    .map_or(0.0, |v| range.fraction(v).clamp(0.0, 1.0));
                at(c, f)
            })
            .collect();
        let line = stroke_of(chart.line(&style));
        let present = |c: usize| chart.value(s, c).is_some();
        if (0..nc).all(present) {
            let path = ring(&pts, style.curved);
            let lined = chart.radar.style != RadarStyle::Area;
            if chart.radar.style != RadarStyle::Line {
                let fill = Some(style.fill.clone());
                // The line has the shadow of an area with one.
                let shadow = style.cast().filter(|_| !lined);
                cx.shape(path.clone(), fill, None, opacity * RADAR_OPACITY, shadow);
            }
            if lined {
                cx.shape(path, None, line, opacity, style.cast());
            }
        } else {
            // An empty value breaks the line, rather than drawing it at
            // the minimum, and leaves the series unfilled.
            for c in (0..nc).filter(|c| present(*c) && present((c + 1) % nc) && nc > 1) {
                cx.shape(
                    polyline(&[pts[c], pts[(c + 1) % nc]], false),
                    None,
                    line.clone(),
                    opacity,
                    style.cast(),
                );
            }
        }
        for (c, (x, y)) in pts.iter().enumerate() {
            let Some(v) = chart.value(s, c) else { continue };
            symbol(cx, &style, style.symbol, *x, *y);
            cx.out.hits.push(Hit {
                series: s,
                category: Some(c),
                rect: (x - 4.0, y - 4.0, 8.0, 8.0),
            });
            if style.labels.show {
                let lines = vec![cx.number(&style.labels.number, v)];
                let part = ChartPart::Series(s);
                labels.push(cx.point_label(part, &style.labels, (*x, *y), 5.0, lines));
            }
        }
    }
    cx.labels(labels);
}

fn arc_points(cx0: f32, cy0: f32, rx: f32, ry: f32, a0: f32, a1: f32) -> Vec<(f32, f32)> {
    let steps = ((a1 - a0).abs() / (PI / 36.0)).ceil().max(2.0) as usize;
    (0..=steps)
        .map(|i| {
            let a = a0 + (a1 - a0) * i as f32 / steps as f32;
            (cx0 + rx * a.cos(), cy0 + ry * a.sin())
        })
        .collect()
}

/// A pie, or a donut, whose slices have a hole of the inner radius in
/// the middle (GRF-15, W141, W145).
fn pie(cx: &mut Ctx<'_>, area: (f32, f32, f32, f32)) {
    let chart = cx.chart;
    let three_d = chart.three_d && chart.kind.has_3d();
    let hole = if chart.kind == ChartKind::Donut {
        f32::from(chart.inner_radius.min(95)) / 100.0
    } else {
        0.0
    };
    let size = cx.size;
    let ns = chart.series_count();
    // A pie draws the first value of each series (GRF-02).
    let values: Vec<f64> = (0..ns)
        .map(|s| chart.value(s, 0).unwrap_or(0.0).max(0.0))
        .collect();
    let total: f64 = values.iter().sum();
    if total <= 0.0 {
        return;
    }
    let (x0, y0, w, h) = area;
    if !three_d {
        cx.background(area);
    }
    let max_explode = (0..ns).map(|s| chart.style(s).explode).max().unwrap_or(0);
    let tilt = if three_d {
        // From the front of a new chart, 0.3 as high as it is wide.
        let own = |pitch: i8| f32::from(pitch).to_radians().sin().max(0.005);
        0.3 * own(chart.scene.pitch) / own(Scene::default().pitch)
    } else {
        1.0
    };
    let thickness = if three_d {
        h * 0.12 * f32::from(chart.scene.depth.min(200)) / 100.0
    } else {
        0.0
    };
    let label_room = size * 1.5;
    let mut r = (w / 2.0 - label_room).min((h - thickness) / 2.0 / tilt - label_room)
        / (1.0 + f32::from(max_explode) / 100.0);
    // Labels past the edge of the pie have their room around it. On a donut
    // the distance runs across the ring, from the hole.
    let reach = hole + (1.0 - hole) * f32::from(chart.pie.label_distance) / 100.0;
    let label_lines: Vec<Vec<String>> = (0..ns)
        .map(|s| slice_label(cx, s, values[s], total))
        .collect();
    let leader = chart.pie.leader.as_ref().filter(|_| reach > 1.0);
    if reach > 1.0 {
        let (mut wide, mut high) = (0.0f32, 0.0f32);
        for (s, lines) in label_lines.iter().enumerate() {
            let part = ChartPart::Series(s);
            let line = cx.scaled(part, size) * LABEL_LINE;
            high = high.max(lines.len() as f32 * line);
            for text in lines {
                wide = wide.max(cx.width_in(part, text, size));
            }
        }
        // Without a line to it, a label has its middle there.
        let (wide, high) = match leader {
            Some(_) => (wide + LEADER_GAP * 2.0, high / 2.0),
            None => (wide / 2.0, high / 2.0),
        };
        r = r
            .min((w / 2.0 - wide) / reach)
            .min(((h - thickness) / 2.0 - high) / tilt / reach);
    }
    let r = r.max(4.0);
    let (ccx, ccy) = (x0 + w / 2.0, y0 + (h - thickness) / 2.0);
    // A pie in 3D lies, and turns as it is seen from another side (T129).
    let turned = match three_d {
        true => f32::from(chart.scene.yaw) - f32::from(Scene::default().yaw),
        false => 0.0,
    };
    let rotation = (f32::from(chart.pie.rotation) + turned).to_radians();
    let mut start = -PI / 2.0 + rotation;
    let mut slices = Vec::new();
    for (s, v) in values.iter().enumerate() {
        let sweep = (*v / total) as f32 * 2.0 * PI;
        slices.push((s, start, start + sweep));
        start += sweep;
    }
    let center = |s: usize, a0: f32, a1: f32| {
        let mid = (a0 + a1) / 2.0;
        let e = r * f32::from(chart.style(s).explode) / 100.0;
        (ccx + e * mid.cos(), ccy + e * mid.sin() * tilt)
    };
    let mut labels = Vec::new();
    let first = cx.out.marks.len();
    if three_d {
        // The sides of the slices that face the viewer, from back to front.
        for &(s, a0, a1) in &slices {
            cx.element = Some(Element::Series(s));
            let style = chart.style(s);
            let (sx, sy) = center(s, a0, a1);
            let front: Vec<(f32, f32)> = arc_points(sx, sy, r, r * tilt, a0, a1)
                .into_iter()
                .filter(|p| p.1 >= sy - 0.01)
                .collect();
            if front.len() >= 2 {
                let mut side = front.clone();
                side.extend(front.iter().rev().map(|p| (p.0, p.1 + thickness)));
                cx.shape(
                    polygon(&side),
                    Some(shade(&style.fill, faces(chart).1)),
                    None,
                    f32::from(style.opacity) / 100.0,
                    None,
                );
            }
        }
    }
    for &(s, a0, a1) in &slices {
        cx.element = Some(Element::Series(s));
        let style = chart.style(s);
        let (sx, sy) = center(s, a0, a1);
        let mut pts = if hole > 0.0 {
            arc_points(sx, sy, r * hole, r * hole * tilt, a1, a0)
        } else {
            vec![(sx, sy)]
        };
        pts.extend(arc_points(sx, sy, r, r * tilt, a0, a1));
        cx.shape(
            polygon(&pts),
            Some(style.fill.clone()),
            stroke_of(chart.outline(&style)),
            f32::from(style.opacity) / 100.0,
            style.cast(),
        );
        let (minx, maxx) = pts
            .iter()
            .fold((f32::MAX, f32::MIN), |a, p| (a.0.min(p.0), a.1.max(p.0)));
        let (miny, maxy) = pts
            .iter()
            .fold((f32::MAX, f32::MIN), |a, p| (a.0.min(p.1), a.1.max(p.1)));
        // A beveled 3D pie catches the light on the rim of its top (W145).
        if three_d && chart.scene.bevel {
            let rim = arc_points(sx, sy, r - 1.0, (r - 1.0) * tilt, a0, a1);
            cx.shape(
                polyline(&rim, false),
                None,
                Some((2.0, lighter(lighter(style.color())), Vec::new())),
                0.8,
                None,
            );
        }
        cx.out.hits.push(Hit {
            series: s,
            category: Some(0),
            rect: (minx, miny, maxx - minx, maxy - miny),
        });
        if !label_lines[s].is_empty() {
            labels.push((s, (a0 + a1) / 2.0, (sx, sy)));
        }
    }
    cx.element = None;
    cx.one_shadow(first);
    if three_d && chart.scene.lighting == Lighting::Glossy {
        let (at, round) = (
            (ccx - r * 0.25, ccy - r * tilt * 0.3),
            (r * 0.5, r * tilt * 0.4),
        );
        cx.shape(
            ellipse(at, round),
            Some(SeriesFill::Color(SHINE)),
            None,
            0.7,
            None,
        );
    }
    slice_labels(cx, &labels, &label_lines, leader, (ccx, r, reach, tilt));
    if chart.kind == ChartKind::Donut
        && chart.pie.title_in_middle
        && let Some(title) = &chart.title
    {
        let big = size * 1.4;
        let y = ccy + cx.scaled(ChartPart::Title, big) * 0.35;
        cx.text_in(
            ChartPart::Title,
            ccx,
            y,
            title.clone(),
            big,
            Align::Middle,
            0.0,
            chart.title_face() >= 700,
        );
    }
}

/// How far the line to the label of a slice stops from it.
const LEADER_GAP: f32 = 4.0;

/// The lines of the label of a slice: its name and its value.
fn slice_label(cx: &Ctx<'_>, s: usize, v: f64, total: f64) -> Vec<String> {
    let chart = cx.chart;
    let mut lines = Vec::new();
    if chart.names_slice(s) {
        lines.push(chart.series_name(s).to_owned());
    }
    if chart.style(s).labels.show {
        let number = chart.slice_number(s);
        let v = match number.format {
            Some(Format::Percent { .. }) => v / total,
            _ => v,
        };
        lines.push(cx.number(&number, v));
    }
    lines
}

/// The labels of the slices of a pie at their distance from the center
/// (GRF-15), with the lines that lead to those outside it (T128). `labels`
/// has the series, the angle of the middle and the center of each slice, and
/// `round` the middle of the pie, its radius, how many of them the labels are
/// away, and how tilted it is.
fn slice_labels(
    cx: &mut Ctx<'_>,
    labels: &[(usize, f32, (f32, f32))],
    lines: &[Vec<String>],
    leader: Option<&LeaderLines>,
    round: (f32, f32, f32, f32),
) {
    let (middle, r, reach, tilt) = round;
    let size = cx.size;
    let height = |cx: &Ctx<'_>, s: usize| {
        lines[s].len() as f32 * cx.scaled(ChartPart::Series(s), size) * LABEL_LINE
    };
    let mut places: Vec<(f32, f32)> = labels
        .iter()
        .map(|(_, mid, (x, y))| (x + r * reach * mid.cos(), y + r * reach * mid.sin() * tilt))
        .collect();
    // With elbows, the labels of a side are one under the other.
    if leader.is_some_and(|look| look.angled) {
        for right in [false, true] {
            let mut side: Vec<usize> = (0..labels.len())
                .filter(|i| (labels[*i].1.cos() >= 0.0) == right)
                .collect();
            side.sort_by(|a, b| places[*a].1.total_cmp(&places[*b].1));
            let mut under = f32::MIN;
            for i in &side {
                let half = height(cx, labels[*i].0) / 2.0;
                places[*i].1 = places[*i].1.max(under + half);
                under = places[*i].1 + half;
            }
            // Those pushed past the lowest place go up again.
            let lowest = side.iter().map(|i| {
                let center = labels[*i].2.1;
                center + r * reach * tilt + height(cx, labels[*i].0) / 2.0
            });
            let mut over = lowest.fold(f32::MIN, f32::max);
            for i in side.iter().rev() {
                let half = height(cx, labels[*i].0) / 2.0;
                places[*i].1 = places[*i].1.min(over - half);
                over = places[*i].1 - half;
            }
        }
    }
    let mut texts = Vec::new();
    for ((s, mid, (sx, sy)), (mut x, y)) in labels.iter().zip(places) {
        let part = ChartPart::Series(*s);
        let tall = cx.scaled(part, size);
        let mut align = Align::Middle;
        if let Some(look) = leader {
            let way = if mid.cos() >= 0.0 { 1.0 } else { -1.0 };
            let edge = (sx + r * mid.cos(), sy + r * mid.sin() * tilt);
            let mut path = vec![PathOp::Move(edge.0, edge.1)];
            if look.angled {
                path.push(PathOp::Line(x, y));
                x = middle + way * (r * reach + LEADER_GAP);
            }
            path.push(PathOp::Line(x, y));
            let line = ChartLine {
                line: look.line,
                shadow: None,
            };
            cx.ruled(path, &line, look.ends);
            x += way * LEADER_GAP;
            align = if way > 0.0 { Align::Start } else { Align::End };
        }
        let above = (lines[*s].len() as f32 - 1.0) / 2.0 * tall * LABEL_LINE;
        texts.push(Label {
            part,
            at: (x, y + tall * 0.35 - above),
            lines: lines[*s].clone(),
            size,
            align,
            fit: false,
        });
    }
    cx.labels(texts);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A locale that writes 1.234,5.
    fn comma() -> Locale {
        Locale {
            decimal: ',',
            group: '.',
            ..Locale::default()
        }
    }
    use crate::model::{ChartText, ErrorAmount, ReferenceKind, ReferenceLine, Trendline};
    use desk_table::{Border, LineStyle, Negative};

    fn texts(d: &Drawing) -> Vec<String> {
        d.marks
            .iter()
            .filter_map(|m| match m {
                Mark::Text { text, .. } => Some(text.clone()),
                _ => None,
            })
            .collect()
    }

    fn shapes(d: &Drawing) -> usize {
        d.marks
            .iter()
            .filter(|m| matches!(m, Mark::Shape { fill: Some(_), .. }))
            .count()
    }

    #[test]
    fn grf_01_every_kind_draws() {
        for kind in ChartKind::ALL {
            for three_d in [false, true] {
                let mut chart = Chart::new(kind);
                chart.three_d = three_d && kind.has_3d();
                let d = draw(&chart, 300.0, 200.0, &rough_width, &comma());
                assert!(shapes(&d) > 0, "{kind:?} {three_d}");
                assert!(!d.hits.is_empty(), "{kind:?}");
            }
        }
    }

    #[test]
    fn grf_07_grf_10_title_legend_and_axis_labels() {
        let mut chart = Chart::new(ChartKind::Column);
        chart.title = Some("Vendas".into());
        chart.value_axis.title = Some("Milhares".into());
        let t = texts(&draw(&chart, 300.0, 200.0, &rough_width, &comma()));
        assert!(t.contains(&"Vendas".to_string()));
        assert!(t.contains(&"Region 1".to_string()));
        assert!(t.contains(&"2008".to_string()));
        assert!(t.contains(&"100".to_string()));
        assert!(t.contains(&"Milhares".to_string()));
        chart.legend = false;
        (chart.category_axis.every, chart.category_axis.fit) = (2, false);
        let t = texts(&draw(&chart, 300.0, 200.0, &rough_width, &comma()));
        assert!(!t.contains(&"Region 1".to_string()));
        assert!(!t.contains(&"2008".to_string()));
        assert!(t.contains(&"2009".to_string()));
    }

    #[test]
    fn grf_08_the_text_of_the_chart_formats_every_title_and_label() {
        let mut chart = Chart::new(ChartKind::Column);
        chart.title = Some("Vendas".into());
        chart.value_axis.title = Some("Milhares".into());
        chart.text = ChartText {
            font: "Cantarell".into(),
            size: 14_000,
            color: Rgba::rgb(0x1c, 0x71, 0xd8),
            bold: false,
            italic: true,
            ..ChartText::default()
        };
        let d = draw(&chart, 300.0, 200.0, &rough_width, &comma());
        let mut count = 0;
        for mark in &d.marks {
            if let Mark::Text {
                font,
                color,
                italic,
                ..
            } = mark
            {
                count += 1;
                assert_eq!(font, "Cantarell");
                assert_eq!(*color, Rgba::rgb(0x1c, 0x71, 0xd8));
                assert!(*italic);
            }
        }
        // The title, the axis title, the legend and the axis labels.
        assert!(count > 5, "{count} texts");
        // The size of the text sets the size of the labels; the title is
        // drawn larger than them.
        let sizes: Vec<f32> = d
            .marks
            .iter()
            .filter_map(|m| match m {
                Mark::Text { size, .. } => Some(*size),
                _ => None,
            })
            .collect();
        assert!(sizes.contains(&14.0), "{sizes:?}");
    }

    #[test]
    fn grf_10_axis_ranges_and_scales() {
        let auto = value_range(&ValueAxis::default(), 17.0, 96.0, true);
        assert_eq!((auto.min, auto.max, auto.step), (0.0, 100.0, 20.0));
        let fixed = ValueAxis {
            min: Some(Num(10.0)),
            max: Some(Num(50.0)),
            steps: Some(4),
            ..ValueAxis::default()
        };
        let r = value_range(&fixed, 0.0, 0.0, true);
        assert_eq!(r.ticks(), [10.0, 20.0, 30.0, 40.0, 50.0]);
        let log = ValueAxis {
            scale: Scale::Logarithmic,
            ..ValueAxis::default()
        };
        assert_eq!(
            value_range(&log, 3.0, 2000.0, true).ticks(),
            [1.0, 10.0, 100.0, 1000.0, 10000.0]
        );
        // B-123 AC-28: it ends at the first power of ten over the values.
        assert_eq!(value_range(&log, 12.0, 30.0, true).ticks(), [10.0, 100.0]);
        assert_eq!(value_range(&log, 12.0, 12.0, true).ticks(), [10.0, 100.0]);
        let mut chart = Chart::new(ChartKind::StackedColumn);
        chart.value_axis.scale = Scale::Percent;
        let v = series_values(&chart);
        assert!((v[0][0].unwrap() + v[1][0].unwrap() - 100.0).abs() < 1e-9);
    }

    #[test]
    fn values_at_the_ends_of_doubles_draw_on_finite_axes() {
        // Review RV, batch 4: a logarithmic axis to 1.7e308 counted its
        // decades without end, and a value of 1e-323 made a step of 0 and
        // an axis of NaN, which clamp refused.
        for (kind, scale, value) in [
            (ChartKind::Column, Scale::Logarithmic, 1.7e308),
            (ChartKind::StackedColumn, Scale::Logarithmic, 1e308),
            (ChartKind::Column, Scale::Linear, 1e-323),
            (ChartKind::Line, Scale::Linear, f64::MAX),
            (ChartKind::StackedColumn, Scale::Linear, f64::MAX),
        ] {
            let mut chart = Chart::new(kind);
            chart.value_axis.scale = scale;
            for s in 0..chart.series_count() {
                for c in 0..chart.category_count() {
                    let (r, k) = if chart.series_in_rows { (s, c) } else { (c, s) };
                    chart.data.set(r, k, Some(value));
                }
            }
            draw(&chart, 300.0, 200.0, &rough_width, &comma());
        }
        let r = value_range(&ValueAxis::default(), 0.0, 1e-323, true);
        assert!(r.min.is_finite() && r.max > r.min && r.step > 0.0);
        let log = ValueAxis {
            scale: Scale::Logarithmic,
            max: Some(Num(f64::MAX)),
            ..ValueAxis::default()
        };
        assert!(value_range(&log, 1.0, f64::MAX, true).ticks().len() <= 700);
        // Review of RV batch 4: with a minimum and all the values at 1e16,
        // the axis went from 0 to 1, and the points to coordinates far
        // off the chart.
        let fixed = ValueAxis {
            min: Some(Num(1e16)),
            ..ValueAxis::default()
        };
        let r = value_range(&fixed, 1e16, 1e16, true);
        assert!(
            r.min <= 1e16 && 1e16 <= r.max && r.min < r.max,
            "{} {}",
            r.min,
            r.max
        );
        assert!((0.0..=1.0).contains(&r.fraction(1e16)));
        assert_eq!(r.fraction(f64::MAX), 1000.0);
        // Second review: the range fallen back on was as wide as the middle
        // of the values, not as they spread, and its ends could overflow.
        for (log, lo, hi) in [
            (false, 1e16, 1e18),
            (false, -1e18, 1e16),
            (false, -f64::MAX, f64::MAX),
            (false, f64::MAX, f64::MAX),
            (false, 5.0, 5.0),
            (true, 1e16, 1e18),
            (true, 1e-5, 1e300),
            (true, 3.0, 3.0),
        ] {
            let r = fallback_range(log, lo, hi);
            assert!(
                r.min.is_finite() && r.max.is_finite() && r.min < r.max && r.step > 0.0,
                "{lo} {hi}: {} {}",
                r.min,
                r.max
            );
            if hi.abs() < 1e300 && lo.abs() < 1e300 {
                assert!(r.min <= lo && hi <= r.max, "{lo} {hi}: {} {}", r.min, r.max);
            }
        }
    }

    #[test]
    fn a_chart_with_series_and_no_categories_draws_empty() {
        // Review RV, batch 4: the categories all deleted in the Data
        // Editor, or none in a file, made drawing read past the values.
        for kind in [
            ChartKind::Column,
            ChartKind::Bar,
            ChartKind::Line,
            ChartKind::Area,
            ChartKind::Scatter,
            ChartKind::Mixed,
            ChartKind::TwoAxis,
            ChartKind::Pie,
        ] {
            let mut chart = Chart::new(kind);
            chart.series_in_rows = true;
            while !chart.data.cols.is_empty() {
                chart.data.delete_col(0);
            }
            assert_eq!(chart.category_count(), 0);
            assert!(chart.series_count() > 0);
            draw(&chart, 300.0, 200.0, &rough_width, &comma());
            chart.series_in_rows = false;
            draw(&chart, 300.0, 200.0, &rough_width, &comma());
        }
    }

    #[test]
    fn grf_12_grf_15_labels_of_values_and_slices() {
        let mut chart = Chart::new(ChartKind::Pie);
        chart.series[0].labels.show = true;
        chart.series[0].labels.number.format = Some(Format::Number {
            decimals: Some(0),
            thousands: true,
            negative: Negative::Minus,
        });
        chart.pie.series_names = true;
        let t = texts(&draw(&chart, 300.0, 200.0, &rough_width, &comma()));
        // 17 of 72 is 24%.
        assert!(t.contains(&"24%".to_string()), "{t:?}");
        let mut col = Chart::new(ChartKind::Column);
        col.series[1].labels.show = true;
        let t = texts(&draw(&col, 300.0, 200.0, &rough_width, &comma()));
        assert!(t.contains(&"70".to_string()));
    }

    #[test]
    fn grf_13_grf_14_errors_and_trends_draw() {
        let mut chart = Chart::new(ChartKind::Line);
        chart.series[0].errors = Some(ErrorBars {
            direction: ErrorDirection::Both,
            amount: ErrorAmount::Percent(Num(10.0)),
            ..ErrorBars::new(ErrorAmount::StandardError)
        });
        chart.series[0].trend = Some(Trendline {
            kind: TrendKind::Linear,
            show_equation: true,
            show_r_squared: true,
            label: String::new(),
            color: None,
            ..Trendline::new(TrendKind::Linear)
        });
        let d = draw(&chart, 300.0, 200.0, &rough_width, &comma());
        let t = texts(&d);
        assert!(t.iter().any(|s| s.starts_with("y = ")), "{t:?}");
        assert!(t.iter().any(|s| s.starts_with("R² = 0,")), "{t:?}");
    }

    /// The dashed lines of the reference lines: their ends.
    fn reference_marks(d: &Drawing) -> Vec<((f32, f32), (f32, f32))> {
        d.marks
            .iter()
            .filter_map(|m| match m {
                Mark::Shape {
                    path,
                    element: Some(Element::Reference(..)),
                    ..
                } => match path.as_slice() {
                    [PathOp::Move(x0, y0), PathOp::Line(x1, y1)] => Some(((*x0, *y0), (*x1, *y1))),
                    _ => None,
                },
                _ => None,
            })
            .collect()
    }

    fn reference(kind: ReferenceKind, name: &str) -> ReferenceLine {
        ReferenceLine {
            kind,
            name: name.to_owned(),
            show_name: true,
            show_value: true,
            line: ChartLine::REFERENCE,
            text: None,
        }
    }

    #[test]
    fn w144_reference_lines_mark_a_value_of_the_axis() {
        let values = [17.0, 26.0, 53.0, 96.0, 55.0, 43.0, 70.0, 58.0];
        assert_eq!(ReferenceKind::Average.value(&values), Some(52.25));
        assert_eq!(ReferenceKind::Median.value(&values), Some(54.0));
        assert_eq!(ReferenceKind::Minimum.value(&values), Some(17.0));
        assert_eq!(ReferenceKind::Maximum.value(&values), Some(96.0));
        assert_eq!(ReferenceKind::Median.value(&[3.0, 1.0, 2.0]), Some(2.0));
        assert_eq!(ReferenceKind::Average.value(&[]), None);
        assert_eq!(ReferenceKind::Custom(Num(f64::NAN)).value(&values), None);

        let mut chart = Chart::new(ChartKind::Column);
        chart.value_axis.reference_lines = vec![
            reference(ReferenceKind::Maximum, "Maximum"),
            reference(ReferenceKind::Minimum, "Minimum"),
            // Past the top of the axis, which ends at 100.
            reference(ReferenceKind::Custom(Num(1000.0)), "Far"),
        ];
        let d = draw(&chart, 300.0, 200.0, &rough_width, &comma());
        let lines = reference_marks(&d);
        assert_eq!(lines.len(), 2, "{lines:?}");
        // Across the plot, the greatest value above the least.
        for (a, b) in &lines {
            assert_eq!(a.1, b.1);
            assert!(b.0 > a.0 + 100.0);
        }
        assert!(lines[0].0.1 < lines[1].0.1);
        let t = texts(&d);
        assert!(t.contains(&"Maximum: 96".to_owned()), "{t:?}");
        assert!(t.contains(&"Minimum: 17".to_owned()), "{t:?}");
        assert!(!t.iter().any(|s| s.starts_with("Far")), "{t:?}");

        // Bars lie, so their lines stand; a scatter has lines on both axes.
        let mut bars = chart.clone();
        bars.set_kind(ChartKind::Bar, "");
        bars.value_axis = chart.value_axis.clone();
        for (a, b) in reference_marks(&draw(&bars, 300.0, 200.0, &rough_width, &comma())) {
            assert_eq!(a.0, b.0);
        }
        let mut scatter = Chart::new(ChartKind::Scatter);
        scatter.value_axis.reference_lines = vec![reference(ReferenceKind::Average, "")];
        scatter.x_axis.reference_lines = vec![ReferenceLine {
            show_value: false,
            ..reference(ReferenceKind::Average, "x")
        }];
        let d = draw(&scatter, 300.0, 200.0, &rough_width, &comma());
        assert_eq!(reference_marks(&d).len(), 2);
        assert!(texts(&d).contains(&"x".to_owned()));

        // Review of #280: below a logarithmic axis is off it.
        let mut log = Chart::new(ChartKind::Column);
        log.value_axis.scale = Scale::Logarithmic;
        log.value_axis.reference_lines = vec![reference(ReferenceKind::Custom(Num(0.0)), "Zero")];
        let d = draw(&log, 300.0, 200.0, &rough_width, &comma());
        assert!(reference_marks(&d).is_empty());
        // Stacked, a line is of the tops of the stacks: 17 + 55 at most
        // of the first year, 96 + 58 of the last.
        let mut stacked = Chart::new(ChartKind::StackedColumn);
        stacked.value_axis.reference_lines = vec![reference(ReferenceKind::Maximum, "Top")];
        assert!(
            texts(&draw(&stacked, 300.0, 200.0, &rough_width, &comma()))
                .contains(&"Top: 154".to_owned())
        );
        assert_eq!(
            axis_values(&stacked, AxisId::Value),
            [72.0, 69.0, 123.0, 154.0]
        );
        // The caption of a line up near the right end goes on its left.
        let mut bars = Chart::new(ChartKind::Bar);
        bars.value_axis.max = Some(Num(96.0));
        bars.value_axis.reference_lines = vec![reference(ReferenceKind::Maximum, "Maximum")];
        let d = draw(&bars, 300.0, 200.0, &rough_width, &comma());
        let align = d.marks.iter().find_map(|m| match m {
            Mark::Text { text, align, .. } if text == "Maximum: 96" => Some(*align),
            _ => None,
        });
        assert_eq!(align, Some(Align::End));
    }

    #[test]
    fn w141_an_interactive_chart_shows_one_data_set_on_axes_of_all() {
        use crate::model::{DataSetName, Interactive};
        let mut chart = Chart::new(ChartKind::Column);
        chart.interactive = Some(Interactive {
            shown: 1,
            ..Interactive::default()
        });
        let d = draw(&chart, 300.0, 200.0, &rough_width, &comma());
        // One bar for each region, of 2008: the name of the data set
        // below, and no other year.
        assert_eq!(d.hits.iter().filter(|h| h.category == Some(1)).count(), 2);
        assert!(d.hits.iter().all(|h| h.category.is_none_or(|c| c == 1)));
        let t = texts(&d);
        assert_eq!(t.iter().filter(|s| *s == "2008").count(), 1, "{t:?}");
        assert!(!t.contains(&"2007".to_owned()), "{t:?}");
        // The axis spans every year, up to 96, so it ends at 100.
        assert!(t.contains(&"100".to_owned()), "{t:?}");
        // The controls: the slider at the second of four, the buttons on
        // its sides.
        let controls = d.controls.expect("controls");
        assert_eq!((controls.count, controls.shown), (4, 1));
        let slider = controls.slider.expect("slider");
        assert!(controls.previous.0 < slider.0 && controls.next.0 > slider.0 + slider.2);
        let (px, py) = (
            controls.previous.0 + 1.0,
            controls.previous.1 + controls.previous.3 / 2.0,
        );
        assert_eq!(controls.press(px, py), Some(0));
        let (nx, ny) = (
            controls.next.0 + 1.0,
            controls.next.1 + controls.next.3 / 2.0,
        );
        assert_eq!(controls.press(nx, ny), Some(2));
        let mid = slider.1 + slider.3 / 2.0;
        assert_eq!(controls.press(slider.0 + slider.2, mid), Some(3));
        assert_eq!(controls.press(slider.0, mid), Some(0));
        assert_eq!(controls.press(1.0, 1.0), None);
        // A chart that is not interactive has none.
        let plain = draw(
            &Chart::new(ChartKind::Column),
            300.0,
            200.0,
            &rough_width,
            &comma(),
        );
        assert!(plain.controls.is_none());

        // Buttons only, no name: the year is on the axis again.
        chart.interactive = Some(Interactive {
            buttons_only: true,
            name: DataSetName::None,
            shown: 9,
        });
        let d = draw(&chart, 300.0, 200.0, &rough_width, &comma());
        let controls = d.controls.expect("controls");
        assert_eq!((controls.slider, controls.shown), (None, 3));
        assert!(texts(&d).contains(&"2010".to_owned()));
        let (nx, ny) = (controls.next.0 + 1.0, controls.next.1 + 1.0);
        assert_eq!(controls.press(nx, ny), Some(3));

        // 3D, and kinds that are not interactive, show all.
        chart.three_d = true;
        assert!(
            draw(&chart, 300.0, 200.0, &rough_width, &comma())
                .controls
                .is_none()
        );
        let mut line = Chart::new(ChartKind::Line);
        line.interactive = Some(Interactive::default());
        assert!(
            draw(&line, 300.0, 200.0, &rough_width, &comma())
                .controls
                .is_none()
        );
        // No data, no controls.
        let mut empty = Chart::new(ChartKind::Column);
        empty.interactive = Some(Interactive::default());
        empty.data.cols.clear();
        empty.data.normalize();
        assert!(
            draw(&empty, 300.0, 200.0, &rough_width, &comma())
                .controls
                .is_none()
        );

        // A bubble chart: one bubble a year, as big as among all years.
        let mut bubble = Chart::new(ChartKind::Bubble);
        bubble.interactive = Some(Interactive::default());
        let d = draw(&bubble, 300.0, 200.0, &rough_width, &comma());
        let hits: Vec<_> = d.hits.iter().filter(|h| h.category.is_some()).collect();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].category, Some(0));
        // The bubble of 2009, the largest of all, against that of 2007.
        bubble.interactive = Some(Interactive {
            shown: 2,
            ..Interactive::default()
        });
        let d = draw(&bubble, 300.0, 200.0, &rough_width, &comma());
        let largest = d.hits.iter().find(|h| h.category.is_some()).unwrap();
        let ratio = hits[0].rect.2 / largest.rect.2;
        assert!((ratio - (30.0f32 / 45.0).sqrt()).abs() < 0.01, "{ratio}");
        // Review of #281: the knob at the last data set takes a press
        // past the end of the slider.
        let mut chart = Chart::new(ChartKind::Column);
        chart.interactive = Some(Interactive {
            shown: 3,
            ..Interactive::default()
        });
        let controls = draw(&chart, 300.0, 200.0, &rough_width, &comma())
            .controls
            .unwrap();
        let slider = controls.slider.unwrap();
        let edge = slider.0 + slider.2 + slider.3 * 0.3;
        assert_eq!(controls.press(edge, slider.1 + slider.3 / 2.0), Some(3));
        assert!(edge < controls.next.0);
        // Error bars are those of all the data sets at the one shown;
        // trendlines are left out.
        let custom = ErrorAmount::Custom(
            (1..=4)
                .map(|i| (Num(f64::from(i)), Num(f64::from(i))))
                .collect(),
        );
        chart.series[0].errors = Some(ErrorBars {
            direction: ErrorDirection::Both,
            amount: custom,
            ..ErrorBars::new(ErrorAmount::StandardError)
        });
        chart.series[1].errors = Some(ErrorBars {
            direction: ErrorDirection::Both,
            amount: ErrorAmount::StandardDeviation(Num(1.0)),
            ..ErrorBars::new(ErrorAmount::StandardError)
        });
        chart.series[1].trend = Some(Trendline {
            kind: TrendKind::Linear,
            show_equation: false,
            show_r_squared: false,
            label: String::new(),
            color: None,
            ..Trendline::new(TrendKind::Linear)
        });
        let mut one = chart.data_set(2);
        data_set_errors(&mut one, &chart, 2);
        let amount = |one: &Chart, s: usize| one.series[s].errors.as_ref().unwrap().amount.clone();
        assert_eq!(
            amount(&one, 0),
            ErrorAmount::Custom(vec![(Num(3.0), Num(3.0))].into())
        );
        let sd = stats::error_lengths(
            &ErrorAmount::StandardDeviation(Num(1.0)),
            &[55.0, 43.0, 70.0, 58.0].map(Some),
        )[0];
        assert!(sd.0 > 1.0);
        assert_eq!(
            amount(&one, 1),
            ErrorAmount::Custom(vec![(Num(sd.0), Num(sd.1))].into())
        );
        assert!(one.series[1].trend.is_none());
        // Of a scatter, the error bars of its point at the data set.
        let mut scatter = Chart::new(ChartKind::Scatter);
        scatter.interactive = Some(Interactive::default());
        scatter.series[1].errors = Some(ErrorBars {
            direction: ErrorDirection::Both,
            amount: ErrorAmount::Custom((1..=4).map(|i| (Num(f64::from(i)), Num(0.0))).collect()),
            ..ErrorBars::new(ErrorAmount::StandardError)
        });
        let mut one = scatter.data_set(1);
        data_set_errors(&mut one, &scatter, 1);
        assert_eq!(
            amount(&one, 1),
            ErrorAmount::Custom(vec![(Num(2.0), Num(0.0))].into())
        );
        // The reference lines of a data set are of its values.
        let mut chart = Chart::new(ChartKind::Column);
        chart.interactive = Some(Interactive::default());
        assert_eq!(axis_values(&chart, AxisId::Value), [17.0, 55.0]);
    }

    #[test]
    fn b013_each_part_of_a_chart_is_drawn_in_its_text() {
        let mut chart = Chart::new(ChartKind::Column);
        chart.title = Some("Vendas".into());
        chart.series[0].labels.show = true;
        chart.change_text(ChartPart::Title, |t| {
            t.font = "Cantarell".into();
            t.size = 20_000;
        });
        chart.change_text(ChartPart::Legend, |t| t.italic = true);
        chart.change_text(ChartPart::Axis(AxisId::Category), |t| {
            t.color = Rgba::rgb(0xff, 0, 0)
        });
        chart.change_text(ChartPart::Series(0), |t| t.bold = true);
        let d = draw(&chart, 300.0, 200.0, &rough_width, &comma());
        let mark = |name: &str| {
            d.marks
                .iter()
                .find_map(|m| match m {
                    Mark::Text {
                        text,
                        font,
                        size,
                        color,
                        weight,
                        italic,
                        ..
                    } if text == name => {
                        Some((font.clone(), *size, *color, *weight >= 700, *italic))
                    }
                    _ => None,
                })
                .unwrap_or_else(|| panic!("{name}"))
        };
        let base = chart.text.clone();
        // The title, at 1.4 times its own size.
        let title = mark("Vendas");
        assert_eq!(title.0, "Cantarell");
        assert!((title.1 - 28.0).abs() < 0.01);
        assert!(mark("Region 1").4);
        assert_eq!(mark("2008").2, Rgba::rgb(0xff, 0, 0));
        // The value labels of the first series, bold; the value axis in
        // the text of the chart.
        assert!(mark("26").3);
        let axis = mark("100");
        assert_eq!((axis.0, axis.2, axis.3), (base.font, base.color, false));

        // Review of #282: a title of its own not bold is not; the labels
        // of a bigger category axis leave the plot more room below.
        let plot_bottom = |chart: &Chart| {
            let d = draw(chart, 300.0, 200.0, &rough_width, &comma());
            d.hits
                .iter()
                .filter(|h| h.category.is_some())
                .map(|h| h.rect.1 + h.rect.3)
                .fold(0.0, f32::max)
        };
        let mut plain = Chart::new(ChartKind::Column);
        plain.title = Some("Vendas".into());
        plain.change_text(ChartPart::Title, |t| t.bold = false);
        let d = draw(&plain, 300.0, 200.0, &rough_width, &comma());
        assert!(
            d.marks
                .iter()
                .any(|m| matches!(m, Mark::Text { text, weight: 400, .. } if text == "Vendas"))
        );
        let before = plot_bottom(&plain);
        plain.change_text(ChartPart::Axis(AxisId::Category), |t| t.size = 30_000);
        assert!(plot_bottom(&plain) < before - 15.0);
        // The caption of a reference line has a text of its own (T121).
        let mut scatter = Chart::new(ChartKind::Scatter);
        scatter.x_axis.reference_lines = vec![reference(ReferenceKind::Average, "x")];
        scatter.change_text(ChartPart::Reference(AxisId::X, 0), |t| {
            t.color = Rgba::rgb(0xff, 0, 0);
        });
        let d = draw(&scatter, 300.0, 200.0, &rough_width, &comma());
        assert!(d.marks.iter().any(|m| matches!(
            m,
            Mark::Text { text, color, .. } if text.starts_with("x:") && *color == Rgba::rgb(0xff, 0, 0)
        )));
    }

    /// C5-chart-panes AC-54. T121.
    #[test]
    fn t121_the_text_of_a_part_has_lines_a_background_and_a_shadow() {
        let mut chart = Chart::new(ChartKind::Column);
        chart.title = Some("Sales".into());
        let text = |chart: &Chart, name: &str| {
            let marks = draw(chart, 300.0, 200.0, &rough_width, &comma()).marks;
            let own = |mark: &Mark| matches!(mark, Mark::Text { text, .. } if text == name);
            marks.into_iter().find(own).unwrap()
        };
        let yellow = CellFill::Color(Rgba::rgb(255, 255, 0));
        chart.change_text(ChartPart::Title, |t| {
            (t.underline, t.strikethrough) = (true, true);
            t.background = Some(yellow.clone());
            t.shadow = Some(DEFAULT_SHADOW);
        });
        let Mark::Text {
            weight,
            underline,
            strikethrough,
            background,
            shadow,
            ..
        } = text(&chart, "Sales")
        else {
            unreachable!()
        };
        assert_eq!(weight, 700, "it is as bold as before");
        assert!(underline && strikethrough);
        assert_eq!((background, shadow), (Some(yellow), Some(DEFAULT_SHADOW)));

        // Any face, of the whole chart and of one part.
        chart.change_text(ChartPart::Chart, |t| t.set_face(300));
        chart.change_text(ChartPart::Legend, |t| t.set_face(700));
        let weight = |name: &str| match text(&chart, name) {
            Mark::Text { weight, .. } => weight,
            _ => unreachable!(),
        };
        assert_eq!(weight("Sales"), 300);
        assert_eq!(weight("2008"), 300);
        assert_eq!(weight("Region 1"), 700);
        assert!(chart.text_of(ChartPart::Legend).bold);
    }

    #[test]
    fn grf_18_scatter_pairs_and_odd_series() {
        let mut chart = Chart::new(ChartKind::Scatter);
        chart.data.insert_row(2, "Sobra".into());
        let d = draw(&chart, 300.0, 200.0, &rough_width, &comma());
        // One pair of four points; the third series has no pair.
        assert_eq!(d.hits.iter().filter(|h| h.category.is_some()).count(), 4);
    }

    /// The points of the path of a filled shape.
    fn points(path: &[PathOp]) -> Vec<(f32, f32)> {
        path.iter()
            .filter_map(|op| match *op {
                PathOp::Move(x, y) | PathOp::Line(x, y) | PathOp::Curve(_, _, _, _, x, y) => {
                    Some((x, y))
                }
                PathOp::Close => None,
            })
            .collect()
    }

    /// The paths of the shapes filled with a color, in order.
    fn filled_with(d: &Drawing, color: Rgba) -> Vec<Vec<PathOp>> {
        d.marks
            .iter()
            .filter_map(|m| match m {
                Mark::Shape {
                    path,
                    fill: Some(SeriesFill::Color(c)),
                    ..
                } if *c == color => Some(path.clone()),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn w141_w145_a_donut_has_a_hole_of_its_inner_radius() {
        let mut chart = Chart::new(ChartKind::Donut);
        chart.legend = false;
        let first = chart.style(0).color();
        // The distances from the center of the points of the first slice,
        // the center being that of the box of all the slices.
        let reach = |chart: &Chart| -> (f32, f32) {
            let d = draw(chart, 300.0, 300.0, &rough_width, &comma());
            let (x0, y0, x1, y1) =
                d.hits
                    .iter()
                    .fold((f32::MAX, f32::MAX, f32::MIN, f32::MIN), |a, h| {
                        let (x, y, w, h) = h.rect;
                        (a.0.min(x), a.1.min(y), a.2.max(x + w), a.3.max(y + h))
                    });
            let center = ((x0 + x1) / 2.0, (y0 + y1) / 2.0);
            let distances: Vec<f32> = points(&filled_with(&d, first)[0])
                .iter()
                .map(|p| ((p.0 - center.0).powi(2) + (p.1 - center.1).powi(2)).sqrt())
                .collect();
            (
                distances.iter().copied().fold(f32::MAX, f32::min),
                distances.iter().copied().fold(0.0, f32::max),
            )
        };
        let near = |chart: &Chart| reach(chart).0;
        let (ring, outer) = reach(&chart);
        // Half the radius by default, and as much as the inspector says.
        assert!((ring / outer - 0.5).abs() < 0.05, "{ring} {outer}");
        chart.inner_radius = 80;
        assert!((near(&chart) / outer - 0.8).abs() < 0.05);
        // A pie has its center in each slice.
        chart.kind = ChartKind::Pie;
        assert!(near(&chart) < 1.0);
    }

    /// S-040: a long suffix in the labels of thousands of points does not hold
    /// the app (T122).
    #[test]
    fn t122_the_labels_of_a_chart_write_so_many_letters() {
        let mut chart = Chart::new(ChartKind::Radar);
        chart.series_in_rows = true;
        chart.data.cols = (0..3000).map(|n| n.to_string()).collect();
        chart.data.values = vec![vec![Some(Num(1.0)); 3000]; 2];
        chart.data.normalize();
        for style in chart.styles_mut() {
            style.labels.show = true;
            style.labels.fit = false;
        }
        let written = |chart: &Chart| -> usize {
            let marks = drawn(chart);
            let texts = marks.iter().map(|mark| match mark {
                Mark::Text { text, .. } => text.len(),
                _ => 0,
            });
            texts.sum()
        };
        let few = written(&chart);
        for style in chart.styles_mut() {
            style.labels.number.suffix = "m".repeat(2000);
        }
        let many = written(&chart);
        assert!(few >= 6000 && many > MOST_LETTERS / 2);
        assert!(many <= MOST_LETTERS + few);
    }

    #[test]
    fn w141_a_radar_has_a_spoke_for_each_category() {
        let mut chart = Chart::new(ChartKind::Radar);
        chart.legend = false;
        let d = draw(&chart, 300.0, 300.0, &rough_width, &comma());
        // A point for each value of each series, and the names around.
        assert_eq!(d.hits.iter().filter(|h| h.category.is_some()).count(), 8);
        let t = texts(&d);
        for name in ["2007", "2008", "2009", "2010"] {
            assert!(t.contains(&name.to_string()), "{name}");
        }
        // The first series goes through four points, filled lightly.
        let area = filled_with(&d, chart.style(0).color());
        assert_eq!(points(&area[0]).len(), 4);
        let curves = |d: &Drawing| {
            d.marks
                .iter()
                .filter(|m| {
                    matches!(m, Mark::Shape { path, fill: None, .. }
                        if path.iter().any(|op| matches!(op, PathOp::Curve(..))))
                })
                .count()
        };
        assert_eq!(curves(&d), 0);
        chart.radar_circular = true;
        let round = draw(&chart, 300.0, 300.0, &rough_width, &comma());
        assert!(curves(&round) > 0);
    }

    #[test]
    fn w141_bubbles_are_as_big_as_their_sizes() {
        let mut chart = Chart::new(ChartKind::Bubble);
        // Sizes 30, 12, 45 and 20; by area the radius goes as the root.
        let radius = |chart: &Chart, c: usize| {
            let d = draw(chart, 400.0, 300.0, &rough_width, &comma());
            hit(&d, 0, c).2 / 2.0
        };
        let (small, large) = (radius(&chart, 1), radius(&chart, 2));
        assert!(((large / small) - (45.0f32 / 12.0).sqrt()).abs() < 0.05);
        chart.bubble.by_diameter = true;
        let (small, large) = (radius(&chart, 1), radius(&chart, 2));
        assert!(((large / small) - 45.0 / 12.0).abs() < 0.05);
        chart.bubble.scale = 50;
        assert!((radius(&chart, 2) - large / 2.0).abs() < 0.05);
        // A negative bubble shows only when asked to, as a ring.
        chart.data.set(2, 0, Some(-30.0));
        let d = draw(&chart, 400.0, 300.0, &rough_width, &comma());
        assert!(!d.hits.iter().any(|h| h.category == Some(0)));
        chart.bubble.negative = true;
        let d = draw(&chart, 400.0, 300.0, &rough_width, &comma());
        assert!(d.hits.iter().any(|h| h.category == Some(0)));
        // The legend names the series of the y values.
        assert!(texts(&d).contains(&"Region 2".to_string()));
    }

    #[test]
    fn w142_series_share_the_x_values_of_the_first() {
        let mut chart = Chart::new(ChartKind::Scatter);
        chart.data.insert_row(2, "Region 3".into());
        for c in 0..4 {
            chart.data.set(2, c, Some(10.0 * c as f64));
        }
        chart.share_x = true;
        let d = draw(&chart, 400.0, 300.0, &rough_width, &comma());
        // Two series of four points, each point of a category on the
        // same x.
        assert_eq!(d.hits.iter().filter(|h| h.category.is_some()).count(), 8);
        for c in 0..4 {
            let (a, b) = (hit(&d, 0, c), hit(&d, 1, c));
            assert!((a.0 - b.0).abs() < 0.01);
        }
        let t = texts(&d);
        assert!(t.contains(&"Region 2".to_string()));
        assert!(t.contains(&"Region 3".to_string()));
    }

    #[test]
    fn w143_the_axes_of_a_scatter_take_their_own_settings() {
        // The plain lines of a colour, as (from, to).
        let lines = |d: &Drawing, color: Rgba, dashed: bool| -> Vec<((f32, f32), (f32, f32))> {
            d.marks
                .iter()
                .filter_map(|m| match m {
                    Mark::Shape {
                        path,
                        fill: None,
                        stroke: Some((_, c, dashes)),
                        ..
                    } if *c == color && dashes.is_empty() != dashed => match path.as_slice() {
                        [PathOp::Move(x0, y0), PathOp::Line(x1, y1)] => {
                            Some(((*x0, *y0), (*x1, *y1)))
                        }
                        _ => None,
                    },
                    _ => None,
                })
                .collect()
        };
        let axis = Rgba::rgb(0x77, 0x76, 0x7b);
        let grid = Rgba::rgb(0xd0, 0xd0, 0xd0);
        let mut chart = Chart::new(ChartKind::Scatter);
        let d = draw(&chart, 400.0, 300.0, &rough_width, &comma());
        // As Pages 15.4 starts: the line of x and not that of y, no tick
        // marks, the least values written.
        let shown = lines(&d, axis, false);
        assert_eq!(shown.len(), 1, "{shown:?}");
        assert_eq!(shown[0].0.1, shown[0].1.1);
        assert!(texts(&d).contains(&"0".to_owned()));
        assert!(lines(&d, grid, true).is_empty());

        chart.x_axis.line = false;
        chart.value_axis.line = true;
        chart.x_axis.ticks = true;
        chart.value_axis.min_label = false;
        chart.x_axis.min_label = false;
        chart.x_axis.minor_gridlines = true;
        chart.x_axis.number.prefix = "R$".into();
        let d = draw(&chart, 400.0, 300.0, &rough_width, &comma());
        let shown = lines(&d, axis, false);
        // The line of y stands; the ticks of x hang under the plot.
        let (standing, short): (Vec<_>, Vec<_>) =
            shown.iter().partition(|(a, b)| (b.1 - a.1).abs() > 10.0);
        assert_eq!(standing.len(), 1, "{shown:?}");
        assert!(short.len() >= 2 && short.iter().all(|(a, b)| a.0 == b.0 && b.1 - a.1 == 3.0));
        // Minor gridlines between the steps of x, dashed and standing.
        let minor = lines(&d, grid, true);
        assert!(!minor.is_empty());
        assert!(minor.iter().all(|(a, b)| a.0 == b.0));
        let t = texts(&d);
        assert!(!t.contains(&"0".to_owned()), "{t:?}");
        assert!(t.iter().any(|s| s.starts_with("R$")), "{t:?}");
    }

    #[test]
    fn b_087_minor_steps_and_label_angles() {
        let dashed = |d: &Drawing| {
            d.marks
                .iter()
                .filter(|m| matches!(m, Mark::Shape { stroke: Some((_, _, dashes)), .. } if !dashes.is_empty()))
                .count()
        };
        let mut chart = Chart::new(ChartKind::Column);
        chart.value_axis.minor_gridlines = true;
        let one = dashed(&draw(&chart, 400.0, 300.0, &rough_width, &comma()));
        assert!(one > 0);
        chart.value_axis.minor_steps = 3;
        let three = dashed(&draw(&chart, 400.0, 300.0, &rough_width, &comma()));
        assert_eq!(three, one * 3);

        // The lowest a label of the categories sits, and its angle.
        let names: Vec<String> = (0..chart.category_count())
            .map(|c| chart.category_name(c).to_owned())
            .collect();
        let category = |d: &Drawing| -> Vec<(f32, f32, Align)> {
            d.marks
                .iter()
                .filter_map(|m| match m {
                    Mark::Text {
                        text,
                        y,
                        angle,
                        align,
                        ..
                    } if names.contains(text) => Some((*y, *angle, *align)),
                    _ => None,
                })
                .collect()
        };
        let level = category(&draw(&chart, 400.0, 300.0, &rough_width, &comma()));
        assert!(
            level
                .iter()
                .all(|(_, a, al)| *a == 0.0 && *al == Align::Middle)
        );
        chart.category_axis.label_angle = 45;
        let turned = category(&draw(&chart, 400.0, 300.0, &rough_width, &comma()));
        assert_eq!(turned.len(), level.len());
        // Written up to the right, they end at their category and take
        // more room, so the plot stands higher.
        assert!(
            turned
                .iter()
                .all(|(_, a, al)| *a == 45.0 && *al == Align::End)
        );
        assert!(turned[0].0 < level[0].0, "{turned:?} {level:?}");
        chart.category_axis.label_angle = -45;
        let down = category(&draw(&chart, 400.0, 300.0, &rough_width, &comma()));
        assert!(
            down.iter()
                .all(|(_, a, al)| *a == -45.0 && *al == Align::Start)
        );

        // Turned, long labels stay in the chart, on its left and right.
        let n = chart.data.cols.len();
        chart.data.cols[0] = "The northeast region".into();
        chart.data.cols[n - 1] = "The southwest region".into();
        let names = chart.data.cols.clone();
        for angle in [45, 90, -45, -90] {
            chart.category_axis.label_angle = angle;
            let d = draw(&chart, 400.0, 300.0, &rough_width, &comma());
            let mut seen = 0;
            for m in &d.marks {
                if let Mark::Text {
                    x,
                    text,
                    size,
                    angle: a,
                    align,
                    ..
                } = m
                    && names.contains(text)
                {
                    seen += 1;
                    let reach = rough_width(text, *size) * a.to_radians().cos();
                    let (left, right) = match align {
                        Align::End => (x - reach, *x),
                        _ => (*x, x + reach),
                    };
                    assert!(
                        left >= -0.5 && right <= 400.5,
                        "{angle} {text} {left} {right}"
                    );
                }
            }
            assert_eq!(seen, n);
        }

        // The labels of a value axis turn too, centred on their ticks.
        chart.value_axis.label_angle = 90;
        let d = draw(&chart, 400.0, 300.0, &rough_width, &comma());
        assert!(d.marks.iter().any(|m| matches!(
            m,
            Mark::Text { text, angle, align: Align::Middle, .. } if text == "0" && *angle == 90.0
        )));
    }

    #[test]
    fn b_086_3d_bars_can_be_cylinders() {
        let curved = |d: &Drawing, color: Rgba| {
            d.marks.iter().any(|m| match m {
                Mark::Shape {
                    path,
                    fill: Some(SeriesFill::Color(c)),
                    ..
                } if *c == color => path.iter().any(|op| matches!(op, PathOp::Curve(..))),
                _ => false,
            })
        };
        for kind in [ChartKind::Column, ChartKind::Bar] {
            let mut chart = Chart::new(kind);
            chart.three_d = true;
            let color = chart.style(0).color();
            let boxes = draw(&chart, 300.0, 200.0, &rough_width, &comma());
            assert!(!curved(&boxes, color), "{kind:?}");
            chart.scene.bar_shape = BarShape::Cylinder;
            let round = draw(&chart, 300.0, 200.0, &rough_width, &comma());
            assert!(curved(&round, color), "{kind:?}");
            // As many bars to click as before.
            assert_eq!(round.hits.len(), boxes.hits.len());
            // A flat chart keeps its bars.
            chart.three_d = false;
            let flat = draw(&chart, 300.0, 200.0, &rough_width, &comma());
            assert!(!curved(&flat, color), "{kind:?}");
        }
    }

    #[test]
    fn w145_bars_get_rounded_ends() {
        let curved = |path: &[PathOp]| path.iter().any(|op| matches!(op, PathOp::Curve(..)));
        let mut chart = Chart::new(ChartKind::StackedColumn);
        chart.legend = false;
        let (first, second) = (chart.style(0).color(), chart.style(1).color());
        let d = draw(&chart, 300.0, 200.0, &rough_width, &comma());
        assert!(!curved(&filled_with(&d, first)[0]));
        chart.corner_radius = 30;
        let d = draw(&chart, 300.0, 200.0, &rough_width, &comma());
        assert!(filled_with(&d, first).iter().all(|p| curved(p)));
        assert!(filled_with(&d, second).iter().all(|p| curved(p)));
        // Outside Corners Only rounds the top of the stack alone.
        chart.outside_corners_only = true;
        let d = draw(&chart, 300.0, 200.0, &rough_width, &comma());
        assert!(filled_with(&d, first).iter().all(|p| !curved(p)));
        let top = &filled_with(&d, second)[0];
        assert!(curved(top));
        // Its bottom corners stay square: the lowest points are corners.
        let pts = points(top);
        let bottom = pts.iter().map(|p| p.1).fold(f32::MIN, f32::max);
        assert_eq!(
            pts.iter().filter(|p| (p.1 - bottom).abs() < 0.01).count(),
            2
        );
    }

    #[test]
    fn w141_w145_review_of_273() {
        // A hidden negative bubble leaves the others their size.
        let mut chart = Chart::new(ChartKind::Bubble);
        chart.legend = false;
        let radius = |chart: &Chart| {
            let d = draw(chart, 400.0, 300.0, &rough_width, &comma());
            hit(&d, 0, 2).2 / 2.0
        };
        let before = radius(&chart);
        chart.data.set(2, 0, Some(-1000.0));
        assert!((radius(&chart) - before).abs() < 0.01);
        // No bubble spills over the frame of the plot.
        let d = draw(&chart, 400.0, 300.0, &rough_width, &comma());
        for h in &d.hits {
            let (x, y, w, hh) = h.rect;
            assert!(x >= 0.0 && y >= 0.0 && x + w <= 400.0 && y + hh <= 300.0);
        }
        // The labels of a donut stay on its ring.
        let mut donut = Chart::new(ChartKind::Donut);
        donut.legend = false;
        donut.inner_radius = 90;
        donut.series[0].labels.show = true;
        let d = draw(&donut, 300.0, 300.0, &rough_width, &comma());
        let label = d
            .marks
            .iter()
            .find_map(|m| match m {
                Mark::Text { x, y, text, .. } if text.ends_with('%') => Some((*x, *y)),
                _ => None,
            })
            .unwrap();
        let all: Vec<(f32, f32)> = d
            .marks
            .iter()
            .filter_map(|m| match m {
                Mark::Shape {
                    path,
                    fill: Some(_),
                    ..
                } => Some(points(path)),
                _ => None,
            })
            .flatten()
            .collect();
        let (x0, x1) = all
            .iter()
            .fold((f32::MAX, f32::MIN), |a, p| (a.0.min(p.0), a.1.max(p.0)));
        let (y0, y1) = all
            .iter()
            .fold((f32::MAX, f32::MIN), |a, p| (a.0.min(p.1), a.1.max(p.1)));
        let (cx0, cy0, r) = ((x0 + x1) / 2.0, (y0 + y1) / 2.0, (x1 - x0) / 2.0);
        let dist = ((label.0 - cx0).powi(2) + (label.1 - cy0).powi(2)).sqrt();
        assert!(dist > r * 0.85, "{dist} {r}");
        // A column under a fixed minimum grows down, rounded at its end.
        let mut column = Chart::new(ChartKind::Column);
        column.legend = false;
        column.corner_radius = 30;
        column.outside_corners_only = true;
        column.value_axis.min = Some(desk_table::Num(50.0));
        column.data.set(0, 0, Some(30.0));
        let d = draw(&column, 300.0, 200.0, &rough_width, &comma());
        let bar = &filled_with(&d, column.style(0).color())[0];
        let pts = points(bar);
        let top = pts.iter().map(|p| p.1).fold(f32::MAX, f32::min);
        let bottom = pts.iter().map(|p| p.1).fold(f32::MIN, f32::max);
        let curves: Vec<f32> = bar
            .iter()
            .filter_map(|op| match *op {
                PathOp::Curve(.., y) => Some(y),
                _ => None,
            })
            .collect();
        assert!(!curves.is_empty());
        assert!(curves.iter().all(|y| *y >= (top + bottom) / 2.0 - 0.01));
        // A missing value breaks the line of a radar, which is not filled.
        let mut radar = Chart::new(ChartKind::Radar);
        radar.legend = false;
        radar.data.set(0, 1, None);
        let d = draw(&radar, 300.0, 300.0, &rough_width, &comma());
        // Only its marks, which are circles, are filled.
        assert!(
            filled_with(&d, radar.style(0).color())
                .iter()
                .all(|p| p.iter().any(|op| matches!(op, PathOp::Curve(..))))
        );
    }

    #[test]
    fn w145_3d_bars_and_pies_are_beveled() {
        for kind in [ChartKind::Column, ChartKind::Pie] {
            let mut chart = Chart::new(kind);
            chart.three_d = true;
            let plain = draw(&chart, 300.0, 200.0, &rough_width, &comma())
                .marks
                .len();
            chart.scene.bevel = true;
            let beveled = draw(&chart, 300.0, 200.0, &rough_width, &comma())
                .marks
                .len();
            assert!(beveled > plain, "{kind:?}");
        }
    }

    #[test]
    fn grf_04_changing_the_kind_resets_series_marks() {
        let mut chart = Chart::new(ChartKind::Column);
        chart.series[0].labels.show = true;
        chart.value_axis.gridlines = false;
        chart.series[0].trend = Some(Trendline {
            kind: TrendKind::Linear,
            show_equation: false,
            show_r_squared: false,
            label: String::new(),
            color: None,
            ..Trendline::new(TrendKind::Linear)
        });
        chart.set_kind(ChartKind::StackedColumn, "");
        assert!(!chart.series[0].labels.show);
        assert!(!chart.value_axis.gridlines);
        assert!(chart.series[0].trend.is_none());
    }

    fn hit(d: &Drawing, series: usize, category: usize) -> (f32, f32, f32, f32) {
        d.hits
            .iter()
            .find(|h| h.series == series && h.category == Some(category))
            .map(|h| h.rect)
            .expect("a hit for the bar")
    }

    #[test]
    fn grf_02_series_in_rows_or_in_columns() {
        let mut chart = Chart::new(ChartKind::Column);
        assert_eq!((chart.series_count(), chart.category_count()), (2, 4));
        chart.series_in_rows = false;
        assert_eq!((chart.series_count(), chart.category_count()), (4, 2));
        let d = draw(&chart, 300.0, 200.0, &rough_width, &comma());
        let mut series: Vec<usize> = d.hits.iter().map(|h| h.series).collect();
        series.dedup();
        series.sort_unstable();
        series.dedup();
        assert_eq!(series, [0, 1, 2, 3]);
        assert!(texts(&d).contains(&"2010".to_string()));
    }

    #[test]
    fn grf_05_edited_data_redraws() {
        let mut chart = Chart::new(ChartKind::Column);
        let before = hit(&draw(&chart, 300.0, 200.0, &rough_width, &comma()), 0, 0);
        chart.data.set(0, 0, Some(90.0));
        let after = hit(&draw(&chart, 300.0, 200.0, &rough_width, &comma()), 0, 0);
        assert!(after.3 > before.3 * 4.0, "{before:?} {after:?}");
    }

    #[test]
    fn grf_09_a_larger_frame_draws_larger() {
        let chart = Chart::new(ChartKind::Column);
        let small = hit(&draw(&chart, 300.0, 200.0, &rough_width, &comma()), 1, 3);
        let large = hit(&draw(&chart, 600.0, 400.0, &rough_width, &comma()), 1, 3);
        assert!(large.2 > small.2 * 1.8 && large.3 > small.3 * 1.8);
    }

    #[test]
    fn grf_11_series_fill() {
        let mut chart = Chart::new(ChartKind::Column);
        let red = Rgba::rgb(200, 0, 0);
        chart.series[0].fill = SeriesFill::Color(red);
        let d = draw(&chart, 300.0, 200.0, &rough_width, &comma());
        assert!(d.marks.iter().any(|m| matches!(
            m,
            Mark::Shape { fill: Some(SeriesFill::Color(c)), .. } if *c == red
        )));
    }

    #[test]
    fn grf_16_columns_stand_and_bars_lie() {
        let column = hit(
            &draw(
                &Chart::new(ChartKind::Column),
                300.0,
                200.0,
                &rough_width,
                &comma(),
            ),
            0,
            3,
        );
        assert!(column.3 > column.2, "{column:?}");
        let bar = hit(
            &draw(
                &Chart::new(ChartKind::Bar),
                300.0,
                200.0,
                &rough_width,
                &comma(),
            ),
            0,
            3,
        );
        assert!(bar.2 > bar.3, "{bar:?}");
    }

    fn lines_and_fills(d: &Drawing) -> (usize, usize) {
        let lines = d
            .marks
            .iter()
            .filter(|m| {
                matches!(
                    m,
                    Mark::Shape {
                        fill: None,
                        stroke: Some(_),
                        ..
                    }
                )
            })
            .count();
        (lines, shapes(d))
    }

    #[test]
    fn grf_17_lines_stroke_and_areas_fill() {
        let line = lines_and_fills(&draw(
            &Chart::new(ChartKind::Line),
            300.0,
            200.0,
            &rough_width,
            &comma(),
        ));
        assert!(line.0 >= 2, "{line:?}");
        let area = draw(
            &Chart::new(ChartKind::Area),
            300.0,
            200.0,
            &rough_width,
            &comma(),
        );
        assert!(shapes(&area) >= 2);
    }

    #[test]
    fn grf_19_mixed_draws_columns_and_a_line() {
        let mut chart = Chart::new(ChartKind::Mixed);
        chart.series[0].kind = SeriesKind::Column;
        chart.series[1].kind = SeriesKind::Line;
        let (lines, fills) = lines_and_fills(&draw(&chart, 300.0, 200.0, &rough_width, &comma()));
        assert!(lines >= 1 && fills >= 4, "{lines} {fills}");
    }

    /// The lines of a drawing, with their paths.
    type Ruled = (
        Vec<PathOp>,
        (f32, Rgba, Vec<f32>),
        Option<Shadow>,
        (LineEnd, LineEnd),
    );

    fn ruled(chart: &Chart, color: Rgba) -> Vec<Ruled> {
        let d = draw(chart, 300.0, 200.0, &rough_width, &comma());
        d.marks
            .into_iter()
            .filter_map(|m| match m {
                Mark::Shape {
                    path,
                    fill: None,
                    stroke: Some(stroke),
                    shadow,
                    ends,
                    ..
                } if stroke.1 == color => Some((path, stroke, shadow, ends)),
                _ => None,
            })
            .collect()
    }

    const RED: Rgba = Rgba::rgb(200, 0, 0);
    const TEAL: Rgba = Rgba::rgb(0, 128, 128);

    fn look(color: Rgba) -> ChartLine {
        ChartLine {
            line: Border {
                width: 1_500,
                color,
                style: LineStyle::Dotted,
            },
            shadow: Some(DEFAULT_SHADOW),
        }
    }

    #[test]
    fn t121_the_gridlines_have_a_line_and_a_shadow() {
        // B-123 AC-1. T121: the gridlines of each axis, in every kind of
        // chart that has them.
        let kinds = [
            ChartKind::Column,
            ChartKind::StackedBar,
            ChartKind::TwoAxis,
            ChartKind::Scatter,
        ];
        for kind in kinds {
            let mut chart = Chart::new(kind);
            chart.value_axis.minor_gridlines = true;
            chart.value_axis.grid = look(RED);
            chart.value_axis.minor_grid = look(TEAL);
            let axis = &mut chart.category_axis;
            (axis.gridlines, axis.grid) = (true, look(Rgba::WHITE));
            let axis = &mut chart.x_axis;
            (axis.gridlines, axis.grid) = (true, look(Rgba::WHITE));
            for color in [RED, TEAL, Rgba::WHITE] {
                let lines = ruled(&chart, color);
                assert!(lines.len() >= 3, "{kind:?} {color:?} {lines:?}");
                for (_, stroke, shadow, _) in lines {
                    assert_eq!(stroke, (1.5, color, vec![1.5, 1.5]), "{kind:?}");
                    assert_eq!(shadow, Some(DEFAULT_SHADOW), "{kind:?}");
                }
            }
            // A line of no width is not drawn, for Cairo draws one as thin
            // as it can.
            chart.value_axis.grid.line.width = 0;
            assert!(ruled(&chart, RED).is_empty(), "{kind:?}");
        }
        let mut chart = Chart::new(ChartKind::Radar);
        chart.value_axis.grid = look(RED);
        chart.category_axis.radial = look(TEAL);
        assert!(ruled(&chart, RED).len() >= 3);
        assert_eq!(ruled(&chart, TEAL).len(), chart.category_count());
        assert_eq!(ruled(&chart, TEAL)[0].1, (1.5, TEAL, vec![1.5, 1.5]));
    }

    #[test]
    fn t121_the_tick_marks_are_inside_centred_or_outside() {
        // B-123 AC-2. T121.
        let marks = |kind: ChartKind, place: TickPlace| {
            let mut chart = Chart::new(kind);
            let axes = [&mut chart.value_axis, &mut chart.x_axis];
            for axis in axes {
                (axis.ticks, axis.tick_place, axis.line) = (true, place, false);
            }
            let axis = &mut chart.category_axis;
            (axis.ticks, axis.tick_place, axis.line) = (true, place, false);
            let of_y = |path: &[PathOp]| match *path {
                [PathOp::Move(a, y), PathOp::Line(b, z)] if y == z => Some((a, b)),
                _ => None,
            };
            let lines = ruled(&chart, AXIS_COLOR);
            assert!(lines.len() >= 8, "{kind:?} {place:?}");
            lines.iter().find_map(|l| of_y(&l.0)).unwrap()
        };
        for kind in [ChartKind::Column, ChartKind::Bar, ChartKind::Scatter] {
            let outside = marks(kind, TickPlace::Outside);
            let edge = outside.0;
            assert_eq!(outside, (edge, edge - 3.0), "{kind:?}");
            assert_eq!(marks(kind, TickPlace::Centered), (edge + 1.5, edge - 1.5));
            assert_eq!(marks(kind, TickPlace::Inside), (edge + 3.0, edge));
        }
    }

    #[test]
    fn t124_error_bars_have_a_line_and_ends() {
        // B-123 AC-3. T124.
        let bars = ErrorBars {
            line: look(RED),
            fit: false,
            ..ErrorBars::new(ErrorAmount::Fixed(Num(5.0)))
        };
        let open = ErrorBars {
            line: look(TEAL),
            ends: LineEnd::OpenCircle,
            ..bars.clone()
        };
        for kind in [ChartKind::Column, ChartKind::Bar, ChartKind::Line] {
            let mut chart = Chart::new(kind);
            chart.series[0].errors = Some(bars.clone());
            chart.series[1].errors = Some(open.clone());
            for (color, end) in [(RED, LineEnd::Bar), (TEAL, LineEnd::OpenCircle)] {
                let lines = ruled(&chart, color);
                assert_eq!(lines.len(), chart.category_count(), "{kind:?}");
                assert_eq!(lines[0].1, (1.5, color, vec![1.5, 1.5]));
                assert_eq!((lines[0].2, lines[0].3), (Some(DEFAULT_SHADOW), (end, end)));
            }
        }
        // A point has them along x and along y at once.
        for kind in [ChartKind::Scatter, ChartKind::Bubble] {
            let mut chart = Chart::new(kind);
            let look = &mut chart.series[1];
            (look.errors, look.x_errors) = (Some(bars.clone()), Some(open.clone()));
            let level = |color| {
                let lines = ruled(&chart, color);
                assert!(!lines.is_empty(), "{kind:?}");
                lines.iter().all(|line| match line.0[..] {
                    [PathOp::Move(_, y), PathOp::Line(_, z)] => y == z,
                    _ => false,
                })
            };
            assert!(level(TEAL) && !level(RED), "{kind:?}");
        }
    }

    #[test]
    fn t124_trendlines_and_reference_lines_have_a_line_and_a_shadow() {
        // B-123 AC-4. T124, T125.
        let mut chart = Chart::new(ChartKind::Line);
        chart.series[0].trend = Some(Trendline {
            color: Some(RED),
            width: 3_000,
            style: LineStyle::Solid,
            shadow: Some(DEFAULT_SHADOW),
            ..Trendline::new(TrendKind::Linear)
        });
        chart.value_axis.reference_lines.push(ReferenceLine {
            line: look(TEAL),
            text: None,
            ..reference(ReferenceKind::Average, "")
        });
        let [trend] = &ruled(&chart, RED)[..] else {
            panic!("one trendline")
        };
        assert_eq!(
            (&trend.1, trend.2),
            (&(3.0, RED, vec![]), Some(DEFAULT_SHADOW))
        );
        let [line] = &ruled(&chart, TEAL)[..] else {
            panic!("one line")
        };
        assert_eq!(
            (&line.1, line.2),
            (&(1.5, TEAL, vec![1.5, 1.5]), Some(DEFAULT_SHADOW))
        );
    }

    #[test]
    fn t124_a_moving_average_shows_its_name_alone() {
        // B-123 AC-6. T124: the name was left out with the equation.
        let mut chart = Chart::new(ChartKind::Line);
        chart.series[0].trend = Some(Trendline {
            show_equation: true,
            show_r_squared: true,
            label: "Smooth".into(),
            ..Trendline::new(TrendKind::MovingAverage(2))
        });
        let written = texts(&draw(&chart, 300.0, 200.0, &rough_width, &comma()));
        assert!(written.contains(&"Smooth".to_owned()), "{written:?}");
        assert!(
            !written
                .iter()
                .any(|t| t.contains("R²") || t.contains("y ="))
        );
    }

    #[test]
    fn t126_the_lines_of_a_series_are_dashed_and_its_symbols_outlined() {
        // B-123 AC-5. T126.
        let mut chart = Chart::new(ChartKind::Line);
        chart.legend = false;
        let look = &mut chart.series[0];
        look.fill = SeriesFill::Color(RED);
        look.line_style = LineStyle::Dashed;
        look.symbol = Symbol::InvertedTriangle;
        look.symbol_stroke = Some(Border {
            width: 1_000,
            color: TEAL,
            style: LineStyle::Dashed,
        });
        let outlined = |chart: &Chart, color: Rgba| {
            let d = draw(chart, 300.0, 200.0, &rough_width, &comma());
            let marks = d.marks.into_iter().filter_map(|m| match m {
                Mark::Shape {
                    path,
                    fill: Some(_),
                    stroke: Some(stroke),
                    ..
                } if stroke.1 == color => Some((path, stroke.2)),
                _ => None,
            });
            marks.collect::<Vec<_>>()
        };
        assert_eq!(ruled(&chart, RED)[0].1, (2.0, RED, vec![4.0, 4.0]));
        let symbols = outlined(&chart, TEAL);
        assert_eq!(symbols.len(), chart.category_count());
        assert_eq!(symbols[0].1, [2.0, 2.0]);
        // Its corner is under its side.
        let [PathOp::Move(_, corner), PathOp::Line(_, side), ..] = symbols[0].0[..] else {
            panic!("a triangle");
        };
        assert!(corner > side);
        chart.series[0].symbol_stroke = None;
        assert!(outlined(&chart, TEAL).is_empty());
        let mut chart = Chart::new(ChartKind::Column);
        chart.series[0].stroke = Some((1_000, TEAL));
        chart.series[0].stroke_style = LineStyle::Dotted;
        assert_eq!(outlined(&chart, TEAL)[0].1, [1.0, 1.0]);
    }

    #[test]
    fn t126_what_a_series_does_not_have_is_not_drawn() {
        // C5-chart-panes AC-38 to AC-41. T126.
        let nothing = || SeriesFill::from(None);
        let outlined = |chart: &Chart, color: Rgba| {
            let own = |mark: &&Mark| matches!(mark, Mark::Shape { stroke: Some(stroke), .. } if stroke.1 == color);
            drawn(chart).iter().filter(own).count()
        };
        // A bar with no fill has its outline alone, in the legend too.
        let mut chart = Chart::new(ChartKind::Column);
        let own = chart.style(0).color();
        assert_eq!(
            filled(&chart)
                .iter()
                .filter(|(f, _)| *f == SeriesFill::Color(own))
                .count(),
            5
        );
        chart.series[0].fill = nothing();
        chart.set_outline(0, Some(Border::solid(4_000, RED)));
        assert!(!filled(&chart).iter().any(|(fill, _)| *fill == nothing()));
        let lines = ruled(&chart, RED);
        assert_eq!(lines.len(), 5);
        // That of the legend is thinner.
        let mut widths: Vec<f32> = lines.iter().map(|line| line.1.0).collect();
        widths.sort_by(f32::total_cmp);
        assert!(widths[0] > 1.0 && widths[0] < 4.0, "{widths:?}");
        assert_eq!(widths[1..], [4.0; 4]);
        for kind in [ChartKind::Pie, ChartKind::Donut, ChartKind::Bubble] {
            let mut chart = Chart::new(kind);
            chart.legend = false;
            let first = outlined(&chart, Rgba::WHITE);
            chart.set_outline(if kind == ChartKind::Bubble { 1 } else { 0 }, None);
            assert!(outlined(&chart, Rgba::WHITE) < first, "{kind:?}");
        }
        // A line can hide and leave its marks, which have a fill of their own.
        for kind in [ChartKind::Line, ChartKind::Radar] {
            let mut chart = Chart::new(kind);
            chart.set_line(0, Some(Border::solid(2_000, RED)));
            let shown = ruled(&chart, RED).len();
            assert!(shown > 0, "{kind:?}");
            let gradient = SeriesFill::Fill(CellFill::Gradient {
                from: TEAL,
                to: RED,
                angle: 0,
            });
            chart.series[0].symbol_fill = Some(gradient.clone());
            chart.set_line(0, None);
            assert!(ruled(&chart, RED).is_empty(), "{kind:?}");
            let marks = |chart: &Chart, fill: &SeriesFill| {
                filled(chart).iter().filter(|(own, _)| own == fill).count()
            };
            assert!(
                marks(&chart, &gradient) >= chart.category_count(),
                "{kind:?}"
            );
            chart.series[0].symbol_fill = Some(nothing());
            assert_eq!(marks(&chart, &gradient) + marks(&chart, &nothing()), 0);
        }
    }

    #[test]
    fn t126_an_area_has_its_own_symbols_and_a_point_can_have_none() {
        // C5-chart-panes AC-26. T126.
        let squares = |chart: &Chart, size: f32| {
            let square = |mark: &&Mark| match mark {
                Mark::Shape { path, .. } => {
                    let all = points(path);
                    all.len() == 4 && (all[1].0 - all[0].0 - size).abs() < 0.01
                }
                _ => false,
            };
            drawn(chart).iter().filter(square).count()
        };
        for kind in [ChartKind::Area, ChartKind::StackedArea] {
            let mut chart = Chart::new(kind);
            chart.legend = false;
            // That of its lines is not of its areas.
            chart.series[0].symbol = Symbol::Square;
            chart.series[0].symbol_size = 11;
            assert_eq!(squares(&chart, 11.0), 0, "{kind:?}");
            chart.series[0].area_symbol = Symbol::Square;
            assert_eq!(squares(&chart, 11.0), 4, "{kind:?}");
            chart.three_d = true;
            assert_eq!(squares(&chart, 11.0), 0, "{kind:?}");
        }
        let mut chart = Chart::new(ChartKind::Scatter);
        chart.legend = false;
        let look = &mut chart.series[1];
        (look.symbol, look.symbol_size) = (Symbol::Square, 0);
        assert_eq!(squares(&chart, 6.0), 4);
        // An automatic size goes with the line.
        chart.series[1].line_width = 4_000;
        assert_eq!(squares(&chart, 12.0), 4);
        chart.series[1].symbol = Symbol::None;
        let all = drawn(&chart).len();
        chart.series[1].symbol = Symbol::Circle;
        assert_eq!(drawn(&chart).len(), all + 4);
    }

    fn drawn(chart: &Chart) -> Vec<Mark> {
        draw(chart, 300.0, 200.0, &rough_width, &comma()).marks
    }

    /// The fills and the shadows of the shapes of a chart.
    fn filled(chart: &Chart) -> Vec<(SeriesFill, Option<Shadow>)> {
        let marks = drawn(chart).into_iter();
        let fills = marks.filter_map(|m| match m {
            Mark::Shape {
                fill: Some(fill),
                shadow,
                ..
            } => Some((fill, shadow)),
            _ => None,
        });
        fills.collect()
    }

    #[test]
    fn t131_the_plot_has_a_background_and_a_border() {
        // B-123 AC-8. T131.
        let fill = CellFill::Gradient {
            from: RED,
            to: TEAL,
            angle: 4_500,
        };
        let on = |kind: ChartKind, three_d: bool| {
            let mut chart = Chart::new(kind);
            chart.three_d = three_d;
            chart.background = Some(fill.clone());
            chart.border = Some(Border::solid(2_000, RED));
            let has = filled(&chart)
                .iter()
                .any(|(own, _)| *own == SeriesFill::Fill(fill.clone()));
            (has, ruled(&chart, RED).len())
        };
        for kind in ChartKind::ALL {
            let round = matches!(kind, ChartKind::Pie | ChartKind::Donut | ChartKind::Radar);
            let border = if round { 0 } else { 1 };
            assert_eq!(on(kind, false), (true, border), "{kind:?}");
            if kind.has_3d() {
                assert_eq!(on(kind, true), (false, 0), "{kind:?}");
            }
        }
    }

    #[test]
    fn t126_a_series_has_any_fill_of_an_object() {
        // B-123 AC-9. T126: also in 3D, where its sides are darker.
        let fill = SeriesFill::Fill(CellFill::Gradient {
            from: RED,
            to: TEAL,
            angle: 9_000,
        });
        for kind in ChartKind::ALL {
            let mut chart = Chart::new(kind);
            for style in &mut chart.series {
                style.fill = fill.clone();
            }
            let shapes = filled(&chart)
                .iter()
                .filter(|(own, _)| *own == fill)
                .count();
            // The legend has it, and so do the shapes, but for a point, which
            // has its color, and a line, which has it in the legend too.
            match kind {
                ChartKind::Line => assert_eq!(shapes, 0),
                ChartKind::Scatter => assert!(shapes > 0),
                _ => assert!(shapes > chart.series.len(), "{kind:?}"),
            }
            chart.three_d = kind.has_3d();
            let side = shade(&fill, darker);
            let sides = filled(&chart).iter().any(|(own, _)| *own == side);
            assert_eq!(sides, kind.has_3d(), "{kind:?}");
        }
    }

    #[test]
    fn t126_series_cast_a_shadow_each_or_one_together() {
        // B-123 AC-10. T126, B-304.
        let look = Shadow {
            angle: 90,
            color: TEAL,
            ..DEFAULT_SHADOW
        };
        for kind in ChartKind::ALL {
            let mut chart = Chart::new(kind);
            chart.pie.group_shadow = false;
            assert!(filled(&chart).iter().all(|(_, s)| s.is_none()), "{kind:?}");
            for style in &mut chart.series {
                (style.shadow, style.shadow_look) = (true, look);
            }
            let own = |chart: &Chart| {
                let marks = drawn(chart);
                let cast =
                    |m: &&Mark| matches!(m, Mark::Shape { shadow: Some(s), .. } if *s == look);
                let together: Vec<usize> = marks
                    .iter()
                    .filter_map(|m| match m {
                        Mark::Shadow { shapes, shadow } if *shadow == look => Some(shapes.len()),
                        _ => None,
                    })
                    .collect();
                (marks.iter().filter(cast).count(), together)
            };
            let (each, together) = own(&chart);
            assert!(each >= 1 && together.is_empty(), "{kind:?} {each}");
            (chart.group_shadow, chart.pie.group_shadow) = (true, true);
            let one = matches!(
                kind,
                ChartKind::Pie | ChartKind::Donut | ChartKind::Area | ChartKind::StackedArea
            ) || kind.has_bars();
            assert_eq!(chart.casts_one_shadow(), one, "{kind:?}");
            // The line of a mixed chart keeps its own, as it has no fill.
            let lines = (0..chart.series_count())
                .filter(|s| one && chart.drawn_as(*s) == SeriesKind::Line)
                .count();
            let expected = match one {
                true => (lines, vec![each - lines]),
                false => (each, vec![]),
            };
            assert_eq!(own(&chart), expected, "{kind:?}");
            // An error bar has a shadow of its own all the same.
            if one && kind.has_error_bars() {
                let count = chart.category_count();
                chart.series[0].errors = Some(ErrorBars {
                    line: ChartLine {
                        shadow: Some(look),
                        ..ChartLine::ERROR_BAR
                    },
                    ..ErrorBars::new(ErrorAmount::Fixed(Num(5.0)))
                });
                assert_eq!(own(&chart), (lines + count, vec![each - lines]), "{kind:?}");
            }
        }
    }

    /// The lines of text of a chart as big as `size`, with where each sits.
    fn written(chart: &Chart, size: (f32, f32)) -> Vec<(String, f32, f32, Align, f32)> {
        draw(chart, size.0, size.1, &rough_width, &comma())
            .marks
            .into_iter()
            .filter_map(|m| match m {
                Mark::Text {
                    text,
                    x,
                    y,
                    align,
                    angle,
                    ..
                } => Some((text, x, y, align, angle)),
                _ => None,
            })
            .collect()
    }

    fn find(chart: &Chart, text: &str) -> (f32, f32, Align, f32) {
        let all = written(chart, (400.0, 300.0));
        let found = all.iter().find(|t| t.0 == text);
        let (_, x, y, align, angle) = found.unwrap_or_else(|| panic!("{text}: {all:?}"));
        (*x, *y, *align, *angle)
    }

    fn style_of(format: Format) -> NumberStyle {
        NumberStyle {
            format: Some(format),
            prefix: "~".into(),
            suffix: " t".into(),
        }
    }

    #[test]
    fn t122_the_numbers_of_a_chart_have_the_formats_of_cells() {
        // B-123 AC-12. T122, T121: on the value axis and on the values.
        let number = |negative| Format::Number {
            decimals: Some(1),
            thousands: true,
            negative,
        };
        let percent = Format::Percent {
            decimals: Some(1),
            thousands: false,
            negative: Negative::Minus,
        };
        let scientific = Format::Scientific { decimals: Some(1) };
        let fine = Format::Number {
            decimals: Some(8),
            thousands: true,
            negative: Negative::Minus,
        };
        for (format, value, shown) in [
            (number(Negative::Minus), -1234.0, "-~1.234,0 t"),
            (number(Negative::Parentheses), -1234.0, "(~1.234,0 t)"),
            (percent.clone(), 0.5, "~50,0% t"),
            (scientific, 1234.0, "~1,2E+03 t"),
            (fine, 0.123_456_789, "~0,12345679 t"),
        ] {
            assert_eq!(style_of(format).write(value, &comma()), shown);
        }
        assert_eq!(NumberStyle::default().write(-1234.5, &comma()), "-1.234,5");
        let mut chart = Chart::new(ChartKind::Column);
        chart.value_axis.number = style_of(number(Negative::Minus));
        chart.series[0].labels.show = true;
        chart.series[0].labels.number = style_of(number(Negative::Minus));
        find(&chart, "~100,0 t");
        find(&chart, "~17,0 t");
        // A percentage of parts of a whole is of the whole.
        let mut chart = Chart::new(ChartKind::StackedColumn);
        chart.value_axis.scale = Scale::Percent;
        chart.value_axis.number.format = Some(percent.clone());
        find(&chart, "100,0%");
        let mut chart = Chart::new(ChartKind::Pie);
        chart.series[0].labels.show = true;
        chart.series[0].labels.number.format = Some(percent);
        find(&chart, "23,6%");
    }

    #[test]
    fn t122_the_numbers_of_an_older_chart_stay_as_they_were() {
        // B-123 AC-12: and an older Desk still reads those of now.
        let old = r#"{"decimals":2,"prefix":"$","suffix":"","thousands":false,"parentheses":true}"#;
        let style: NumberStyle = serde_json::from_str(old).unwrap();
        assert_eq!(style.write(-1234.5, &comma()), "($1234,50)");
        let now = serde_json::to_value(&style).unwrap();
        assert_eq!(now["decimals"], 2);
        assert_eq!(
            (&now["thousands"], &now["parentheses"]),
            (&false.into(), &true.into())
        );
        assert_eq!(serde_json::from_value::<NumberStyle>(now).unwrap(), style);
        let plain =
            r#"{"decimals":null,"prefix":"","suffix":"","thousands":true,"parentheses":false}"#;
        let plain: NumberStyle = serde_json::from_str(plain).unwrap();
        assert_eq!(plain, NumberStyle::default());
    }

    #[test]
    fn t123_the_sums_are_past_the_end_of_each_stack() {
        // B-123 AC-13. T123: with a format, a text and a distance of their own.
        for kind in ChartKind::ALL {
            let mut chart = Chart::new(kind);
            chart.summary = Some(crate::model::SummaryLabels::default());
            chart.summary.as_mut().unwrap().number.prefix = "= ".into();
            let sums = |chart: &Chart| {
                let all = written(chart, (400.0, 300.0));
                all.into_iter()
                    .filter(|t| t.0.starts_with("= "))
                    .collect::<Vec<_>>()
            };
            if !kind.is_stacked() {
                assert!(sums(&chart).is_empty(), "{kind:?}");
                continue;
            }
            let near = sums(&chart);
            let of_first: f64 = (0..chart.series_count())
                .filter_map(|s| chart.value(s, 0))
                .sum();
            assert_eq!(near.len(), chart.category_count(), "{kind:?}");
            assert_eq!(near[0].0, format!("= {of_first}"), "{kind:?}");
            let bars = draw(&chart, 400.0, 300.0, &rough_width, &comma()).hits;
            let of = |f: fn(&Hit) -> f32| bars.iter().filter(|h| h.category == Some(0)).map(f);
            if kind == ChartKind::StackedBar {
                let end = of(|h| h.rect.0 + h.rect.2).fold(0.0, f32::max);
                assert!((near[0].1 - end - 3.0).abs() < 0.01, "{kind:?}");
            } else if kind == ChartKind::StackedColumn {
                let end = of(|h| h.rect.1).fold(f32::MAX, f32::min);
                assert!((end - near[0].2 - 3.0).abs() < 0.01, "{kind:?}");
            }
            // The values of the parts stay clear of them.
            let mut full = chart.clone();
            for style in &mut full.series {
                (style.labels.show, style.labels.number.prefix) = (true, "part ".into());
            }
            let sum = sums(&full)[0].clone();
            let own = written(&full, (400.0, 300.0));
            for part in own.iter().filter(|t| t.0.starts_with("part ")) {
                let near = (part.1 - sum.1).abs() < 1.0 && (part.2 - sum.2).abs() < 10.0;
                assert!(!near, "{kind:?} {part:?} {sum:?}");
            }
            // In percent, they still are the sums of the data.
            chart.value_axis.scale = Scale::Percent;
            assert_eq!(sums(&chart)[0].0, near[0].0, "{kind:?}");
            chart.value_axis.scale = Scale::Linear;
            chart.change_text(ChartPart::Summary, |t| t.bold = true);
            assert!(chart.text_of(ChartPart::Summary).bold && !chart.text.bold);
            chart.three_d = true;
            assert_eq!(sums(&chart).len(), near.len(), "{kind:?}");
        }
    }

    #[test]
    fn t122_a_point_tells_its_series_and_any_of_its_values() {
        // B-123 AC-14. T122: nine places beside a point.
        for kind in [ChartKind::Scatter, ChartKind::Bubble] {
            let mut chart = Chart::new(kind);
            let ps = chart.point_series()[0];
            let name = chart.series_name(ps.y).to_owned();
            let labels = |chart: &mut Chart, change: &dyn Fn(&mut ValueLabels)| {
                while chart.series.len() <= ps.y {
                    let next = chart.style(chart.series.len());
                    chart.series.push(next);
                }
                change(&mut chart.series[ps.y].labels);
            };
            labels(&mut chart, &|l| {
                (l.show, l.fit, l.number.suffix) = (true, false, " u".into());
            });
            let value = |chart: &Chart, s: usize| format!("{} u", chart.value(s, 0).unwrap());
            let first = ps.size.unwrap_or(ps.y);
            let at = |chart: &Chart, s: usize| find(chart, &value(chart, s).replace('.', ","));
            let middle = at(&chart, first);
            for (which, s) in [
                (PointValue::X, ps.x),
                (PointValue::Y, ps.y),
                (PointValue::Size, first),
            ] {
                labels(&mut chart, &|l| l.value = Some(which));
                at(&chart, s);
            }
            labels(&mut chart, &|l| l.place = Some(PointPlace::Middle));
            let middle = (middle.0, at(&chart, first).1);
            for (place, right, down) in [
                (PointPlace::TopLeft, -1.0, -1.0),
                (PointPlace::Top, 0.0, -1.0),
                (PointPlace::TopRight, 1.0, -1.0),
                (PointPlace::Left, -1.0, 0.0),
                (PointPlace::Middle, 0.0, 0.0),
                (PointPlace::Right, 1.0, 0.0),
                (PointPlace::BottomLeft, -1.0, 1.0),
                (PointPlace::Bottom, 0.0, 1.0),
                (PointPlace::BottomRight, 1.0, 1.0),
            ] {
                labels(&mut chart, &|l| l.place = Some(place));
                let (x, y, ..) = at(&chart, first);
                let way = |v: f32| if v.abs() < 0.01 { 0.0 } else { v.signum() };
                assert_eq!(
                    (way(x - middle.0), way(y - middle.1)),
                    (right, down),
                    "{kind:?} {place:?}"
                );
            }
            // The name of the series goes over the value, or alone.
            labels(&mut chart, &|l| l.series_name = true);
            chart.legend = false;
            assert!(find(&chart, &name).1 < at(&chart, first).1);
            labels(&mut chart, &|l| l.show = false);
            find(&chart, &name);
        }
    }

    #[test]
    fn t124_the_error_bars_of_a_stack_are_at_the_ends_of_its_parts() {
        // B-123 AC-3. T124.
        let mut chart = Chart::new(ChartKind::StackedColumn);
        chart.series[1].errors = Some(ErrorBars {
            line: look(RED),
            ..ErrorBars::new(ErrorAmount::Fixed(Num(4.0)))
        });
        // The axis has room for a long one, that the data does not reach.
        for far in [4.0, 400.0] {
            chart.set_kind(ChartKind::StackedColumn, "");
            chart.series[1].errors.as_mut().unwrap().amount = ErrorAmount::Fixed(Num(far));
            let bars = ruled(&chart, RED);
            let d = draw(&chart, 300.0, 200.0, &rough_width, &comma());
            assert_eq!(bars.len(), chart.category_count());
            for (c, bar) in bars.iter().enumerate() {
                let ys = points(&bar.0);
                let middle = (ys[0].1 + ys[1].1) / 2.0;
                assert!((middle - hit(&d, 1, c).1).abs() < 0.01, "{far} {c}");
            }
            // A stack of areas has the same ones (PS-1525).
            chart.set_kind(ChartKind::StackedArea, "");
            let ends = |all: &[Ruled]| -> Vec<Vec<f32>> {
                let all = all.iter().map(|bar| points(&bar.0));
                all.map(|bar| bar.iter().map(|at| at.1).collect()).collect()
            };
            assert_eq!(ends(&ruled(&chart, RED)), ends(&bars), "{far}");
        }
    }

    #[test]
    fn t124_error_bars_and_trendlines_are_of_charts_in_2d() {
        // B-123 AC-15. T124: an area has them too, and a stack of areas has
        // not.
        for kind in ChartKind::ALL {
            let mut chart = Chart::new(kind);
            let y = chart.point_series().first().map_or(0, |ps| ps.y);
            while chart.series.len() <= y {
                let next = chart.style(chart.series.len());
                chart.series.push(next);
            }
            chart.series[y].errors = Some(ErrorBars {
                line: look(RED),
                fit: false,
                ..ErrorBars::new(ErrorAmount::Fixed(Num(5.0)))
            });
            let mut trend = Trendline::new(TrendKind::Linear);
            trend.color = Some(TEAL);
            chart.series[y].trend = Some(trend);
            let count = |chart: &Chart| (ruled(chart, RED).len(), ruled(chart, TEAL).len());
            let bars = if kind.has_error_bars() { 4 } else { 0 };
            let line = usize::from(kind.has_trendlines());
            assert_eq!(count(&chart), (bars, line), "{kind:?}");
            if kind.has_3d() {
                chart.three_d = true;
                assert_eq!(count(&chart), (0, 0), "{kind:?}");
                // They take no room of the axis either.
                let tall = |chart: &Chart| draw(chart, 300.0, 200.0, &rough_width, &comma()).hits;
                let mut plain = chart.clone();
                let far = ErrorBars::new(ErrorAmount::Fixed(Num(5000.0)));
                chart.series[y].errors = Some(far);
                plain.series[y].errors = None;
                assert_eq!(tall(&chart), tall(&plain), "{kind:?}");
                // Nor are there marks at its points.
                chart.series[y].symbol = Symbol::Diamond;
                chart.series[y].symbol_fill = Some(SeriesFill::Color(TEAL));
                let marks = filled(&chart);
                let own = SeriesFill::Color(TEAL);
                assert!(marks.iter().all(|(fill, _)| *fill != own), "{kind:?}");
            }
        }
    }

    #[test]
    fn t122_labels_and_error_bars_that_would_cover_others_are_left_out() {
        // B-123 AC-15. T122, T124: on in a new chart.
        for kind in [ChartKind::Column, ChartKind::Line, ChartKind::Scatter] {
            let mut chart = Chart::new(kind);
            assert!(chart.series.iter().all(|s| s.labels.fit), "{kind:?}");
            for style in &mut chart.series {
                style.labels.show = true;
                style.labels.number.suffix = " tonnes of any of the things of it".into();
                let errors = ErrorBars::new(ErrorAmount::Fixed(Num(60.0)));
                assert!(errors.fit);
                style.errors = Some(ErrorBars {
                    line: look(RED),
                    ..errors
                });
            }
            let count = |chart: &Chart| {
                let shown = written(chart, (200.0, 150.0));
                let labels = shown.iter().filter(|t| t.0.ends_with("of it")).count();
                (labels, ruled(chart, RED).len())
            };
            let fitted = count(&chart);
            for style in &mut chart.series {
                style.labels.fit = false;
                style.errors.as_mut().unwrap().fit = false;
            }
            let all = count(&chart);
            assert!(
                fitted.0 >= 1 && fitted.0 < all.0,
                "{kind:?} {fitted:?} {all:?}"
            );
            assert!(
                fitted.1 >= 1 && fitted.1 <= all.1,
                "{kind:?} {fitted:?} {all:?}"
            );
            assert_eq!(fitted.1 < all.1, kind == ChartKind::Line, "{kind:?}");
        }
    }

    #[test]
    fn t121_the_labels_of_categories_fit_and_the_series_are_named_at_the_foot() {
        // B-123 AC-16. T121.
        for (kind, narrow) in [
            (ChartKind::Column, (110.0, 200.0)),
            (ChartKind::Bar, (300.0, 50.0)),
        ] {
            let mut chart = Chart::new(kind);
            chart.legend = false;
            let count = chart.category_count();
            assert!(chart.category_axis.fit);
            let names = |chart: &Chart, size: (f32, f32)| {
                let shown = written(chart, size);
                (0..count)
                    .filter(|c| shown.iter().any(|t| t.0 == chart.category_name(*c)))
                    .collect::<Vec<_>>()
            };
            assert_eq!(names(&chart, (600.0, 600.0)).len(), count, "{kind:?}");
            let few = names(&chart, narrow);
            assert!(few.len() < count && few[0] == 0, "{kind:?} {few:?}");
            chart.category_axis.last = true;
            assert_eq!(names(&chart, narrow).last(), Some(&(count - 1)));
            chart.category_axis.fit = false;
            assert_eq!(names(&chart, narrow).len(), count, "{kind:?}");
            // The names of the series are one for each bar.
            chart.category_axis.series_names = true;
            let name = chart.series_name(0).to_owned();
            let named = |chart: &Chart, size| {
                let shown = written(chart, size);
                shown
                    .into_iter()
                    .filter(|t| t.0 == name)
                    .map(|t| t.4)
                    .collect::<Vec<_>>()
            };
            assert_eq!(named(&chart, (900.0, 400.0)), vec![0.0; count], "{kind:?}");
            let turned = if kind == ChartKind::Column { 90.0 } else { 0.0 };
            assert_eq!(
                named(&chart, (200.0, 200.0)),
                vec![turned; count],
                "{kind:?}"
            );
        }
    }

    #[test]
    fn t121_the_value_axis_in_3d_can_be_at_the_right() {
        // B-123 AC-17. T121.
        let mut chart = Chart::new(ChartKind::Column);
        chart.three_d = true;
        let left = find(&chart, "100");
        chart.value_axis.side = AxisSide::Right;
        let right = find(&chart, "100");
        assert!(left.0 < 60.0 && left.2 == Align::End, "{left:?}");
        assert!(right.0 > 340.0 && right.2 == Align::Start, "{right:?}");
        // A chart in 2D and one of bars have it where it was.
        chart.three_d = false;
        assert_eq!(find(&chart, "100").2, Align::End);
    }

    /// A pie or a donut with names and values that are `distance` away.
    fn labelled(kind: ChartKind, distance: u16, leader: Option<LeaderLines>) -> Chart {
        let mut chart = Chart::new(kind);
        chart.legend = false;
        chart.pie.series_names = true;
        chart.pie.label_distance = distance;
        chart.pie.leader = leader;
        for style in &mut chart.series {
            style.labels.show = true;
        }
        chart
    }

    #[test]
    fn t122_t128_each_slice_has_a_label_of_its_own() {
        // C5-chart-panes AC-32, AC-33. T122, T128.
        for kind in [ChartKind::Pie, ChartKind::Donut] {
            let mut chart = Chart::new(kind);
            chart.legend = false;
            // One switch for all of them, as an earlier Desk had it.
            (chart.pie.series_names, chart.pie.percentages) = (true, true);
            for style in chart.styles_mut() {
                style.labels.show = true;
            }
            chart.styles_mut()[1].labels.number.format = Some(Format::Number {
                decimals: Some(1),
                thousands: true,
                negative: Negative::Minus,
            });
            let shown = |chart: &Chart| texts(&draw(chart, 300.0, 200.0, &rough_width, &comma()));
            let (one, two) = (chart.value(0, 0).unwrap(), chart.value(1, 0).unwrap());
            let whole = one + two;
            let first = format!("{:.0}%", one / whole * 100.0);
            let second = format!("{:.1}%", two / whole * 100.0).replace('.', ",");
            let before = shown(&chart);
            assert_eq!(before, ["Region 1", &first, "Region 2", &second]);
            chart.split_slice_labels();
            assert!(!chart.pie.series_names && !chart.pie.percentages);
            assert_eq!(shown(&chart), before, "{kind:?}");
            // Now one can differ.
            let own = &mut chart.styles_mut()[1].labels;
            (own.series_name, own.number.format) = (false, None);
            own.number.suffix = " kg".into();
            let last = format!("{two} kg").replace('.', ",");
            assert_eq!(shown(&chart), ["Region 1", &first, &last], "{kind:?}");
        }
    }

    #[test]
    fn t128_lines_lead_from_the_slices_to_their_labels() {
        // B-123 AC-18. T128, T130.
        let look = |angled| {
            Some(LeaderLines {
                angled,
                line: look(RED).line,
                ends: (LineEnd::Circle, LineEnd::Arrow),
            })
        };
        for kind in [ChartKind::Pie, ChartKind::Donut] {
            // A label inside its slice has no line.
            assert!(ruled(&labelled(kind, 80, look(false)), RED).is_empty());
            for angled in [false, true] {
                let mut chart = labelled(kind, 130, look(angled));
                let slices = chart.series_count();
                let lines = ruled(&chart, RED);
                assert_eq!(lines.len(), slices, "{kind:?}");
                for (path, _, _, ends) in &lines {
                    assert_eq!(points(path).len(), if angled { 3 } else { 2 });
                    assert_eq!(*ends, (LineEnd::Circle, LineEnd::Arrow));
                }
                // Each label is in the frame and starts at the end of its line.
                let d = draw(&chart, 300.0, 200.0, &rough_width, &comma());
                let shown: Vec<_> = d
                    .marks
                    .iter()
                    .filter_map(|m| match m {
                        Mark::Text {
                            x,
                            text,
                            align,
                            size,
                            ..
                        } => {
                            let wide = rough_width(text, *size);
                            Some(match align {
                                Align::End => (*align, x - wide, *x),
                                _ => (*align, *x, x + wide),
                            })
                        }
                        _ => None,
                    })
                    .collect();
                assert_eq!(shown.len(), 2 * slices);
                for (align, left, right) in &shown {
                    assert!(*align != Align::Middle, "{kind:?}");
                    assert!(*left >= 0.0 && *right <= 300.0, "{left} {right}");
                }
                // Under each other in two columns, with an elbow.
                if angled {
                    chart.data.set(0, 0, Some(1000.0));
                    for s in 1..slices {
                        chart.data.set(s, 0, Some(1.0));
                    }
                    let all = ruled(&chart, RED);
                    let mut ys: Vec<f32> = all.iter().map(|l| points(&l.0)[2].1).collect();
                    ys.sort_by(f32::total_cmp);
                    let tall = chart.text.size as f32 / 1000.0 * 2.0;
                    let one_side = ys.windows(2).all(|w| w[1] - w[0] >= tall);
                    assert!(slices < 3 || one_side, "{ys:?}");
                }
            }
        }
    }

    #[test]
    fn t130_the_title_of_a_donut_can_be_in_its_hole() {
        // B-123 AC-19. T130.
        let mut chart = Chart::new(ChartKind::Donut);
        chart.title = Some("Year".into());
        chart.legend = false;
        let over = find(&chart, "Year");
        chart.pie.title_in_middle = true;
        let (x, y, align, _) = find(&chart, "Year");
        assert!(over.1 < 40.0);
        assert_eq!((x, align), (200.0, Align::Middle));
        assert!((y - 150.0).abs() < 12.0, "{y}");
        // With no slices there is no hole, and the title is over the chart.
        let data = std::mem::take(&mut chart.data.values);
        assert_eq!(find(&chart, "Year").1, over.1);
        chart.data.values = data;
        // A pie has no hole for it.
        chart.kind = ChartKind::Pie;
        assert_eq!(find(&chart, "Year").1, over.1);
    }

    #[test]
    fn t130_a_radar_turns_its_labels_and_has_minor_gridlines() {
        // C5-chart-panes AC-16, AC-18. T130.
        let mut chart = Chart::new(ChartKind::Radar);
        chart.legend = false;
        let first = chart.category_name(0).to_owned();
        let angle_of = |chart: &Chart, text: &str| {
            let d = draw(chart, 400.0, 300.0, &rough_width, &comma());
            d.marks.iter().find_map(|mark| match mark {
                Mark::Text {
                    text: own,
                    angle,
                    y,
                    ..
                } if own == text => Some((*angle, *y)),
                _ => None,
            })
        };
        assert_eq!(angle_of(&chart, &first).unwrap().0, 0.0);
        chart.category_axis.label_angle = 90;
        chart.value_axis.label_angle = 45;
        let (angle, y) = angle_of(&chart, &first).unwrap();
        assert_eq!(angle, 90.0);
        // The whole name stays in the chart, with its middle there.
        let size = chart.text_of(ChartPart::Axis(AxisId::Category)).size as f32 / 1000.0;
        assert!(y >= rough_width(&first, size) / 2.0, "{y}");
        let (_, most) = axis_limits(&chart, AxisId::Value).unwrap();
        let top = chart.value_axis.number.write(most, &comma());
        assert_eq!(angle_of(&chart, &top).unwrap().0, 45.0);
        chart.value_axis.minor_gridlines = true;
        chart.value_axis.minor_steps = 2;
        chart.value_axis.minor_grid = look(RED);
        let steps = value_range(&chart.value_axis, 0.0, most, true)
            .ticks()
            .len()
            - 1;
        assert_eq!(ruled(&chart, RED).len(), steps * 2);
    }

    #[test]
    fn t121_an_axis_of_values_in_3d_has_labels_and_gridlines_alone() {
        // C5-chart-panes AC-11, AC-13, AC-19. T121.
        let mut chart = Chart::new(ChartKind::Column);
        chart.three_d = true;
        let plain = |chart: &Chart| draw(chart, 300.0, 200.0, &rough_width, &comma()).marks;
        let before = plain(&chart);
        let axis = &mut chart.value_axis;
        (axis.line, axis.ticks, axis.minor_gridlines) = (true, true, true);
        axis.label_angle = 45;
        assert!(plain(&chart) == before);
        chart.three_d = false;
        let flat = plain(&chart);
        chart.value_axis.line = false;
        assert!(plain(&chart) != flat);
    }

    #[test]
    fn t121_the_minor_tick_marks_are_half_as_long() {
        // C5-chart-panes AC-19. T121.
        let long = |chart: &Chart| -> Vec<f32> {
            let d = draw(chart, 400.0, 300.0, &rough_width, &comma());
            let ticks = d.marks.iter().filter_map(|mark| match mark {
                Mark::Shape {
                    path,
                    stroke: Some((width, AXIS_COLOR, _)),
                    ..
                } if *width == 0.5 => Some(points(path)),
                _ => None,
            });
            let long = |ends: Vec<(f32, f32)>| (ends[0].0 - ends[1].0).hypot(ends[0].1 - ends[1].1);
            ticks.map(long).collect()
        };
        for kind in [
            ChartKind::Column,
            ChartKind::Bar,
            ChartKind::Scatter,
            ChartKind::Radar,
        ] {
            let mut chart = Chart::new(kind);
            for axis in [&mut chart.value_axis, &mut chart.x_axis] {
                axis.ticks = false;
            }
            (chart.category_axis.ticks, chart.category_axis.line) = (false, false);
            assert!(long(&chart).is_empty(), "{kind:?}");
            chart.value_axis.minor_ticks = true;
            chart.value_axis.minor_steps = 3;
            let (_, most) = axis_limits(&chart, AxisId::Value).unwrap();
            let steps = value_range(&chart.value_axis, 0.0, most, true)
                .ticks()
                .len()
                - 1;
            let minor = long(&chart);
            assert_eq!(minor.len(), steps * 3, "{kind:?}");
            assert!(minor.iter().all(|long| (long - 1.5).abs() < 0.01));
            chart.value_axis.ticks = true;
            let whole = long(&chart)
                .into_iter()
                .filter(|long| (long - 3.0).abs() < 0.01);
            assert!(whole.count() >= steps, "{kind:?}");
        }
    }

    #[test]
    fn t121_the_ends_of_an_axis_are_known() {
        // C5-chart-panes AC-12. T121.
        let mut chart = Chart::new(ChartKind::Column);
        assert_eq!(axis_limits(&chart, AxisId::Value), Some((0.0, 100.0)));
        chart.value_axis.min = Some(Num(-20.0));
        chart.value_axis.max = Some(Num(130.0));
        assert_eq!(axis_limits(&chart, AxisId::Value), Some((-20.0, 130.0)));
        for axis in [AxisId::Second, AxisId::X, AxisId::Category] {
            assert_eq!(axis_limits(&chart, axis), None);
        }
        // Each kind of chart has the ends of the axes that it lists, and writes
        // the last one at the end of the axis.
        for kind in ChartKind::ALL {
            let chart = Chart::new(kind);
            for axis in chart.axes() {
                let ends = axis_limits(&chart, *axis);
                assert_eq!(ends.is_some(), *axis != AxisId::Category, "{kind:?}");
                let Some((least, most)) = ends else { continue };
                assert!(least < most, "{kind:?} {axis:?}");
                let drawn = texts(&draw(&chart, 400.0, 300.0, &rough_width, &comma()));
                let last = chart.values_on(*axis).unwrap().number.write(most, &comma());
                assert!(drawn.contains(&last), "{kind:?} {axis:?}: {last}");
            }
        }
    }

    #[test]
    fn t130_a_radar_has_areas_or_lines_and_turns() {
        // B-123 AC-20. T130.
        let mut chart = Chart::new(ChartKind::Radar);
        chart.legend = false;
        let count = |chart: &Chart| {
            let d = draw(chart, 300.0, 300.0, &rough_width, &comma());
            let own = chart.style(0).color();
            let lines = d.marks.iter().filter(
                |m| matches!(m, Mark::Shape { fill: None, stroke: Some((_, c, _)), .. } if *c == own),
            );
            (filled_with(&d, own).len(), lines.count())
        };
        chart.series[0].symbol = Symbol::None;
        assert_eq!(count(&chart), (1, 1));
        chart.radar.style = RadarStyle::Area;
        assert_eq!(count(&chart), (1, 0));
        chart.radar.style = RadarStyle::Line;
        assert_eq!(count(&chart), (0, 1));
        // The line can be curved, and closes.
        chart.series[0].curved = true;
        let own = chart.style(0).color();
        let path = ruled(&chart, own).remove(0).0;
        let curves = path.iter().filter(|op| matches!(op, PathOp::Curve(..)));
        assert_eq!(curves.count(), chart.category_count());
        assert_eq!(path.last(), Some(&PathOp::Close));
        let ends = points(&path);
        assert_eq!(ends.first(), ends.last());
        // A quarter of a turn takes the first category from the top to the
        // right.
        let first = chart.category_name(0).to_owned();
        let top = find(&chart, &first);
        chart.radar.rotation = 90;
        let right = find(&chart, &first);
        assert_eq!((top.0, top.2), (200.0, Align::Middle));
        assert!(right.0 > 250.0 && right.2 == Align::Start, "{right:?}");
        // The radial lines reach past the grid, and the names go further.
        chart.radar.rotation = 0;
        chart.category_axis.radial = look(RED);
        chart.value_axis.grid = look(TEAL);
        let far = |chart: &Chart, color| {
            let ys = ruled(chart, color).into_iter();
            let ys = ys.flat_map(|l| points(&l.0).into_iter().map(|p| p.1).collect::<Vec<_>>());
            ys.fold(f32::MAX, f32::min)
        };
        assert!((far(&chart, RED) - far(&chart, TEAL)).abs() < 0.01);
        chart.radar.extend = true;
        assert!(far(&chart, RED) < far(&chart, TEAL) - 3.0);
        let near = far(&chart, TEAL) - find(&chart, &first).1;
        chart.radar.label_distance = 50;
        assert!(far(&chart, TEAL) - find(&chart, &first).1 > near + 5.0);
        // It has tick marks along the first radial line and at the ends.
        let ticks = |chart: &Chart| ruled(chart, AXIS_COLOR).len();
        (chart.category_axis.ticks, chart.value_axis.ticks) = (false, false);
        let none = ticks(&chart);
        chart.category_axis.ticks = true;
        assert_eq!(ticks(&chart), none + chart.category_count());
        chart.value_axis.ticks = true;
        assert!(ticks(&chart) > none + chart.category_count());
    }

    #[test]
    fn t116_a_series_of_a_2_axis_chart_goes_by_either_axis() {
        // B-123 AC-21. T116: at first every other one, as in an older file.
        let mut chart = Chart::new(ChartKind::TwoAxis);
        let sides = |chart: &Chart| {
            (0..chart.series_count())
                .map(|s| chart.on_second_axis(s))
                .collect::<Vec<_>>()
        };
        assert!(sides(&chart).starts_with(&[false, true]));
        let top = |chart: &Chart, s: usize| {
            hit(&draw(chart, 400.0, 300.0, &rough_width, &comma()), s, 0).1
        };
        chart.series[0].kind = SeriesKind::Column;
        chart.data.set(0, 0, Some(10.0));
        chart.data.set(1, 0, Some(1000.0));
        let before = top(&chart, 0);
        chart.series[0].second_axis = Some(true);
        assert!(sides(&chart).starts_with(&[true, true]));
        // Beside a thousand, ten is next to nothing.
        assert!(top(&chart, 0) > before + 5.0);
        chart.series[1].second_axis = Some(false);
        assert!(sides(&chart).starts_with(&[true, false]));
        chart.kind = ChartKind::Mixed;
        assert!(sides(&chart).iter().all(|second| !second));
    }

    #[test]
    fn t130_the_bars_of_mixed_and_2_axis_charts_have_round_corners() {
        // B-123 AC-21. T130.
        for kind in ChartKind::ALL {
            let mut chart = Chart::new(kind);
            chart.corner_radius = 40;
            chart.legend = false;
            for style in &mut chart.series {
                (style.kind, style.symbol) = (SeriesKind::Column, Symbol::None);
            }
            let curved = draw(&chart, 300.0, 200.0, &rough_width, &comma())
                .marks
                .iter()
                .any(|m| {
                    matches!(m, Mark::Shape { path, fill: Some(_), .. }
                        if path.iter().any(|op| matches!(op, PathOp::Curve(..))))
                });
            let bubble = kind == ChartKind::Bubble;
            assert_eq!(curved, kind.has_bars() || bubble, "{kind:?}");
        }
    }

    #[test]
    fn t129_the_scene_of_a_chart_in_3d_has_seven_lights() {
        // B-123 AC-22. T129, S134.
        let lights = [
            Lighting::Default,
            Lighting::SoftLight,
            Lighting::SoftFill,
            Lighting::Center,
            Lighting::CenterRight,
            Lighting::CenterLeft,
            Lighting::Glossy,
        ];
        for kind in ChartKind::ALL.into_iter().filter(|kind| kind.has_3d()) {
            let mut seen: Vec<Vec<SeriesFill>> = Vec::new();
            for light in lights {
                let mut chart = Chart::new(kind);
                chart.three_d = true;
                chart.legend = false;
                chart.scene.lighting = light;
                let fills: Vec<_> = filled(&chart).into_iter().map(|(fill, _)| fill).collect();
                assert!(!seen.contains(&fills), "{kind:?} {light:?}");
                seen.push(fills);
            }
        }
        // An older file has the first three names.
        for (old, light) in [
            ("Soft", Lighting::Default),
            ("Strong", Lighting::CenterLeft),
            ("Flat", Lighting::Center),
        ] {
            let read: Lighting = serde_json::from_str(&format!("\"{old}\"")).unwrap();
            assert_eq!(read, light);
        }
    }

    #[test]
    fn t129_s134_each_degree_turns_a_chart_in_3d() {
        // C5-chart-panes AC-76. T129, S134.
        for kind in ChartKind::ALL.into_iter().filter(|kind| kind.has_3d()) {
            let seen = |yaw: i8, pitch: i8| {
                let mut chart = Chart::new(kind);
                chart.three_d = true;
                (chart.scene.yaw, chart.scene.pitch) = (yaw, pitch);
                drawn(&chart)
            };
            for yaw in -45..45 {
                assert_ne!(seen(yaw, 15), seen(yaw + 1, 15), "{kind:?} {yaw}");
            }
            for pitch in 0..45 {
                assert_ne!(seen(20, pitch), seen(20, pitch + 1), "{kind:?} {pitch}");
            }
            // A file with an angle from below shows the chart from its front.
            assert_eq!(seen(20, -90), seen(20, 0), "{kind:?}");
        }
    }

    #[test]
    fn t129_s134_the_boxes_of_a_chart_in_3d_cover_those_behind_them() {
        // C5-chart-panes AC-76. T129, S134.
        for kind in [
            ChartKind::Column,
            ChartKind::StackedColumn,
            ChartKind::Bar,
            ChartKind::StackedBar,
        ] {
            for yaw in [-45, -20, 20, 45] {
                let said = format!("{kind:?} {yaw}");
                let mut chart = Chart::new(kind);
                (chart.three_d, chart.legend) = (true, false);
                (chart.bar_gap, chart.scene.yaw) = (0, yaw);
                let d = draw(&chart, 300.0, 200.0, &rough_width, &comma());
                // The faces, from back to front: the shapes with four corners.
                let faces: Vec<Vec<(f32, f32)>> = d
                    .marks
                    .iter()
                    .filter_map(|mark| match mark {
                        Mark::Shape { path, fill, .. } if fill.is_some() => Some(corners(path)),
                        _ => None,
                    })
                    .filter(|corners| corners.len() == 4)
                    .collect();
                let fronts: Vec<(usize, (f32, f32, f32, f32))> = faces
                    .iter()
                    .enumerate()
                    .filter_map(|(at, face)| Some((at, upright(face)?)))
                    .collect();
                assert_eq!(fronts.len(), 8, "{said}");
                // No side or top drawn later is over a front.
                for &(at, (x, y, w, h)) in &fronts {
                    for later in faces[at + 1..].iter().filter(|f| upright(f).is_none()) {
                        let middle = |f: fn(&(f32, f32)) -> f32| {
                            later.iter().map(f).sum::<f32>() / later.len() as f32
                        };
                        let (mx, my) = (middle(|p| p.0), middle(|p| p.1));
                        let inside = mx > x && mx < x + w && my > y && my < y + h;
                        assert!(!inside, "{said}");
                    }
                }
                // What a click finds is all inside the chart.
                for hit in &d.hits {
                    let (x, _, w, _) = hit.rect;
                    assert!(x >= 0.0 && x + w <= 300.0, "{said}");
                }
            }
        }
    }

    /// The corners of a shape made of lines.
    fn corners(path: &[PathOp]) -> Vec<(f32, f32)> {
        let points = path.iter().filter_map(|op| match op {
            PathOp::Move(x, y) | PathOp::Line(x, y) => Some((*x, *y)),
            _ => None,
        });
        points.collect()
    }

    /// The box of four corners whose sides are level and upright.
    fn upright(corners: &[(f32, f32)]) -> Option<(f32, f32, f32, f32)> {
        let side = |f: fn(&(f32, f32)) -> f32| {
            let all = || corners.iter().map(f);
            (
                all().fold(f32::MAX, f32::min),
                all().fold(f32::MIN, f32::max),
            )
        };
        let ((left, right), (top, bottom)) = (side(|p| p.0), side(|p| p.1));
        let on = |p: &(f32, f32)| (p.0 == left || p.0 == right) && (p.1 == top || p.1 == bottom);
        let real = right > left && bottom > top;
        (real && corners.iter().all(on)).then_some((left, top, right - left, bottom - top))
    }

    #[test]
    fn t129_the_series_of_lines_and_areas_in_3d_are_apart() {
        // B-123 AC-22. T129, S134.
        for kind in [ChartKind::Line, ChartKind::Area] {
            let mut chart = Chart::new(kind);
            chart.three_d = true;
            // The same values, so that only the depth sets them apart.
            for c in 0..chart.category_count() {
                chart.data.set(1, c, chart.value(0, c));
            }
            let apart = |chart: &Chart| {
                let d = draw(chart, 300.0, 200.0, &rough_width, &comma());
                let at = |s: usize| {
                    let mut own = d.hits.iter().filter(|h| h.series == s);
                    own.next_back().map(|h| (h.rect.0, h.rect.1)).unwrap()
                };
                (at(0).0 - at(1).0, at(1).1 - at(0).1)
            };
            let near = apart(&chart);
            assert!(near.0 > 0.0 && near.1 > 0.0, "{kind:?} {near:?}");
            chart.series_gap = 0;
            let next = apart(&chart);
            assert!(next.0 < near.0 && next.0 > 0.0, "{kind:?} {next:?}");
        }
    }

    #[test]
    fn t121_each_text_of_the_axes_says_what_part_it_is() {
        // C5-chart-panes AC-61. T121.
        let mut chart = Chart::new(ChartKind::TwoAxis);
        chart.value_axis.title = Some("Money".into());
        chart.value_axis2.title = Some("People".into());
        chart.category_axis.title = Some("Years".into());
        chart.value_axis.reference_lines = vec![reference(ReferenceKind::Average, "Middle")];
        chart.series[0].labels.show = true;
        // Each is in a size of its own.
        let parts = [
            ChartPart::Axis(AxisId::Value),
            ChartPart::Axis(AxisId::Second),
            ChartPart::Axis(AxisId::Category),
            ChartPart::AxisName(AxisId::Value),
            ChartPart::AxisName(AxisId::Second),
            ChartPart::AxisName(AxisId::Category),
            ChartPart::Reference(AxisId::Value, 0),
            ChartPart::Series(0),
        ];
        for (i, part) in parts.into_iter().enumerate() {
            chart.set_text_size(part, 11_000 + 1_000 * i as u32);
        }
        let marks = drawn(&chart);
        for part in parts {
            let own = chart.text_of(part).size as f32 / 1000.0;
            let sizes: Vec<f32> = marks
                .iter()
                .filter_map(|mark| match mark {
                    Mark::Text { element, size, .. } => {
                        (*element == Some(Element::Text(part))).then_some(*size)
                    }
                    _ => None,
                })
                .collect();
            let near = |size: &f32| (size / own - 0.95).abs() < 0.06;
            assert!(
                !sizes.is_empty() && sizes.iter().all(near),
                "{part:?}: {sizes:?}"
            );
        }
    }

    /// The lines that show a part, by their width.
    fn lines_of(chart: &Chart, part: Element) -> Vec<f32> {
        let marks = drawn(chart).into_iter();
        marks
            .filter_map(|mark| match mark {
                Mark::Shape {
                    element: Some(own),
                    stroke: Some((width, ..)),
                    ..
                } => (own == part).then_some(width),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn t124_t125_each_line_over_the_series_is_a_part_of_its_own() {
        // C5-chart-panes AC-64 and AC-65. T124, T125.
        let errors = || Some(ErrorBars::new(ErrorAmount::Fixed(Num(1.0))));
        let mut points = Chart::new(ChartKind::Scatter);
        let s = points.point_series()[0].y;
        let style = &mut points.styles_mut()[s];
        (style.errors, style.x_errors) = (errors(), errors());
        style.trend = Some(Trendline::new(TrendKind::Linear));
        points.x_axis.reference_lines = vec![reference(ReferenceKind::Average, "Middle")];
        let mut bars = Chart::new(ChartKind::Bar);
        bars.styles_mut()[1].errors = errors();
        bars.styles_mut()[1].trend = Some(Trendline::new(TrendKind::Linear));
        bars.value_axis.reference_lines = vec![reference(ReferenceKind::Average, "Middle"); 2];
        let of_points = [
            Element::ErrorBars(s, false),
            Element::ErrorBars(s, true),
            Element::Trendline(s),
            Element::Reference(AxisId::X, 0),
        ];
        let of_bars = [
            Element::ErrorBars(1, false),
            Element::Trendline(1),
            Element::Reference(AxisId::Value, 1),
        ];
        for (chart, parts) in [(points, &of_points[..]), (bars, &of_bars)] {
            for part in parts {
                assert!(!lines_of(&chart, *part).is_empty(), "{part:?}");
                // A change is of this line alone.
                let mut wide = chart.clone();
                wide.change_line_of(*part, |line| line.line.width = 7_000);
                assert_eq!(wide.line_of(*part).unwrap().line.width, 7_000);
                for own in parts {
                    let widths = lines_of(&wide, *own);
                    let same = widths.iter().all(|width| *width == 7.0);
                    assert_eq!(same, own == part, "{part:?}: {own:?} {widths:?}");
                }
                let mut without = chart.clone();
                without.remove_line(*part);
                let left = parts.iter().filter(|own| without.line_of(**own).is_some());
                assert_eq!(left.count(), parts.len() - 1, "{part:?}");
            }
        }
    }

    #[test]
    fn t124_a_trendline_has_the_color_of_its_series_until_it_gets_one() {
        // C5-chart-panes AC-65. T124.
        let mut chart = Chart::new(ChartKind::Line);
        let part = Element::Trendline(0);
        chart.styles_mut()[0].trend = Some(Trendline::new(TrendKind::Linear));
        chart.change_line_of(part, |line| line.line.width = 3_000);
        let own = |chart: &Chart| chart.style(0).trend.unwrap().color;
        assert_eq!(own(&chart), None);
        chart.change_line_of(part, |line| line.line.color = Rgba::BLACK);
        assert_eq!(own(&chart), Some(Rgba::BLACK));
    }

    #[test]
    fn t121_the_title_stands_at_a_side_or_in_the_middle() {
        // C5-chart-panes AC-57. T121.
        let mut chart = Chart::new(ChartKind::Column);
        chart.title = Some("Sales".into());
        let mut place = |align| {
            chart.title_align = align;
            let (x, _, align, _) = find(&chart, "Sales");
            (x, align)
        };
        assert_eq!(place(HAlign::Auto), (200.0, Align::Middle));
        assert_eq!(place(HAlign::Center), (200.0, Align::Middle));
        assert_eq!(place(HAlign::Left), (6.0, Align::Start));
        assert_eq!(place(HAlign::Justify), (6.0, Align::Start));
        assert_eq!(place(HAlign::Right), (394.0, Align::End));
    }

    #[test]
    fn t121_the_legend_has_a_place_and_a_look() {
        // B-123 AC-23. T121.
        let mut chart = Chart::new(ChartKind::Column);
        let name = chart.series_name(0).to_owned();
        let over = find(&chart, &name);
        let plot = |chart: &Chart| hit(&draw(chart, 400.0, 300.0, &rough_width, &comma()), 0, 3).1;
        let under = plot(&chart);
        chart.legend_look.place = Some([0.05, 0.8, 0.5].map(Num));
        chart.legend_look.fill = Some(CellFill::Color(TEAL));
        chart.legend_look.stroke = Some(look(RED).line);
        chart.legend_look.shadow = Some(DEFAULT_SHADOW);
        let placed = find(&chart, &name);
        assert!(over.1 < 40.0 && placed.1 > 240.0 && placed.0 < 220.0);
        // The plot takes the room it had.
        assert!(plot(&chart) < under - 5.0);
        let d = drawn(&chart);
        let behind = d.iter().find_map(|m| match m {
            Mark::Shape {
                path,
                fill: Some(SeriesFill::Fill(CellFill::Color(TEAL))),
                stroke: Some((_, RED, _)),
                shadow: Some(_),
                ..
            } => Some(points(path)),
            _ => None,
        });
        let corners = behind.unwrap();
        assert_eq!(corners[0], (15.0, 160.0));
        assert_eq!(corners[2].0, 165.0);
        let tall = corners[2].1 - corners[0].1;
        let drawn_legend = |chart: &Chart| {
            let drawing = draw(chart, 300.0, 200.0, &rough_width, &comma());
            drawing.legend.unwrap()
        };
        assert_eq!(drawn_legend(&chart), (15.0, 160.0, 150.0, tall));
        // With no fill, its names and its samples cast its shadow.
        chart.legend_look.fill = None;
        let cast = |chart: &Chart| {
            let own = |mark: &&Mark| matches!(mark, Mark::Text { text, shadow: Some(_), .. } if *text == name);
            drawn(chart).iter().filter(own).count()
        };
        assert_eq!(cast(&chart), 1);
        chart.legend_look.fill = Some(CellFill::Color(TEAL));
        assert_eq!(cast(&chart), 0);
        // A place of a file that is out of the chart comes into it.
        chart.legend_look.place = Some([3.0, 1e300, 0.4].map(Num));
        let (x, y, w, _) = drawn_legend(&chart);
        assert_eq!((x, y, w), (180.0, 190.0, 120.0));
        // Over the plot, its look goes around its names.
        chart.legend_look.place = None;
        assert!(find(&chart, &name) == over);
        assert_eq!(
            filled(&chart).iter().filter(|(_, s)| s.is_some()).count(),
            1
        );
        // The name of a line has the line and its mark.
        let mut chart = Chart::new(ChartKind::Line);
        chart.series[0].fill = SeriesFill::Color(TEAL);
        let line = chart.style(0).line_width;
        let with = ruled(&chart, TEAL);
        assert_eq!(with.len(), 2);
        assert!(with.iter().all(|l| l.1.0 == line as f32 / 1000.0));
    }
}

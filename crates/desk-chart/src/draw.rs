// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Drawing a chart: the shapes and the text it is made of, in points from
//! the top left corner of its frame, for the display list to draw.

use std::f32::consts::PI;

use desk_table::{CellFill, LineEnd, Num, Rgba, Shadow};

use crate::model::{
    BarShape, Chart, ChartKind, ChartLine, ChartPart, DEFAULT_SHADOW, DataSetName, ErrorBars,
    ErrorDirection, LabelPosition, Lighting, NumberStyle, Scale, SeriesFill, SeriesKind,
    SeriesStyle, Symbol, TickPlace, TrendKind, ValueAxis, darker, lighter,
};
use crate::stats;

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
        /// Bold.
        bold: bool,
        /// Italic.
        italic: bool,
        /// How it sits on the point.
        align: Align,
        /// The angle, counterclockwise in degrees.
        angle: f32,
    },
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
        let hi = axis.max.map_or(hi, |m| m.0).max(lo * 10.0).min(1e307);
        let min = 10f64.powf(lo.log10().floor());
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

/// The color of the lines and the tick marks of the axes.
const AXIS_COLOR: Rgba = Rgba::rgb(0x77, 0x76, 0x7b);

struct Ctx<'a> {
    chart: &'a Chart,
    /// The chart with all its data sets, whose values the axes of an
    /// interactive chart span, so that they stay as it steps (W141); the
    /// chart itself otherwise.
    full: &'a Chart,
    measure: Measure<'a>,
    size: f32,
    decimal: char,
    group: char,
    out: Drawing,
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
            bold: bold || t.bold,
            italic: t.italic,
            align,
            angle,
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
        self.out.marks.push(Mark::Shape {
            path,
            fill,
            stroke,
            opacity,
            shadow,
            ends: (LineEnd::None, LineEnd::None),
        });
    }

    /// A line of a chart along a path, as its look says.
    fn ruled(&mut self, path: Vec<PathOp>, look: &ChartLine, ends: LineEnd) {
        let width = look.line.width as f32 / 1000.0;
        if width > 0.0 {
            self.out.marks.push(Mark::Shape {
                path,
                fill: None,
                stroke: Some((width, look.line.color, look.line.style.dashes(width))),
                opacity: 1.0,
                shadow: look.shadow,
                ends: (ends, ends),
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
            self.ruled(rect(x, y, w, h), &look, LineEnd::None);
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
        self.ruled(path, look, LineEnd::None);
    }

    /// A tick mark at a point of the edge of the plot, `out` of it.
    fn tick(&mut self, at: (f32, f32), out: (f32, f32), place: TickPlace) {
        let (inside, outside) = match place {
            TickPlace::Inside => (3.0, 0.0),
            TickPlace::Centered => (1.5, 1.5),
            TickPlace::Outside => (0.0, 3.0),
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
        style.write(v, self.decimal, self.group)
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
/// decimal and thousands separators of the locale.
pub fn draw(
    chart: &Chart,
    width: f32,
    height: f32,
    measure: Measure<'_>,
    decimal: char,
    group: char,
) -> Drawing {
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
    let mut cx = Ctx {
        chart: one.as_ref().unwrap_or(chart),
        full: chart,
        measure,
        size,
        decimal,
        group,
        out: Drawing::default(),
    };
    let pad = 6.0;
    let mut top = pad;
    let (left, right) = (pad, width - pad);
    let mut bottom = height - pad;
    if let (Some(c), Some(interactive)) = (shown, chart.interactive) {
        bottom = data_set_controls(&mut cx, interactive, c, (left, right, bottom));
    }
    if let Some(title) = &chart.title {
        let s = size * 1.4;
        let tall = cx.scaled(ChartPart::Title, s);
        top += tall;
        cx.text_in(
            ChartPart::Title,
            width / 2.0,
            top,
            title.clone(),
            s,
            Align::Middle,
            0.0,
            chart.title_bold(),
        );
        top += tall * 0.6;
    }
    if chart.legend && chart.series_count() > 0 {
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
    // The category of a part is that of the whole chart.
    if let Some(c) = shown {
        for hit in &mut cx.out.hits {
            if hit.category.is_some() {
                hit.category = Some(c);
            }
        }
    }
    cx.out
}

/// The error bars of a data set of an interactive chart, as long as
/// those of the whole chart at it (W141): of a standard deviation of all
/// the data sets, of their custom amount at it. Trendlines, of a single
/// value, are left out.
fn data_set_errors(one: &mut Chart, full: &Chart, c: usize) {
    use crate::model::ErrorAmount;
    let fixed = |amount: &ErrorAmount, values: &[f64], i: usize| {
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
                let along: Vec<f64> = pts.iter().map(|q| q.1).collect();
                own.amount = fixed(&errors.amount, &along, i);
            }
            if let (Some(errors), Some(own)) = (&style.x_errors, own.x_errors.as_mut()) {
                let along: Vec<f64> = pts.iter().map(|q| q.0).collect();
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
        let values: Vec<f64> = (0..full.category_count())
            .map(|k| full.value(s, k).unwrap_or(0.0))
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
    let mut y = top;
    for line in lines {
        let total: f32 =
            line.iter().map(|e| e.3).sum::<f32>() + gap * line.len().saturating_sub(1) as f32;
        let mut x = (left + right - total) / 2.0;
        y += tall * 1.2;
        for (s, look, name, w) in line {
            let style = chart.style(*look);
            let sy = y - swatch;
            cx.shape(
                rect(x, sy, swatch, swatch),
                Some(style.fill.clone()),
                None,
                1.0,
                None,
            );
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
    y + tall * 0.4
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
    if chart.kind.is_stacked() {
        for c in 0..nc {
            let (mut pos, mut neg) = (0.0, 0.0);
            for (s, row) in values.iter().enumerate() {
                if !series(s) {
                    continue;
                }
                if let Some(v) = row[c] {
                    if v >= 0.0 {
                        pos += v;
                    } else {
                        neg += v;
                    }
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
            for v in row.iter().flatten() {
                lo = lo.min(*v);
                hi = hi.max(*v);
            }
            // Room for error bars.
            let style = chart.style(s);
            if let Some(e) = &style.errors {
                let vals: Vec<f64> = row.iter().map(|v| v.unwrap_or(0.0)).collect();
                for (i, (p, m)) in stats::error_lengths(&e.amount, &vals).iter().enumerate() {
                    if row[i].is_some() {
                        hi = hi.max(vals[i] + p);
                        lo = lo.min(vals[i] - m);
                    }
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

/// The 3D offset of the depth of the bars: right and up.
fn depth_offset(chart: &Chart, bar: f32) -> (f32, f32) {
    if !chart.three_d {
        return (0.0, 0.0);
    }
    let d = bar * f32::from(chart.scene.depth) / 100.0;
    let yaw = f32::from(chart.scene.yaw).to_radians();
    let pitch = f32::from(chart.scene.pitch.max(5)).to_radians();
    (
        d * yaw.sin().abs().max(0.35) * yaw.signum().max(0.0).max(0.6),
        -d * pitch.sin().max(0.25),
    )
}

/// A box with its depth, as the bars of 3D charts: the front, the top
/// and the side, lit as the scene says.
type Shades = (fn(Rgba) -> Rgba, fn(Rgba) -> Rgba);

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
    let (top_shade, side_shade): Shades = match cx.chart.scene.lighting {
        Lighting::Soft => (lighter, darker),
        Lighting::Strong => (lighter, |c| darker(darker(c))),
        Lighting::Flat => (|c| c, |c| c),
    };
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
            (x + w, y),
            (x + w + d.0, y + d.1),
            (x + w + d.0, y + h + d.1),
            (x + w, y + h),
        ]),
        Some(shade(fill, side_shade)),
        None,
        opacity,
        None,
    );
    cx.shape(
        rect(x, y, w, h),
        Some(fill.clone()),
        stroke_of(style),
        opacity,
        style.cast(),
    );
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
        rect: (x, y + d.1, w + d.0, h - d.1),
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
    let (end_shade, side_shade): Shades = match cx.chart.scene.lighting {
        Lighting::Soft => (lighter, darker),
        Lighting::Strong => (lighter, |c| darker(darker(c))),
        Lighting::Flat => (|c| c, |c| c),
    };
    // The ends are ellipses across the length, as wide as the bar and
    // its depth together.
    let (body, shaded, end) = if horizontal {
        let r = ((d.0 / 2.0).max(1.0), (h - d.1) / 2.0);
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
        (body, shaded, ellipse(b, r))
    } else {
        let r = ((w + d.0) / 2.0, (-d.1 / 2.0).max(1.0));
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
        stroke_of(style),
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
    cx.shape(
        end,
        Some(shade(fill, end_shade)),
        stroke_of(style),
        opacity,
        None,
    );
    cx.out.hits.push(Hit {
        series: s,
        category: Some(c),
        rect: (x, y + d.1, w + d.0, h - d.1),
    });
}

fn stroke_of(style: &SeriesStyle) -> Option<(f32, Rgba, Vec<f32>)> {
    style.stroke.map(|(w, c)| {
        let width = w as f32 / 1000.0;
        (width, c, style.stroke_style.dashes(width))
    })
}

/// The line that connects the points of a series.
fn line_of(style: &SeriesStyle) -> (f32, Rgba, Vec<f32>) {
    let width = style.line_width as f32 / 1000.0;
    (width, style.color(), style.line_style.dashes(width))
}

/// The mark of a point of a series, which is `kind` for a scatter chart that
/// says none.
fn symbol(cx: &mut Ctx<'_>, style: &SeriesStyle, kind: Symbol, x: f32, y: f32) {
    let size = f32::from(style.symbol_size);
    let color = style.point_color.unwrap_or(style.color());
    let r = size / 2.0;
    let path = match kind {
        Symbol::None => return,
        Symbol::Circle => circle(x, y, r),
        Symbol::Square => rect(x - r, y - r, size, size),
        Symbol::Triangle => polygon(&[(x, y - r), (x + r, y + r), (x - r, y + r)]),
        Symbol::Diamond => polygon(&[(x, y - r), (x + r, y), (x, y + r), (x - r, y)]),
        Symbol::InvertedTriangle => polygon(&[(x, y + r), (x - r, y - r), (x + r, y - r)]),
    };
    let stroke = style.symbol_stroke.map(|line| {
        let width = line.width as f32 / 1000.0;
        (width, line.color, line.style.dashes(width))
    });
    cx.shape(
        path,
        Some(SeriesFill::Color(color)),
        stroke,
        1.0,
        style.cast(),
    );
}

/// The room the labels of a value axis take from the plot on a side of
/// it, written at their angle (B-087).
fn axis_label_width(cx: &Ctx<'_>, axis: &ValueAxis, range: &Range, side: Side) -> f32 {
    if !axis.labels {
        return 0.0;
    }
    let texts: Vec<String> = range
        .ticks()
        .iter()
        .map(|v| axis_text(cx, axis, *v))
        .collect();
    label_room(cx, ChartPart::ValueAxis, &texts, axis.label_angle, side)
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
    let mut s = cx.number(&axis.number, v);
    if axis.scale == Scale::Percent && axis.number.suffix.is_empty() {
        s.push('%');
    }
    s
}

#[allow(clippy::too_many_lines)]
fn cartesian(cx: &mut Ctx<'_>, area: (f32, f32, f32, f32)) {
    let chart = cx.chart;
    let size = cx.size;
    // The sizes of the text of the axes (B-013).
    let vs = cx.scaled(ChartPart::ValueAxis, size);
    let cs = cx.scaled(ChartPart::CategoryAxis, size);
    let ns = chart.series_count();
    let nc = chart.category_count().max(1);
    let horizontal = chart.kind.is_horizontal();
    let two_axes = chart.kind == ChartKind::TwoAxis;
    let mixed = matches!(chart.kind, ChartKind::Mixed | ChartKind::TwoAxis);
    let values = series_values(chart);
    let on_y2 = |s: usize| two_axes && s % 2 == 1;
    let kind_of = |s: usize| -> SeriesKind {
        if mixed {
            chart.style(s).kind
        } else {
            match chart.kind {
                ChartKind::Line => SeriesKind::Line,
                ChartKind::Area | ChartKind::StackedArea => SeriesKind::Area,
                _ => SeriesKind::Column,
            }
        }
    };
    let zero = !matches!(chart.kind, ChartKind::Line) || chart.value_axis.min.is_none();
    // The axes span the values of every data set (W141).
    let all = series_values(cx.full);
    let (lo, hi) = axis_extent(cx.full, &all, |s| !on_y2(s));
    let r1 = value_range(&chart.value_axis, lo, hi, zero);
    let r2 = two_axes.then(|| {
        let (lo, hi) = axis_extent(cx.full, &all, on_y2);
        value_range(&chart.value_axis2, lo, hi, true)
    });
    // Room for the labels and titles of the axes.
    let (mut x0, mut y0, mut w, mut h) = area;
    let cat_labels: Vec<String> = (0..nc).map(|c| chart.category_name(c).to_owned()).collect();
    let (v_line, c_line) = (vs * 1.3, cs * 1.3);
    if let Some(t) = &chart.value_axis.title {
        if horizontal {
            h -= v_line;
            cx.text_in(
                ChartPart::ValueAxis,
                x0 + w / 2.0,
                y0 + h + vs * 1.3 - 2.0,
                t.clone(),
                size,
                Align::Middle,
                0.0,
                false,
            );
        } else {
            cx.text_in(
                ChartPart::ValueAxis,
                x0 + vs,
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
                ChartPart::CategoryAxis,
                x0 + cs,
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
                ChartPart::CategoryAxis,
                x0 + w / 2.0,
                y0 + h + cs * 1.3 - 2.0,
                t.clone(),
                size,
                Align::Middle,
                0.0,
                false,
            );
        }
    }
    if let (Some(r2), true) = (&r2, two_axes) {
        let lw = axis_label_width(cx, &chart.value_axis2, r2, Side::Right);
        w -= lw;
        if let Some(t) = &chart.value_axis2.title {
            cx.text_in(
                ChartPart::ValueAxis,
                x0 + w + lw - 2.0,
                y0 + h / 2.0,
                t.clone(),
                size,
                Align::Middle,
                -90.0,
                false,
            );
            w -= v_line;
        }
    }
    let (value_side, cat_side) = if horizontal {
        (Side::Below, Side::Left)
    } else {
        (Side::Left, Side::Below)
    };
    let value_label_w = axis_label_width(cx, &chart.value_axis, &r1, value_side);
    let ca = &chart.category_axis;
    let cat_label_w = if ca.labels {
        label_room(
            cx,
            ChartPart::CategoryAxis,
            &cat_labels,
            ca.label_angle,
            cat_side,
        ) + 2.0
    } else {
        0.0
    };
    if horizontal {
        x0 += cat_label_w;
        w -= cat_label_w;
        h -= value_label_w;
        if chart.value_axis.labels {
            let texts: Vec<String> = r1
                .ticks()
                .iter()
                .map(|v| axis_text(cx, &chart.value_axis, *v))
                .collect();
            let (part, angle) = (ChartPart::ValueAxis, chart.value_axis.label_angle);
            keep_turned_labels_in(cx, part, &texts, angle, area, &mut x0, &mut w);
        }
    } else {
        x0 += value_label_w;
        w -= value_label_w;
        if ca.labels {
            h -= label_room(
                cx,
                ChartPart::CategoryAxis,
                &cat_labels,
                ca.label_angle,
                cat_side,
            );
            let (part, angle) = (ChartPart::CategoryAxis, ca.label_angle);
            keep_turned_labels_in(cx, part, &cat_labels, angle, area, &mut x0, &mut w);
        }
    }
    // Room for the depth of 3D bars.
    let probe_bar = if horizontal { h } else { w } / nc as f32 / 2.0;
    let d = depth_offset(chart, probe_bar.min(40.0));
    w -= d.0;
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
    for (ri, (r, axis)) in [
        (Some(&r1), &chart.value_axis),
        (r2.as_ref(), &chart.value_axis2),
    ]
    .into_iter()
    .enumerate()
    {
        let Some(r) = r else { continue };
        let ticks = r.ticks();
        if axis.minor_gridlines && ri == 0 {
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
                    cx.grid_line(a, (a.0 + d.0, a.1 + d.1), &axis.grid);
                }
                let (a, b) = ((a.0 + d.0, a.1 + d.1), (b.0 + d.0, b.1 + d.1));
                cx.grid_line(a, b, &axis.grid);
            }
            if axis.ticks {
                let (at, out) = if horizontal {
                    ((p, y0 + h), (0.0, 1.0))
                } else if ri == 0 {
                    ((x0, p), (-1.0, 0.0))
                } else {
                    ((x0 + w + d.0, p), (1.0, 0.0))
                };
                cx.tick(at, out, axis.tick_place);
            }
            if axis.labels && (i > 0 || axis.min_label) {
                let text = axis_text(cx, axis, *t);
                let (at, side) = if horizontal {
                    ((p, y0 + h), Side::Below)
                } else if ri == 0 {
                    ((x0, p), Side::Left)
                } else {
                    ((x0 + w + d.0, p), Side::Right)
                };
                axis_label(cx, ChartPart::ValueAxis, at, side, text, axis.label_angle);
            }
        }
        if axis.line {
            if horizontal {
                cx.line((x0, y0 + h), (x0 + w, y0 + h), 0.75, AXIS_COLOR);
            } else if ri == 0 {
                cx.line((x0, y0), (x0, y0 + h), 0.75, AXIS_COLOR);
            } else {
                cx.line((x0 + w + d.0, y0), (x0 + w + d.0, y0 + h), 0.75, AXIS_COLOR);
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
        let every = usize::from(ca.every.max(1));
        let shown = c % every == 0 || (ca.last && c == nc - 1);
        if ca.labels && shown {
            let p = cat_center(c);
            let at = if horizontal { (x0, p) } else { (p, y0 + h) };
            let text = cat_labels[c].clone();
            axis_label(
                cx,
                ChartPart::CategoryAxis,
                at,
                cat_side,
                text,
                ca.label_angle,
            );
        }
    }
    // The series.
    let column_series: Vec<usize> = (0..ns)
        .filter(|s| kind_of(*s) == SeriesKind::Column)
        .collect();
    let stacked = chart.kind.is_stacked();
    let bars = if stacked {
        1
    } else {
        column_series.len().max(1)
    };
    let gap = f32::from(chart.bar_gap) / 100.0;
    let set_gap = f32::from(chart.set_gap) / 100.0;
    let bar = cat_w / (bars as f32 + gap * (bars as f32 - 1.0) + set_gap);
    let d = depth_offset(chart, bar);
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
    let mut labels: Vec<(f32, f32, String, Align, usize)> = Vec::new();
    let draw_order: Vec<usize> = (0..ns).collect();
    if !chart.three_d {
        cx.border((x0, y0, w, h));
    }
    let first = cx.out.marks.len();
    // Areas first, then columns, then lines, so lines stay visible.
    for pass in [SeriesKind::Area, SeriesKind::Column, SeriesKind::Line] {
        let mut area_base: Vec<f64> = vec![0.0; nc];
        for &s in &draw_order {
            if kind_of(s) != pass {
                continue;
            }
            let style = chart.style(s);
            let r = if on_y2(s) {
                r2.as_ref().unwrap_or(&r1)
            } else {
                &r1
            };
            let opacity = f32::from(style.opacity) / 100.0;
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
                                stroke_of(&style),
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
                            &values[s],
                            c,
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
                            let text = cx.number(&style.labels.number, v);
                            let (lx, ly, al) = bar_label(
                                style.labels.position,
                                x,
                                y,
                                bw,
                                bh,
                                v < 0.0,
                                horizontal,
                                cx.scaled(ChartPart::Series(s), size),
                            );
                            labels.push((lx, ly, text, al, s));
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
                        if horizontal {
                            (pos(r, v), cat_center(c))
                        } else {
                            (cat_center(c), pos(r, v))
                        }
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
                        poly.extend(bottom);
                        if chart.three_d {
                            let back: Vec<(f32, f32)> =
                                poly.iter().map(|p| (p.0 + d.0, p.1 + d.1)).collect();
                            cx.shape(
                                polygon(&back),
                                Some(shade(&style.fill, darker)),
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
                                    Some(shade(&style.fill, lighter)),
                                    None,
                                    opacity,
                                    None,
                                );
                            }
                        }
                        cx.shape(
                            polygon(&poly),
                            Some(style.fill.clone()),
                            stroke_of(&style),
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
                                cx.shape(
                                    polygon(&quad),
                                    Some(shade(&style.fill, lighter)),
                                    None,
                                    opacity,
                                    None,
                                );
                            }
                        }
                        cx.shape(
                            polyline(&xy, style.curved),
                            None,
                            Some(line_of(&style)),
                            opacity,
                            style.cast(),
                        );
                        for (i, (c, v)) in pts.iter().enumerate() {
                            symbol(cx, &style, style.symbol, xy[i].0, xy[i].1);
                            cx.out.hits.push(Hit {
                                series: s,
                                category: Some(*c),
                                rect: (xy[i].0 - 4.0, xy[i].1 - 4.0, 8.0, 8.0),
                            });
                            error_bar(
                                cx,
                                &style,
                                &values[s],
                                *c,
                                r,
                                &pos,
                                if horizontal { xy[i].1 } else { xy[i].0 },
                                horizontal,
                            );
                            if style.labels.show {
                                labels.push((
                                    xy[i].0,
                                    xy[i].1 - 5.0,
                                    cx.number(&style.labels.number, *v),
                                    Align::Middle,
                                    s,
                                ));
                            }
                        }
                    }
                    // Trendlines over categories, numbered from 1.
                    if let Some(trend) = &style.trend
                        && chart.kind.has_trendlines()
                    {
                        let xs: Vec<f64> = pts.iter().map(|(c, _)| *c as f64 + 1.0).collect();
                        let ys: Vec<f64> = pts.iter().map(|(_, v)| *v).collect();
                        trendline(
                            cx,
                            ChartPart::Series(s),
                            trend,
                            &style,
                            &xs,
                            &ys,
                            &|x: f64, y: f64| {
                                let c = x - 1.0;
                                let p = if horizontal {
                                    y0 + cat_w * (c as f32 + 0.5)
                                } else {
                                    x0 + cat_w * (c as f32 + 0.5)
                                };
                                if horizontal {
                                    (pos(r, y), p)
                                } else {
                                    (p, pos(r, y))
                                }
                            },
                        );
                    }
                }
            }
            if pass == SeriesKind::Column
                && let Some(trend) = &style.trend
                && chart.kind.has_trendlines()
            {
                let pts: Vec<(usize, f64)> = (0..nc)
                    .filter_map(|c| values[s][c].map(|v| (c, v)))
                    .collect();
                let xs: Vec<f64> = pts.iter().map(|(c, _)| *c as f64 + 1.0).collect();
                let ys: Vec<f64> = pts.iter().map(|(_, v)| *v).collect();
                trendline(
                    cx,
                    ChartPart::Series(s),
                    trend,
                    &style,
                    &xs,
                    &ys,
                    &|x: f64, y: f64| {
                        let c = x - 1.0;
                        let p = if horizontal {
                            y0 + cat_w * (c as f32 + 0.5)
                        } else {
                            x0 + cat_w * (c as f32 + 0.5)
                        };
                        if horizontal {
                            (pos(r, y), p)
                        } else {
                            (p, pos(r, y))
                        }
                    },
                );
            }
        }
    }
    cx.one_shadow(first);
    // The reference lines of the value axes, over the series (W144).
    let right = x0 + w + d.0;
    for (r, axis, on) in [
        (Some(&r1), &chart.value_axis, false),
        (r2.as_ref(), &chart.value_axis2, true),
    ] {
        let Some(r) = r else { continue };
        let shown = shown_values(chart, &values, |s| on_y2(s) == on);
        reference_lines(cx, ChartPart::ValueAxis, axis, r, &shown, right, &|v| {
            let p = pos(r, v);
            if horizontal {
                ((p + d.0, y0 + h + d.1), (p + d.0, y0 + d.1))
            } else {
                ((x0 + d.0, p + d.1), (x0 + w + d.0, p + d.1))
            }
        });
    }
    for (x, y, text, align, s) in labels {
        cx.text_in(
            ChartPart::Series(s),
            x,
            y,
            text,
            size * 0.9,
            align,
            0.0,
            false,
        );
    }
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

/// The values the value axis of a chart shows, which its reference lines
/// are of (W144); the Inspector takes one of them as the value of a line
/// made custom. Those of an interactive chart are of the data set it
/// shows (W141).
pub fn value_axis_values(chart: &Chart) -> Vec<f64> {
    if let Some(c) = chart.shown_data_set() {
        return value_axis_values(&chart.data_set(c));
    }
    if chart.kind.has_x_values() {
        return chart_points(chart).iter().flatten().map(|p| p.1).collect();
    }
    let values = series_values(chart);
    let two_axes = chart.kind == ChartKind::TwoAxis;
    shown_values(chart, &values, |s| !(two_axes && s % 2 == 1))
}

/// The reference lines of an axis across the plot (W144): dashed, from
/// the start to the end that `ends` gives for a value, with the name and
/// the value they show written at the end. A line whose value is outside
/// the axis is not drawn.
#[allow(clippy::too_many_arguments)]
fn reference_lines(
    cx: &mut Ctx<'_>,
    part: ChartPart,
    axis: &ValueAxis,
    range: &Range,
    shown: &[f64],
    right: f32,
    ends: &dyn Fn(f64) -> ((f32, f32), (f32, f32)),
) {
    let size = cx.size;
    let tall = cx.scaled(part, size);
    // A little past the ends, for the rounding of the steps.
    let slack = (range.max - range.min).abs() * 1e-9;
    for line in &axis.reference_lines {
        let Some(v) = line.kind.value(shown) else {
            continue;
        };
        if v < range.min - slack || v > range.max + slack {
            continue;
        }
        let (a, b) = ends(v);
        cx.grid_line(a, b, &line.line);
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
    row: &[Option<f64>],
    c: usize,
    r: &Range,
    pos: &dyn Fn(&Range, f64) -> f32,
    across: f32,
    horizontal: bool,
) {
    let Some(errors) = &style.errors else { return };
    if !cx.chart.kind.has_error_bars() {
        return;
    }
    let vals: Vec<f64> = row.iter().map(|v| v.unwrap_or(0.0)).collect();
    let lengths = stats::error_lengths(&errors.amount, &vals);
    let Some(v) = row[c] else { return };
    let (lo, hi) = reach(errors, v, lengths[c]);
    let (a, b) = (pos(r, lo), pos(r, hi));
    let (a, b) = if horizontal {
        ((a, across), (b, across))
    } else {
        ((across, a), (across, b))
    };
    let path = vec![PathOp::Move(a.0, a.1), PathOp::Line(b.0, b.1)];
    cx.ruled(path, &errors.line, errors.ends);
}

fn trendline(
    cx: &mut Ctx<'_>,
    part: ChartPart,
    trend: &crate::model::Trendline,
    style: &SeriesStyle,
    xs: &[f64],
    ys: &[f64],
    place: &dyn Fn(f64, f64) -> (f32, f32),
) {
    let color = trend.color.unwrap_or_else(|| darker(style.color()));
    let size = cx.size;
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
            caption.push(fit.equation(cx.decimal));
        }
        if trend.show_r_squared
            && let Some(r2) = fit.r_squared
        {
            caption.push(format!(
                "R² = {}",
                format!("{r2:.4}").replace('.', &cx.decimal.to_string())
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
            y -= cx.scaled(part, size);
        }
    }
    let width = trend.width as f32 / 1000.0;
    cx.shape(
        polyline(&points, false),
        None,
        Some((width, color, trend.style.dashes(width))),
        1.0,
        trend.shadow,
    );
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
    // The sizes of the text of the axes (B-013).
    let vs = cx.scaled(ChartPart::ValueAxis, size);
    let cs = cx.scaled(ChartPart::CategoryAxis, size);
    let bubble = chart.kind == ChartKind::Bubble;
    let plotted = chart.point_series();
    let points = chart_points(chart);
    // The axes and the sizes of bubbles are of every data set (W141).
    let every = chart_points(cx.full);
    let all: Vec<&Point> = every.iter().flatten().collect();
    let (xlo, xhi) = all.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |a, p| {
        (a.0.min(p.0), a.1.max(p.0))
    });
    let (ylo, yhi) = all.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |a, p| {
        (a.0.min(p.1), a.1.max(p.1))
    });
    let fin = |a: f64, b: f64| if a.is_finite() { (a, b) } else { (0.0, 1.0) };
    let (xlo, xhi) = fin(xlo, xhi);
    let (ylo, yhi) = fin(ylo, yhi);
    let rx = value_range(&chart.x_axis, xlo, xhi, true);
    let ry = value_range(&chart.value_axis, ylo, yhi, true);
    let (mut x0, y0, mut w, mut h) = area;
    let lw = axis_label_width(cx, &chart.value_axis, &ry, Side::Left);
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
    let part = ChartPart::CategoryAxis;
    keep_turned_labels_in(cx, part, &x_texts, x_angle, area, &mut x0, &mut w);
    let x_room = label_room(cx, part, &x_texts, x_angle, Side::Below);
    h -= x_room;
    if let Some(t) = &chart.x_axis.title {
        h -= cs * 1.3;
        cx.text_in(
            ChartPart::CategoryAxis,
            x0 + w / 2.0,
            y0 + h + x_room + cs * 1.2,
            t.clone(),
            size,
            Align::Middle,
            0.0,
            false,
        );
    }
    if let Some(t) = &chart.value_axis.title {
        cx.text_in(
            ChartPart::ValueAxis,
            area.0 + vs,
            y0 + h / 2.0,
            t.clone(),
            size,
            Align::Middle,
            90.0,
            false,
        );
        x0 += vs * 1.3;
        w -= vs * 1.3;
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
    for (i, t) in ry.ticks().into_iter().enumerate() {
        if chart.value_axis.gridlines {
            cx.grid_line((x0, py(t)), (x0 + w, py(t)), &chart.value_axis.grid);
        }
        if chart.value_axis.ticks {
            cx.tick((x0, py(t)), (-1.0, 0.0), chart.value_axis.tick_place);
        }
        if chart.value_axis.labels && (i > 0 || chart.value_axis.min_label) {
            let text = axis_text(cx, &chart.value_axis, t);
            let angle = chart.value_axis.label_angle;
            axis_label(
                cx,
                ChartPart::ValueAxis,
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
        if chart.x_axis.ticks {
            cx.tick((px(t), y0 + h), (0.0, 1.0), chart.x_axis.tick_place);
        }
        if chart.x_axis.labels && (i > 0 || chart.x_axis.min_label) {
            let text = axis_text(cx, &chart.x_axis, t);
            let angle = chart.x_axis.label_angle;
            let at = (px(t), y0 + h);
            axis_label(cx, ChartPart::CategoryAxis, at, Side::Below, text, angle);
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
    for (p, pts) in points.iter().enumerate() {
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
                Some(line_of(&style)),
                1.0,
                style.cast(),
            );
        }
        let symbol_kind = if style.symbol == Symbol::None {
            Symbol::Circle
        } else {
            style.symbol
        };
        // The larger bubbles first, so that the smaller stay in sight.
        let mut order: Vec<usize> = (0..xy.len()).collect();
        if bubble {
            order.sort_by(|a, b| {
                let r = |i: usize| radii[p][i].unwrap_or(0.0);
                r(*b).total_cmp(&r(*a))
            });
        }
        for i in order {
            let (x, y) = xy[i];
            let color = style.point_color.unwrap_or(style.color());
            if bubble {
                let Some(r) = radii[p][i] else { continue };
                // A negative size shows as a ring.
                let negative = pts[i].2.is_some_and(|v| v < 0.0);
                cx.shape(
                    circle(x, y, r),
                    (!negative).then(|| style.fill.clone()),
                    stroke_of(&style).or(Some((
                        if negative { 1.5 } else { 0.75 },
                        if negative { color } else { Rgba::WHITE },
                        Vec::new(),
                    ))),
                    f32::from(style.opacity) / 100.0,
                    style.cast(),
                );
                cx.out.hits.push(Hit {
                    series: p,
                    category: Some(pts[i].3),
                    rect: (x - r, y - r, 2.0 * r, 2.0 * r),
                });
            } else {
                symbol(cx, &style, symbol_kind, x, y);
                cx.out.hits.push(Hit {
                    series: p,
                    category: Some(pts[i].3),
                    rect: (x - 4.0, y - 4.0, 8.0, 8.0),
                });
            }
            for (errors, along_x) in [(&style.x_errors, true), (&style.errors, false)] {
                let Some(errors) = errors else { continue };
                let along: Vec<f64> = pts
                    .iter()
                    .map(|q| if along_x { q.0 } else { q.1 })
                    .collect();
                let length = stats::error_lengths(&errors.amount, &along)[i];
                let (lo, hi) = reach(errors, along[i], length);
                let path = if along_x {
                    vec![PathOp::Move(px(lo), y), PathOp::Line(px(hi), y)]
                } else {
                    vec![PathOp::Move(x, py(lo)), PathOp::Line(x, py(hi))]
                };
                cx.ruled(path, &errors.line, errors.ends);
            }
            if style.labels.show {
                // A bubble tells its size, in its middle; a point its y.
                let (value, ly) = match pts[i].2 {
                    Some(v) => (v, y + size * 0.35),
                    None => (pts[i].1, y - 5.0),
                };
                let text = cx.number(&style.labels.number, value);
                cx.text_in(
                    ChartPart::Series(plotted[p].y),
                    x,
                    ly,
                    text,
                    size * 0.9,
                    Align::Middle,
                    0.0,
                    false,
                );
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
            trendline(
                cx,
                ChartPart::Series(plotted[p].y),
                trend,
                &style,
                &xs,
                &ys,
                &|x, y| (px(x), py(y)),
            );
        }
    }
    // The reference lines of both axes, over the points (W144), of the
    // data set shown.
    let ys: Vec<f64> = points.iter().flatten().map(|p| p.1).collect();
    reference_lines(
        cx,
        ChartPart::ValueAxis,
        &chart.value_axis,
        &ry,
        &ys,
        x0 + w,
        &|v| ((x0, py(v)), (x0 + w, py(v))),
    );
    let xs: Vec<f64> = points.iter().flatten().map(|p| p.0).collect();
    reference_lines(
        cx,
        ChartPart::CategoryAxis,
        &chart.x_axis,
        &rx,
        &xs,
        x0 + w,
        &|v| ((px(v), y0 + h), (px(v), y0)),
    );
}

/// A radar chart: a spoke for each category from the center, the grid
/// at the steps of the value axis as polygons or circles, and each series
/// as a closed line through its values, filled lightly (W141).
#[allow(clippy::too_many_lines)]
fn radar(cx: &mut Ctx<'_>, area: (f32, f32, f32, f32)) {
    let chart = cx.chart;
    let size = cx.size;
    // The sizes of the text of the axes (B-013).
    let vs = cx.scaled(ChartPart::ValueAxis, size);
    let cs = cx.scaled(ChartPart::CategoryAxis, size);
    let ns = chart.series_count();
    let nc = chart.category_count();
    if nc == 0 {
        return;
    }
    let (lo, hi) = (0..ns)
        .flat_map(|s| (0..nc).filter_map(move |c| chart.value(s, c)))
        .fold((f64::INFINITY, f64::NEG_INFINITY), |a, v| {
            (a.0.min(v), a.1.max(v))
        });
    let (lo, hi) = if lo.is_finite() { (lo, hi) } else { (0.0, 1.0) };
    let range = value_range(&chart.value_axis, lo, hi, true);
    cx.background(area);
    let (x0, y0, w, h) = area;
    let label_w = (0..nc)
        .map(|c| cx.width_in(ChartPart::CategoryAxis, chart.category_name(c), size))
        .fold(0.0, f32::max);
    let r = (w / 2.0 - label_w - 6.0).min(h / 2.0 - cs * 1.6);
    if r <= 4.0 {
        return;
    }
    let (ccx, ccy) = (x0 + w / 2.0, y0 + h / 2.0);
    // The first spoke points up, the others go clockwise.
    let angle = |c: usize| -PI / 2.0 + 2.0 * PI * c as f32 / nc as f32;
    let at = |c: usize, f: f32| {
        let a = angle(c);
        (ccx + r * f * a.cos(), ccy + r * f * a.sin())
    };
    let axis = &chart.value_axis;
    for (i, t) in range.ticks().iter().enumerate() {
        let f = range.fraction(*t).clamp(0.0, 1.0);
        if axis.gridlines && f > 0.0 {
            let path = if chart.radar_circular || nc < 3 {
                circle(ccx, ccy, r * f)
            } else {
                polygon(&(0..nc).map(|c| at(c, f)).collect::<Vec<_>>())
            };
            cx.ruled(path, &axis.grid, LineEnd::None);
        }
        if axis.labels && (i > 0 || axis.min_label) {
            let (lx, ly) = at(0, f);
            let text = axis_text(cx, axis, *t);
            cx.text_in(
                ChartPart::ValueAxis,
                lx + 3.0,
                ly + vs * 0.35,
                text,
                size * 0.9,
                Align::Start,
                0.0,
                false,
            );
        }
    }
    // The spokes and the names of the categories at their ends.
    for c in 0..nc {
        if chart.category_axis.line || chart.category_axis.gridlines {
            cx.grid_line((ccx, ccy), at(c, 1.0), &chart.category_axis.radial);
        }
        if chart.category_axis.labels {
            let a = angle(c);
            let (lx, ly) = at(c, 1.0);
            let align = if a.cos() > 0.2 {
                Align::Start
            } else if a.cos() < -0.2 {
                Align::End
            } else {
                Align::Middle
            };
            cx.text_in(
                ChartPart::CategoryAxis,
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
        let line = stroke_of(&style).or(Some(line_of(&style)));
        let present = |c: usize| chart.value(s, c).is_some();
        if (0..nc).all(present) {
            cx.shape(
                polygon(&pts),
                Some(style.fill.clone()),
                None,
                opacity * 0.35,
                None,
            );
            cx.shape(polygon(&pts), None, line, opacity, style.cast());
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
                let text = cx.number(&style.labels.number, v);
                cx.text_in(
                    ChartPart::Series(s),
                    *x,
                    *y - 5.0,
                    text,
                    size * 0.9,
                    Align::Middle,
                    0.0,
                    false,
                );
            }
        }
    }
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
        f32::from(chart.scene.pitch.clamp(5, 45))
            .to_radians()
            .sin()
            .max(0.3)
    } else {
        1.0
    };
    let thickness = if three_d {
        h * 0.12 * f32::from(chart.scene.depth.min(200)) / 100.0
    } else {
        0.0
    };
    let label_room = size * 1.5;
    let r = ((w / 2.0 - label_room).min((h - thickness) / 2.0 / tilt - label_room)
        / (1.0 + f32::from(max_explode) / 100.0))
        .max(4.0);
    let (ccx, ccy) = (x0 + w / 2.0, y0 + (h - thickness) / 2.0);
    let rotation = f32::from(chart.pie.rotation).to_radians();
    let mut start = -PI / 2.0 + rotation;
    let mut slices = Vec::new();
    for (s, v) in values.iter().enumerate() {
        let sweep = (*v / total) as f32 * 2.0 * PI;
        slices.push((s, start, start + sweep, *v));
        start += sweep;
    }
    let center = |s: usize, a0: f32, a1: f32| {
        let mid = (a0 + a1) / 2.0;
        let e = r * f32::from(chart.style(s).explode) / 100.0;
        (ccx + e * mid.cos(), ccy + e * mid.sin() * tilt)
    };
    let first = cx.out.marks.len();
    if three_d {
        // The sides of the slices that face the viewer, from back to front.
        for &(s, a0, a1, _) in &slices {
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
                    Some(shade(&style.fill, darker)),
                    None,
                    f32::from(style.opacity) / 100.0,
                    None,
                );
            }
        }
    }
    for &(s, a0, a1, v) in &slices {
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
            stroke_of(&style).or(Some((0.75, Rgba::WHITE, Vec::new()))),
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
        // Labels at their distance from the center (GRF-15).
        let mid = (a0 + a1) / 2.0;
        // On a donut the distance runs across the ring, from the hole.
        let dist = r * (hole + (1.0 - hole) * f32::from(chart.pie.label_distance) / 100.0);
        let (lx, ly) = (sx + dist * mid.cos(), sy + dist * mid.sin() * tilt);
        let mut lines = Vec::new();
        if chart.pie.series_names {
            lines.push(chart.series_name(s).to_owned());
        }
        if style.labels.show {
            if chart.pie.percentages {
                let pct = NumberStyle {
                    suffix: "%".into(),
                    decimals: style.labels.number.decimals.or(Some(0)),
                    ..style.labels.number.clone()
                };
                lines.push(cx.number(&pct, v / total * 100.0));
            } else {
                lines.push(cx.number(&style.labels.number, v));
            }
        }
        let n = lines.len() as f32;
        for (i, line) in lines.into_iter().enumerate() {
            let tall = cx.scaled(ChartPart::Series(s), size);
            let y = ly + tall * 0.35 + (i as f32 - (n - 1.0) / 2.0) * tall * 1.1;
            cx.text_in(
                ChartPart::Series(s),
                lx,
                y,
                line,
                size,
                Align::Middle,
                0.0,
                false,
            );
        }
    }
    cx.one_shadow(first);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{ChartText, ErrorAmount, ReferenceKind, ReferenceLine, Trendline};
    use desk_table::{Border, LineStyle};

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
                let d = draw(&chart, 300.0, 200.0, &rough_width, ',', '.');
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
        let t = texts(&draw(&chart, 300.0, 200.0, &rough_width, ',', '.'));
        assert!(t.contains(&"Vendas".to_string()));
        assert!(t.contains(&"Região 1".to_string()));
        assert!(t.contains(&"2008".to_string()));
        assert!(t.contains(&"100".to_string()));
        assert!(t.contains(&"Milhares".to_string()));
        chart.legend = false;
        chart.category_axis.every = 2;
        let t = texts(&draw(&chart, 300.0, 200.0, &rough_width, ',', '.'));
        assert!(!t.contains(&"Região 1".to_string()));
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
        };
        let d = draw(&chart, 300.0, 200.0, &rough_width, ',', '.');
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
            draw(&chart, 300.0, 200.0, &rough_width, ',', '.');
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
            draw(&chart, 300.0, 200.0, &rough_width, ',', '.');
            chart.series_in_rows = false;
            draw(&chart, 300.0, 200.0, &rough_width, ',', '.');
        }
    }

    #[test]
    fn grf_12_grf_15_labels_of_values_and_slices() {
        let mut chart = Chart::new(ChartKind::Pie);
        chart.series[0].labels.show = true;
        chart.series[0].labels.number.decimals = Some(0);
        chart.pie.series_names = true;
        let t = texts(&draw(&chart, 300.0, 200.0, &rough_width, ',', '.'));
        // 17 of 72 is 24%.
        assert!(t.contains(&"24%".to_string()), "{t:?}");
        let mut col = Chart::new(ChartKind::Column);
        col.series[1].labels.show = true;
        let t = texts(&draw(&col, 300.0, 200.0, &rough_width, ',', '.'));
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
        let d = draw(&chart, 300.0, 200.0, &rough_width, ',', '.');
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
                    fill: None,
                    stroke: Some((_, color, dashes)),
                    ..
                } if *color == Rgba::rgb(0x5e, 0x5c, 0x64) && !dashes.is_empty() => {
                    match path.as_slice() {
                        [PathOp::Move(x0, y0), PathOp::Line(x1, y1)] => {
                            Some(((*x0, *y0), (*x1, *y1)))
                        }
                        _ => None,
                    }
                }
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
        let d = draw(&chart, 300.0, 200.0, &rough_width, ',', '.');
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
        bars.set_kind(ChartKind::Bar);
        bars.value_axis = chart.value_axis.clone();
        for (a, b) in reference_marks(&draw(&bars, 300.0, 200.0, &rough_width, ',', '.')) {
            assert_eq!(a.0, b.0);
        }
        let mut scatter = Chart::new(ChartKind::Scatter);
        scatter.value_axis.reference_lines = vec![reference(ReferenceKind::Average, "")];
        scatter.x_axis.reference_lines = vec![ReferenceLine {
            show_value: false,
            ..reference(ReferenceKind::Average, "x")
        }];
        let d = draw(&scatter, 300.0, 200.0, &rough_width, ',', '.');
        assert_eq!(reference_marks(&d).len(), 2);
        assert!(texts(&d).contains(&"x".to_owned()));

        // Review of #280: below a logarithmic axis is off it.
        let mut log = Chart::new(ChartKind::Column);
        log.value_axis.scale = Scale::Logarithmic;
        log.value_axis.reference_lines = vec![reference(ReferenceKind::Custom(Num(0.0)), "Zero")];
        let d = draw(&log, 300.0, 200.0, &rough_width, ',', '.');
        assert!(reference_marks(&d).is_empty());
        // Stacked, a line is of the tops of the stacks: 17 + 55 at most
        // of the first year, 96 + 58 of the last.
        let mut stacked = Chart::new(ChartKind::StackedColumn);
        stacked.value_axis.reference_lines = vec![reference(ReferenceKind::Maximum, "Top")];
        assert!(
            texts(&draw(&stacked, 300.0, 200.0, &rough_width, ',', '.'))
                .contains(&"Top: 154".to_owned())
        );
        assert_eq!(value_axis_values(&stacked), [72.0, 69.0, 123.0, 154.0]);
        // The caption of a line up near the right end goes on its left.
        let mut bars = Chart::new(ChartKind::Bar);
        bars.value_axis.max = Some(Num(96.0));
        bars.value_axis.reference_lines = vec![reference(ReferenceKind::Maximum, "Maximum")];
        let d = draw(&bars, 300.0, 200.0, &rough_width, ',', '.');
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
        let d = draw(&chart, 300.0, 200.0, &rough_width, ',', '.');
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
            ',',
            '.',
        );
        assert!(plain.controls.is_none());

        // Buttons only, no name: the year is on the axis again.
        chart.interactive = Some(Interactive {
            buttons_only: true,
            name: DataSetName::None,
            shown: 9,
        });
        let d = draw(&chart, 300.0, 200.0, &rough_width, ',', '.');
        let controls = d.controls.expect("controls");
        assert_eq!((controls.slider, controls.shown), (None, 3));
        assert!(texts(&d).contains(&"2010".to_owned()));
        let (nx, ny) = (controls.next.0 + 1.0, controls.next.1 + 1.0);
        assert_eq!(controls.press(nx, ny), Some(3));

        // 3D, and kinds that are not interactive, show all.
        chart.three_d = true;
        assert!(
            draw(&chart, 300.0, 200.0, &rough_width, ',', '.')
                .controls
                .is_none()
        );
        let mut line = Chart::new(ChartKind::Line);
        line.interactive = Some(Interactive::default());
        assert!(
            draw(&line, 300.0, 200.0, &rough_width, ',', '.')
                .controls
                .is_none()
        );
        // No data, no controls.
        let mut empty = Chart::new(ChartKind::Column);
        empty.interactive = Some(Interactive::default());
        empty.data.cols.clear();
        empty.data.normalize();
        assert!(
            draw(&empty, 300.0, 200.0, &rough_width, ',', '.')
                .controls
                .is_none()
        );

        // A bubble chart: one bubble a year, as big as among all years.
        let mut bubble = Chart::new(ChartKind::Bubble);
        bubble.interactive = Some(Interactive::default());
        let d = draw(&bubble, 300.0, 200.0, &rough_width, ',', '.');
        let hits: Vec<_> = d.hits.iter().filter(|h| h.category.is_some()).collect();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].category, Some(0));
        // The bubble of 2009, the largest of all, against that of 2007.
        bubble.interactive = Some(Interactive {
            shown: 2,
            ..Interactive::default()
        });
        let d = draw(&bubble, 300.0, 200.0, &rough_width, ',', '.');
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
        let controls = draw(&chart, 300.0, 200.0, &rough_width, ',', '.')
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
            &[55.0, 43.0, 70.0, 58.0],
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
        assert_eq!(value_axis_values(&chart), [17.0, 55.0]);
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
        chart.change_text(ChartPart::CategoryAxis, |t| t.color = Rgba::rgb(0xff, 0, 0));
        chart.change_text(ChartPart::Series(0), |t| t.bold = true);
        let d = draw(&chart, 300.0, 200.0, &rough_width, ',', '.');
        let mark = |name: &str| {
            d.marks
                .iter()
                .find_map(|m| match m {
                    Mark::Text {
                        text,
                        font,
                        size,
                        color,
                        bold,
                        italic,
                        ..
                    } if text == name => Some((font.clone(), *size, *color, *bold, *italic)),
                    _ => None,
                })
                .unwrap_or_else(|| panic!("{name}"))
        };
        let base = chart.text.clone();
        // The title, at 1.4 times its own size.
        let title = mark("Vendas");
        assert_eq!(title.0, "Cantarell");
        assert!((title.1 - 28.0).abs() < 0.01);
        assert!(mark("Região 1").4);
        assert_eq!(mark("2008").2, Rgba::rgb(0xff, 0, 0));
        // The value labels of the first series, bold; the value axis in
        // the text of the chart.
        assert!(mark("26").3);
        let axis = mark("100");
        assert_eq!((axis.0, axis.2, axis.3), (base.font, base.color, false));

        // Review of #282: a title of its own not bold is not; the labels
        // of a bigger category axis leave the plot more room below.
        let plot_bottom = |chart: &Chart| {
            let d = draw(chart, 300.0, 200.0, &rough_width, ',', '.');
            d.hits
                .iter()
                .filter(|h| h.category.is_some())
                .map(|h| h.rect.1 + h.rect.3)
                .fold(0.0, f32::max)
        };
        let mut plain = Chart::new(ChartKind::Column);
        plain.title = Some("Vendas".into());
        plain.change_text(ChartPart::Title, |t| t.bold = false);
        let d = draw(&plain, 300.0, 200.0, &rough_width, ',', '.');
        assert!(
            d.marks
                .iter()
                .any(|m| matches!(m, Mark::Text { text, bold: false, .. } if text == "Vendas"))
        );
        let before = plot_bottom(&plain);
        plain.change_text(ChartPart::CategoryAxis, |t| t.size = 30_000);
        assert!(plot_bottom(&plain) < before - 15.0);
        // The caption of a reference line of the x axis of a scatter is
        // in the text of that axis.
        let mut scatter = Chart::new(ChartKind::Scatter);
        scatter.x_axis.reference_lines = vec![reference(ReferenceKind::Average, "x")];
        scatter.change_text(ChartPart::CategoryAxis, |t| t.color = Rgba::rgb(0xff, 0, 0));
        let d = draw(&scatter, 300.0, 200.0, &rough_width, ',', '.');
        assert!(d.marks.iter().any(|m| matches!(
            m,
            Mark::Text { text, color, .. } if text.starts_with("x:") && *color == Rgba::rgb(0xff, 0, 0)
        )));
    }

    #[test]
    fn grf_18_scatter_pairs_and_odd_series() {
        let mut chart = Chart::new(ChartKind::Scatter);
        chart.data.insert_row(2, "Sobra".into());
        let d = draw(&chart, 300.0, 200.0, &rough_width, ',', '.');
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
            let d = draw(chart, 300.0, 300.0, &rough_width, ',', '.');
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

    #[test]
    fn w141_a_radar_has_a_spoke_for_each_category() {
        let mut chart = Chart::new(ChartKind::Radar);
        chart.legend = false;
        let d = draw(&chart, 300.0, 300.0, &rough_width, ',', '.');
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
        let round = draw(&chart, 300.0, 300.0, &rough_width, ',', '.');
        assert!(curves(&round) > 0);
    }

    #[test]
    fn w141_bubbles_are_as_big_as_their_sizes() {
        let mut chart = Chart::new(ChartKind::Bubble);
        // Sizes 30, 12, 45 and 20; by area the radius goes as the root.
        let radius = |chart: &Chart, c: usize| {
            let d = draw(chart, 400.0, 300.0, &rough_width, ',', '.');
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
        let d = draw(&chart, 400.0, 300.0, &rough_width, ',', '.');
        assert!(!d.hits.iter().any(|h| h.category == Some(0)));
        chart.bubble.negative = true;
        let d = draw(&chart, 400.0, 300.0, &rough_width, ',', '.');
        assert!(d.hits.iter().any(|h| h.category == Some(0)));
        // The legend names the series of the y values.
        assert!(texts(&d).contains(&"Região 2".to_string()));
    }

    #[test]
    fn w142_series_share_the_x_values_of_the_first() {
        let mut chart = Chart::new(ChartKind::Scatter);
        chart.data.insert_row(2, "Região 3".into());
        for c in 0..4 {
            chart.data.set(2, c, Some(10.0 * c as f64));
        }
        chart.share_x = true;
        let d = draw(&chart, 400.0, 300.0, &rough_width, ',', '.');
        // Two series of four points, each point of a category on the
        // same x.
        assert_eq!(d.hits.iter().filter(|h| h.category.is_some()).count(), 8);
        for c in 0..4 {
            let (a, b) = (hit(&d, 0, c), hit(&d, 1, c));
            assert!((a.0 - b.0).abs() < 0.01);
        }
        let t = texts(&d);
        assert!(t.contains(&"Região 2".to_string()));
        assert!(t.contains(&"Região 3".to_string()));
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
        let d = draw(&chart, 400.0, 300.0, &rough_width, ',', '.');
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
        let d = draw(&chart, 400.0, 300.0, &rough_width, ',', '.');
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
        let one = dashed(&draw(&chart, 400.0, 300.0, &rough_width, ',', '.'));
        assert!(one > 0);
        chart.value_axis.minor_steps = 3;
        let three = dashed(&draw(&chart, 400.0, 300.0, &rough_width, ',', '.'));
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
        let level = category(&draw(&chart, 400.0, 300.0, &rough_width, ',', '.'));
        assert!(
            level
                .iter()
                .all(|(_, a, al)| *a == 0.0 && *al == Align::Middle)
        );
        chart.category_axis.label_angle = 45;
        let turned = category(&draw(&chart, 400.0, 300.0, &rough_width, ',', '.'));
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
        let down = category(&draw(&chart, 400.0, 300.0, &rough_width, ',', '.'));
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
            let d = draw(&chart, 400.0, 300.0, &rough_width, ',', '.');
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
        let d = draw(&chart, 400.0, 300.0, &rough_width, ',', '.');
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
            let boxes = draw(&chart, 300.0, 200.0, &rough_width, ',', '.');
            assert!(!curved(&boxes, color), "{kind:?}");
            chart.scene.bar_shape = BarShape::Cylinder;
            let round = draw(&chart, 300.0, 200.0, &rough_width, ',', '.');
            assert!(curved(&round, color), "{kind:?}");
            // As many bars to click as before.
            assert_eq!(round.hits.len(), boxes.hits.len());
            // A flat chart keeps its bars.
            chart.three_d = false;
            let flat = draw(&chart, 300.0, 200.0, &rough_width, ',', '.');
            assert!(!curved(&flat, color), "{kind:?}");
        }
    }

    #[test]
    fn w145_bars_get_rounded_ends() {
        let curved = |path: &[PathOp]| path.iter().any(|op| matches!(op, PathOp::Curve(..)));
        let mut chart = Chart::new(ChartKind::StackedColumn);
        chart.legend = false;
        let (first, second) = (chart.style(0).color(), chart.style(1).color());
        let d = draw(&chart, 300.0, 200.0, &rough_width, ',', '.');
        assert!(!curved(&filled_with(&d, first)[0]));
        chart.corner_radius = 30;
        let d = draw(&chart, 300.0, 200.0, &rough_width, ',', '.');
        assert!(filled_with(&d, first).iter().all(|p| curved(p)));
        assert!(filled_with(&d, second).iter().all(|p| curved(p)));
        // Outside Corners Only rounds the top of the stack alone.
        chart.outside_corners_only = true;
        let d = draw(&chart, 300.0, 200.0, &rough_width, ',', '.');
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
            let d = draw(chart, 400.0, 300.0, &rough_width, ',', '.');
            hit(&d, 0, 2).2 / 2.0
        };
        let before = radius(&chart);
        chart.data.set(2, 0, Some(-1000.0));
        assert!((radius(&chart) - before).abs() < 0.01);
        // No bubble spills over the frame of the plot.
        let d = draw(&chart, 400.0, 300.0, &rough_width, ',', '.');
        for h in &d.hits {
            let (x, y, w, hh) = h.rect;
            assert!(x >= 0.0 && y >= 0.0 && x + w <= 400.0 && y + hh <= 300.0);
        }
        // The labels of a donut stay on its ring.
        let mut donut = Chart::new(ChartKind::Donut);
        donut.legend = false;
        donut.inner_radius = 90;
        donut.series[0].labels.show = true;
        let d = draw(&donut, 300.0, 300.0, &rough_width, ',', '.');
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
        let d = draw(&column, 300.0, 200.0, &rough_width, ',', '.');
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
        let d = draw(&radar, 300.0, 300.0, &rough_width, ',', '.');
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
            let plain = draw(&chart, 300.0, 200.0, &rough_width, ',', '.')
                .marks
                .len();
            chart.scene.bevel = true;
            let beveled = draw(&chart, 300.0, 200.0, &rough_width, ',', '.')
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
        chart.set_kind(ChartKind::StackedColumn);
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
        let d = draw(&chart, 300.0, 200.0, &rough_width, ',', '.');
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
        let before = hit(&draw(&chart, 300.0, 200.0, &rough_width, ',', '.'), 0, 0);
        chart.data.set(0, 0, Some(90.0));
        let after = hit(&draw(&chart, 300.0, 200.0, &rough_width, ',', '.'), 0, 0);
        assert!(after.3 > before.3 * 4.0, "{before:?} {after:?}");
    }

    #[test]
    fn grf_09_a_larger_frame_draws_larger() {
        let chart = Chart::new(ChartKind::Column);
        let small = hit(&draw(&chart, 300.0, 200.0, &rough_width, ',', '.'), 1, 3);
        let large = hit(&draw(&chart, 600.0, 400.0, &rough_width, ',', '.'), 1, 3);
        assert!(large.2 > small.2 * 1.8 && large.3 > small.3 * 1.8);
    }

    #[test]
    fn grf_11_series_fill() {
        let mut chart = Chart::new(ChartKind::Column);
        let red = Rgba::rgb(200, 0, 0);
        chart.series[0].fill = SeriesFill::Color(red);
        let d = draw(&chart, 300.0, 200.0, &rough_width, ',', '.');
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
                ',',
                '.',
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
                ',',
                '.',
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
            ',',
            '.',
        ));
        assert!(line.0 >= 2, "{line:?}");
        let area = draw(
            &Chart::new(ChartKind::Area),
            300.0,
            200.0,
            &rough_width,
            ',',
            '.',
        );
        assert!(shapes(&area) >= 2);
    }

    #[test]
    fn grf_19_mixed_draws_columns_and_a_line() {
        let mut chart = Chart::new(ChartKind::Mixed);
        chart.series[0].kind = SeriesKind::Column;
        chart.series[1].kind = SeriesKind::Line;
        let (lines, fills) = lines_and_fills(&draw(&chart, 300.0, 200.0, &rough_width, ',', '.'));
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
        let d = draw(chart, 300.0, 200.0, &rough_width, ',', '.');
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
        let written = texts(&draw(&chart, 300.0, 200.0, &rough_width, ',', '.'));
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
            let d = draw(chart, 300.0, 200.0, &rough_width, ',', '.');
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

    fn drawn(chart: &Chart) -> Vec<Mark> {
        draw(chart, 300.0, 200.0, &rough_width, ',', '.').marks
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
            let line = matches!(kind, ChartKind::Line | ChartKind::Scatter);
            let shapes = filled(&chart)
                .iter()
                .filter(|(own, _)| *own == fill)
                .count();
            // The legend has it, and so do the shapes, but for a point, which
            // has its color.
            assert!(
                shapes > if line { 0 } else { chart.series.len() },
                "{kind:?}"
            );
            chart.three_d = kind.has_3d();
            let side = shade(&fill, darker);
            let sides = filled(&chart).iter().any(|(own, _)| *own == side);
            assert_eq!(sides, kind.has_3d() && !line, "{kind:?}");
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
            let expected = if one { (0, vec![each]) } else { (each, vec![]) };
            assert_eq!(own(&chart), expected, "{kind:?}");
            // An error bar has a shadow of its own all the same.
            if kind.has_bars() && kind.has_error_bars() {
                let count = chart.category_count();
                chart.series[0].errors = Some(ErrorBars {
                    line: ChartLine {
                        shadow: Some(look),
                        ..ChartLine::ERROR_BAR
                    },
                    ..ErrorBars::new(ErrorAmount::Fixed(Num(5.0)))
                });
                assert_eq!(own(&chart), (count, vec![each]), "{kind:?}");
            }
        }
    }
}

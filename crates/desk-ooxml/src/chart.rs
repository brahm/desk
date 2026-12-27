// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: MPL-2.0

//! The charts of DrawingML (`c:chartSpace` of ECMA-376), which the files of
//! Word, Excel and PowerPoint share (B-366): their data, their axes and the
//! look of their parts. An option that is none is not in the file, and the
//! program that opens it chooses.

mod book;
pub(crate) mod read;
pub(crate) mod write;

pub use read::{MAX_CODE, MAX_VALUES};

use crate::wml::Rgb;

/// The namespace of the charts.
pub(crate) const CHART: &str = "http://schemas.openxmlformats.org/drawingml/2006/chart";

/// The media type of a chart.
pub(crate) const CHART_TYPE: &str =
    "application/vnd.openxmlformats-officedocument.drawingml.chart+xml";

/// The media type of the workbook inside a file that has the data of a chart.
pub(crate) const BOOK_TYPE: &str =
    "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet";

/// A chart.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Chart {
    /// Its title.
    pub title: Option<Title>,
    /// Where a chart in 3D is seen from; none for one in 2D.
    pub view: Option<View>,
    /// The sets of series that are drawn alike.
    pub groups: Vec<Group>,
    /// The axes, which the groups name.
    pub axes: Vec<Axis>,
    /// What is behind the series.
    pub plot: Look,
    /// The legend.
    pub legend: Option<Legend>,
    /// What is behind the whole chart.
    pub look: Look,
    /// The text of the parts that have none of their own.
    pub text: TextLook,
    /// The colors that the series, or the slices of a pie, take in turn when they
    /// have none of their own. Desk writes them all.
    pub accents: Vec<Rgb>,
}

/// A color with how opaque it is, in thousandths of a percent.
pub type Paint = (Rgb, u32);

/// The opacity of a color that hides what is behind it.
pub const OPAQUE: u32 = 100_000;

/// What fills a part of a chart, or the letters of a text of Word.
#[derive(Clone, Debug, PartialEq)]
pub enum Fill {
    /// Nothing.
    None,
    /// A color.
    Solid(Paint),
    /// Colors that blend one into the next.
    Gradient {
        /// Each color and where it is, in thousandths of a percent of the way.
        stops: Vec<(u32, Paint)>,
        /// The way they go.
        way: GradientWay,
    },
    /// A picture.
    Picture {
        /// Its place among the media of the file.
        media: usize,
        /// How it fills the part.
        fit: PictureFit,
        /// How opaque it is, in thousandths of a percent.
        opacity: u32,
    },
}

/// The way that the colors of a gradient go.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GradientWay {
    /// Along a line at an angle, clockwise from left to right, in 60 000ths of
    /// a degree.
    Line(i64),
    /// Out from a point, in thousandths of a percent of the width and of the
    /// height.
    Point(u32, u32),
}

/// How a picture fills a part.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PictureFit {
    /// As large as the part.
    Stretch,
    /// Over and over, at this many thousandths of a percent of its size.
    Tile(u32),
}

/// A line.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stroke {
    /// Its color.
    pub color: Paint,
    /// Its width, in EMU.
    pub width: i64,
    /// Its dashes.
    pub dash: Dash,
}

/// The dashes of a line.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Dash {
    /// None: a solid line.
    #[default]
    Solid,
    /// Dashes.
    Dash,
    /// Dots.
    Dot,
}

/// A shadow outside a part.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Shadow {
    /// Its color.
    pub color: Paint,
    /// How much its edge fades, in EMU.
    pub blur: i64,
    /// How far it falls, in EMU.
    pub distance: i64,
    /// Where it falls: clockwise from left to right, in 60 000ths of a degree.
    pub direction: i64,
}

/// The look of a part.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Look {
    /// What fills it.
    pub fill: Option<Fill>,
    /// Its line; none inside when it has no line.
    pub line: Option<Option<Stroke>>,
    /// Its shadow.
    pub shadow: Option<Shadow>,
}

/// The look of the text of a part.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TextLook {
    /// The font family.
    pub font: Option<String>,
    /// The size, in hundredths of a point.
    pub size: Option<u32>,
    /// Bold.
    pub bold: Option<bool>,
    /// Italic.
    pub italic: Option<bool>,
    /// Whether a line goes under it.
    pub underline: Option<bool>,
    /// Whether a line goes through it.
    pub strike: Option<bool>,
    /// The color.
    pub color: Option<Rgb>,
    /// How far it is turned, clockwise, in 60 000ths of a degree.
    pub rotation: Option<i64>,
}

/// The title of a chart or of an axis.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Title {
    /// What it says, with a line for each paragraph.
    pub words: String,
    /// The look of its text.
    pub text: TextLook,
    /// What is behind it.
    pub look: Look,
}

/// The legend.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Legend {
    /// Its left, its top and its width in the chart, from 0 to 1; none for above
    /// the plot.
    pub place: Option<[f64; 3]>,
    /// What is behind it.
    pub look: Look,
    /// The look of its text.
    pub text: TextLook,
}

/// Where a chart in 3D is seen from.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct View {
    /// The angle from above, in degrees.
    pub pitch: i32,
    /// The angle from the side, in degrees.
    pub yaw: i32,
}

/// What a group of series is drawn as.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Drawn {
    /// Columns.
    #[default]
    Columns,
    /// Bars, from left to right.
    Bars,
    /// Lines.
    Lines,
    /// Areas.
    Areas,
    /// The slices of a pie.
    Pie,
    /// The slices of a ring, with a hole of this percent of its size.
    Ring(u8),
    /// Points, by pairs of values.
    Points,
    /// Bubbles, by three values.
    Bubbles,
    /// A line around a center.
    Radar,
    /// An area around a center.
    FilledRadar,
}

/// How the series of a group stand to one another.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Grouping {
    /// Side by side, or each from the axis.
    #[default]
    Apart,
    /// One on the other.
    Stacked,
    /// One on the other, as parts of the whole.
    Percent,
}

/// A set of series that are drawn alike, by the same axes.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Group {
    /// What they are drawn as.
    pub drawn: Drawn,
    /// How they stand to one another.
    pub grouping: Grouping,
    /// Its series.
    pub series: Vec<Series>,
    /// The room between two sets of bars, in percent of the width of a bar.
    pub gap: Option<u16>,
    /// How much a bar covers the one beside it, in percent of its width.
    pub overlap: Option<i8>,
    /// Whether the bars of a chart in 3D are cylinders.
    pub cylinders: bool,
    /// Where the first slice starts, clockwise from the top, in degrees.
    pub first_angle: u16,
    /// The size of the bubbles, in percent of the usual one.
    pub bubble_scale: Option<u16>,
    /// Whether the width of a bubble says its size, and not its area.
    pub by_width: bool,
    /// Whether the bubbles of sizes under zero show.
    pub negative_bubbles: bool,
    /// The axes that it goes by, by their numbers.
    pub axes: Vec<u32>,
}

/// The values of a series, one for each category or point.
pub type Values = Vec<Option<f64>>;

/// A series.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Series {
    /// Its place among all the series of the chart, from 0.
    pub order: u32,
    /// Its name.
    pub name: Option<String>,
    /// The names of the categories.
    pub categories: Vec<String>,
    /// The code of the format of the categories that are numbers, as dates are, or
    /// of the values along x.
    pub category_code: Option<String>,
    /// The values along x, of points and bubbles.
    pub x: Option<Values>,
    /// The values.
    pub values: Values,
    /// The sizes of the bubbles.
    pub sizes: Option<Values>,
    /// The code of the format of the values, as `0.00`.
    pub code: Option<String>,
    /// Its look: that of a line has the line and no fill.
    pub look: Look,
    /// The marks of its points.
    pub marker: Option<Marker>,
    /// The points with a look of their own, as the slices of a pie.
    pub points: Vec<Point>,
    /// How far the slices stand out, in percent of the radius.
    pub explosion: u16,
    /// The labels of its values.
    pub labels: Option<Labels>,
    /// The trendline.
    pub trend: Option<Trend>,
    /// The error bars.
    pub errors: Vec<Errors>,
    /// Whether its line is a curve.
    pub smooth: bool,
}

/// A point of a series.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Point {
    /// Its place, from 0.
    pub index: u32,
    /// Its look.
    pub look: Look,
    /// How far it stands out, in percent of the radius.
    pub explosion: Option<u16>,
    /// Its label; none for as the series says.
    pub labels: Option<Labels>,
}

/// The mark of the points of a line.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Marker {
    /// Its shape; none for no mark.
    pub symbol: Option<Symbol>,
    /// Its size in points.
    pub size: Option<u8>,
    /// Its look.
    pub look: Look,
}

/// The shape of a mark.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Symbol {
    /// One that the program chooses.
    #[default]
    Automatic,
    /// A circle.
    Circle,
    /// A square.
    Square,
    /// A diamond.
    Diamond,
    /// A triangle.
    Triangle,
}

/// The labels of the values of a series, or of one of its points.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Labels {
    /// Whether they have the value.
    pub value: bool,
    /// Whether they have the name of the category.
    pub category: bool,
    /// Whether they have the name of the series.
    pub series: bool,
    /// Whether they have the part of the whole.
    pub percent: bool,
    /// Whether they have the size of the bubble.
    pub size: bool,
    /// Where they are.
    pub place: Option<Place>,
    /// The code of the format of their numbers; none for that of the values.
    pub code: Option<String>,
    /// The look of their text.
    pub text: TextLook,
}

impl Labels {
    /// Whether they say anything.
    pub fn show(&self) -> bool {
        self.value || self.category || self.series || self.percent || self.size
    }
}

/// Where a label is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[expect(missing_docs, reason = "each name says the place")]
pub enum Place {
    Center,
    InsideEnd,
    InsideBase,
    OutsideEnd,
    Above,
    Below,
    Left,
    Right,
}

/// What a trendline follows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TrendKind {
    /// A straight line.
    #[default]
    Linear,
    /// A logarithm.
    Logarithmic,
    /// A polynomial of a degree.
    Polynomial(u8),
    /// A power.
    Power,
    /// An exponential.
    Exponential,
    /// The average of so many points.
    MovingAverage(u16),
}

/// The trendline of a series.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Trend {
    /// What it follows.
    pub kind: TrendKind,
    /// Its name.
    pub name: Option<String>,
    /// Its line.
    pub look: Look,
    /// Whether its equation shows.
    pub equation: bool,
    /// Whether R² shows.
    pub r_squared: bool,
}

/// How long error bars are.
#[derive(Clone, Debug, PartialEq)]
pub enum ErrorAmount {
    /// A value.
    Fixed(f64),
    /// A percentage of each value.
    Percent(f64),
    /// So many standard deviations.
    Deviations(f64),
    /// The standard error.
    StandardError,
    /// A value for each point: over it, and under it.
    Each(Values, Values),
}

/// The error bars of a series.
#[derive(Clone, Debug, PartialEq)]
pub struct Errors {
    /// Whether they go along x.
    pub along_x: bool,
    /// Whether they go over the value.
    pub over: bool,
    /// Whether they go under the value.
    pub under: bool,
    /// How long they are.
    pub amount: ErrorAmount,
    /// Whether their ends have a bar across.
    pub ends: bool,
    /// Their line.
    pub look: Look,
}

/// What an axis has along it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AxisKind {
    /// The categories.
    #[default]
    Categories,
    /// The values.
    Values,
    /// The series of a chart in 3D, one behind the other.
    Series,
}

/// A side of the plot.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[expect(missing_docs, reason = "each name says the side")]
pub enum Side {
    #[default]
    Left,
    Right,
    Top,
    Bottom,
}

/// Where the marks of an axis are.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Marks {
    /// Nowhere.
    #[default]
    None,
    /// In the plot.
    In,
    /// Out of it.
    Out,
    /// Across its edge.
    Cross,
}

/// An axis.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Axis {
    /// Its number.
    pub id: u32,
    /// The number of the axis that it crosses.
    pub cross: u32,
    /// Whether it crosses that one at its greatest value.
    pub at_end: bool,
    /// What it has along it.
    pub kind: AxisKind,
    /// The side of the plot where it is.
    pub side: Side,
    /// Whether it does not show.
    pub hidden: bool,
    /// Whether it goes from its end to its start.
    pub reversed: bool,
    /// The base of the logarithm of its scale.
    pub log: Option<f64>,
    /// Its least value.
    pub min: Option<f64>,
    /// Its greatest value.
    pub max: Option<f64>,
    /// How far the major marks are from one another.
    pub major: Option<f64>,
    /// How far the minor marks are from one another.
    pub minor: Option<f64>,
    /// The look of the lines across the plot at the major marks.
    pub grid: Option<Look>,
    /// The look of those at the minor marks.
    pub minor_grid: Option<Look>,
    /// Its title.
    pub title: Option<Title>,
    /// The code of the format of its labels; none for that of the values.
    pub code: Option<String>,
    /// Where its major marks are.
    pub marks: Marks,
    /// Where its minor marks are.
    pub minor_marks: Marks,
    /// Whether it has labels.
    pub labels: bool,
    /// Its line.
    pub look: Look,
    /// The look of its labels.
    pub text: TextLook,
    /// How many categories go from one label to the next; none for as many as
    /// have room.
    pub every: Option<u32>,
    /// For the axis of the values: whether it crosses that of the categories at
    /// the first one, and not before the room of its bars.
    pub on_marks: bool,
}

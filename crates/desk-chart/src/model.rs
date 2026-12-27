// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The chart: its kind, its data and the look of its parts (GRF-01 to
//! GRF-20).

use std::sync::Arc;

use crate::cells::ChartCells;
use crate::draw::Element;
use desk_table::{
    Border, CellFill, Format, Gradient, GradientStop, HAlign, Length, LineEnd, LineStyle, Locale,
    Negative, Num, Picture, Rgba, Shadow,
};

/// What a chart draws (GRF-01).
#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize,
)]
pub enum ChartKind {
    /// Columns side by side.
    #[default]
    Column,
    /// Columns stacked.
    StackedColumn,
    /// Bars side by side.
    Bar,
    /// Bars stacked.
    StackedBar,
    /// Lines.
    Line,
    /// Areas.
    Area,
    /// Areas stacked.
    StackedArea,
    /// A pie, of the first value of each series.
    Pie,
    /// Points by pairs of values: x and y.
    Scatter,
    /// Two series, each a column, a line or an area.
    Mixed,
    /// Like Mixed, with the second series on a second value axis on the
    /// right.
    TwoAxis,
    /// A pie with a hole in the middle, of the first value of each series
    /// (W141, W145).
    Donut,
    /// A spoke for each category, with each series as a closed line
    /// around the center (W141).
    Radar,
    /// Bubbles by values of three: x, y and the size (W141).
    Bubble,
}

impl ChartKind {
    /// All the kinds, in the order of the chart menu.
    pub const ALL: [Self; 14] = [
        Self::Column,
        Self::StackedColumn,
        Self::Bar,
        Self::StackedBar,
        Self::Line,
        Self::Area,
        Self::StackedArea,
        Self::Pie,
        Self::Donut,
        Self::Scatter,
        Self::Bubble,
        Self::Radar,
        Self::Mixed,
        Self::TwoAxis,
    ];

    /// Whether the kind can be drawn in 3D: all but scatter, bubble,
    /// radar, mixed and 2 axes, and the donut, which Pages 15.4 has in 2D
    /// only (W141).
    pub fn has_3d(self) -> bool {
        !matches!(
            self,
            Self::Scatter | Self::Bubble | Self::Radar | Self::Donut | Self::Mixed | Self::TwoAxis
        )
    }

    /// Whether the kind is round: a pie or a donut.
    pub fn is_round(self) -> bool {
        matches!(self, Self::Pie | Self::Donut)
    }

    /// Whether the kind places its points by x values: scatter and bubble
    /// (W142).
    pub fn has_x_values(self) -> bool {
        matches!(self, Self::Scatter | Self::Bubble)
    }

    /// Whether the kind draws bars or columns, whose ends can be rounded
    /// (W145).
    pub fn has_bars(self) -> bool {
        matches!(
            self,
            Self::Column
                | Self::StackedColumn
                | Self::Bar
                | Self::StackedBar
                | Self::Mixed
                | Self::TwoAxis
        )
    }

    /// Whether the series are stacked.
    pub fn is_stacked(self) -> bool {
        matches!(
            self,
            Self::StackedColumn | Self::StackedBar | Self::StackedArea
        )
    }

    /// Whether the kind comes as an interactive chart, in 2D (W141): as
    /// Insert > Chart of Pages 15.4 offers it.
    pub fn can_be_interactive(self) -> bool {
        matches!(
            self,
            Self::Column | Self::Bar | Self::Scatter | Self::Bubble
        )
    }

    /// Whether the categories go down and the values across.
    pub fn is_horizontal(self) -> bool {
        matches!(self, Self::Bar | Self::StackedBar)
    }

    /// Whether the kind takes error bars: those of values along an axis
    /// (GRF-13). The guide does not name a stack of areas, and Pages shows
    /// them for it (PS-1525).
    pub fn has_error_bars(self) -> bool {
        !self.is_round() && self != Self::Radar
    }

    /// Whether the kind takes trendlines (GRF-14): those that take error
    /// bars and are not stacked.
    pub fn has_trendlines(self) -> bool {
        !self.is_round() && self != Self::Radar && !self.is_stacked()
    }
}

/// What a series of a mixed or 2-axis chart draws (GRF-19).
#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize,
)]
pub enum SeriesKind {
    /// Columns.
    #[default]
    Column,
    /// A line.
    Line,
    /// An area.
    Area,
}

/// The data of a chart: a table of values with names for its rows and
/// columns, as the Chart Data Editor shows it (GRF-02, GRF-03).
#[derive(Clone, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct ChartData {
    /// The names of the rows.
    pub rows: Vec<String>,
    /// The names of the columns.
    pub cols: Vec<String>,
    /// The values, by rows; none for an empty cell.
    pub values: Vec<Vec<Option<Num>>>,
    /// The format of the numbers of each series, for those that come from
    /// cells (T117).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub formats: Vec<Option<Format>>,
}

impl ChartData {
    /// The data of a new chart, as iWork fills it: two regions over four
    /// years (GRF-03).
    pub fn sample() -> Self {
        let v = |row: [f64; 4]| row.iter().map(|x| Some(Num(*x))).collect();
        Self {
            rows: vec!["Region 1".into(), "Region 2".into()],
            cols: vec!["2007".into(), "2008".into(), "2009".into(), "2010".into()],
            values: vec![v([17.0, 26.0, 53.0, 96.0]), v([55.0, 43.0, 70.0, 58.0])],
            formats: Vec::new(),
        }
    }

    /// Whether there is a row of values for each row name, with a value
    /// for each column name. Data made by Desk always has; data read
    /// from a file may not, and drawing it would index past its rows.
    pub fn is_consistent(&self) -> bool {
        self.values.len() == self.rows.len()
            && self.values.iter().all(|row| row.len() == self.cols.len())
    }

    /// The value at a row and a column.
    pub fn get(&self, row: usize, col: usize) -> Option<f64> {
        self.values
            .get(row)?
            .get(col)
            .copied()
            .flatten()
            .map(|n| n.0)
    }

    /// Sets the value at a row and a column, growing the data as needed.
    pub fn set(&mut self, row: usize, col: usize, value: Option<f64>) {
        while self.rows.len() <= row {
            self.rows.push(String::new());
        }
        while self.cols.len() <= col {
            self.cols.push(String::new());
        }
        self.normalize();
        self.values[row][col] = value.map(Num);
    }

    /// Makes every row as long as the names of the columns.
    pub fn normalize(&mut self) {
        let cols = self.cols.len();
        self.values.resize_with(self.rows.len(), Vec::new);
        for row in &mut self.values {
            row.resize(cols, None);
        }
    }

    /// Adds a row before `at`.
    pub fn insert_row(&mut self, at: usize, name: String) {
        let at = at.min(self.rows.len());
        self.rows.insert(at, name);
        self.values.insert(at, vec![None; self.cols.len()]);
    }

    /// Adds a column before `at`.
    pub fn insert_col(&mut self, at: usize, name: String) {
        let at = at.min(self.cols.len());
        self.cols.insert(at, name);
        for row in &mut self.values {
            row.insert(at.min(row.len()), None);
        }
    }

    /// Deletes a column.
    pub fn delete_col(&mut self, at: usize) {
        if at < self.cols.len() {
            self.cols.remove(at);
            for row in &mut self.values {
                if at < row.len() {
                    row.remove(at);
                }
            }
        }
    }

    /// The data from text pasted from a spreadsheet: a tab between
    /// cells and a line between rows, with names in the first row and
    /// column (GRF-03).
    pub fn from_text(text: &str) -> Self {
        let lines: Vec<Vec<&str>> = text
            .lines()
            .filter(|l| !l.trim().is_empty())
            .map(|l| l.split('\t').collect())
            .collect();
        let Some(first) = lines.first() else {
            return Self {
                rows: Vec::new(),
                cols: Vec::new(),
                values: Vec::new(),
                formats: Vec::new(),
            };
        };
        let cols: Vec<String> = first.iter().skip(1).map(|s| s.trim().to_owned()).collect();
        let mut data = Self {
            rows: Vec::new(),
            cols,
            values: Vec::new(),
            formats: Vec::new(),
        };
        for line in &lines[1..] {
            data.rows
                .push(line.first().map_or(String::new(), |s| s.trim().to_owned()));
            data.values.push(
                line.iter()
                    .skip(1)
                    .map(|s| {
                        let t = s.trim().replace(' ', "");
                        // With both marks, the last is the decimal one, as
                        // in 1,234.56 and 1.234,56; a comma alone is one.
                        let t = match (t.rfind(','), t.rfind('.')) {
                            (Some(comma), Some(dot)) if comma > dot => {
                                t.replace('.', "").replace(',', ".")
                            }
                            (Some(_), Some(_)) => t.replace(',', ""),
                            (Some(_), None) => t.replace(',', "."),
                            _ => t,
                        };
                        t.parse::<f64>().ok().map(Num)
                    })
                    .collect(),
            );
        }
        data.normalize();
        data
    }
}

/// A fill of a series: a color, a gradient or a texture of the
/// collections of iWork, such as marble and wood (GRF-11).
#[derive(Clone, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum SeriesFill {
    /// One color.
    Color(Rgba),
    /// A gradient from the top to the bottom of the bar or slice.
    Gradient(Rgba, Rgba),
    /// A texture, by name, drawn in its main color with its grain.
    Texture(Texture),
    /// A fill of a cell or an object: a gradient at an angle, one of several
    /// colors or a picture (T126).
    Fill(CellFill),
}

impl SeriesFill {
    /// This fill as that of a cell or an object, with the same colors in the
    /// same places; none for no fill.
    pub fn as_fill(&self) -> Option<CellFill> {
        let fill = match self {
            Self::Color(color) => CellFill::Color(*color),
            Self::Gradient(from, to) => CellFill::Gradient {
                from: *from,
                to: *to,
                angle: 27_000,
            },
            Self::Texture(texture) => CellFill::Advanced(Gradient {
                stops: texture.stops(),
                angle: 0,
                center: None,
            }),
            Self::Fill(fill) => fill.clone(),
        };
        (fill != CellFill::NOTHING).then_some(fill)
    }
}

impl From<Option<CellFill>> for SeriesFill {
    fn from(fill: Option<CellFill>) -> Self {
        match fill.unwrap_or(CellFill::NOTHING) {
            CellFill::Color(color) => Self::Color(color),
            fill => Self::Fill(fill),
        }
    }
}

/// The textures of the fill collections (GRF-11).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum Texture {
    /// Marble.
    Marble,
    /// Wood.
    Wood,
    /// Brushed metal.
    Metal,
    /// Stone.
    Stone,
    /// Fabric.
    Fabric,
}

impl Texture {
    /// Its grain, as bands of its two colors from left to right.
    pub fn stops(self) -> Vec<GradientStop> {
        let color = |i: u16| {
            if i.is_multiple_of(2) {
                self.base()
            } else {
                self.grain()
            }
        };
        (0..=8)
            .map(|i| GradientStop::new(i * 125, color(i)))
            .collect()
    }

    /// The main color of the texture.
    pub fn base(self) -> Rgba {
        match self {
            Self::Marble => Rgba::rgb(0xe8, 0xe4, 0xdc),
            Self::Wood => Rgba::rgb(0xa8, 0x6f, 0x3e),
            Self::Metal => Rgba::rgb(0xb4, 0xb9, 0xbf),
            Self::Stone => Rgba::rgb(0x8c, 0x87, 0x7e),
            Self::Fabric => Rgba::rgb(0x4a, 0x6b, 0x8a),
        }
    }

    /// The color of its grain.
    pub fn grain(self) -> Rgba {
        match self {
            Self::Marble => Rgba::rgb(0xb8, 0xb0, 0xa2),
            Self::Wood => Rgba::rgb(0x7a, 0x4a, 0x24),
            Self::Metal => Rgba::rgb(0x8f, 0x95, 0x9c),
            Self::Stone => Rgba::rgb(0x6a, 0x65, 0x5e),
            Self::Fabric => Rgba::rgb(0x33, 0x4d, 0x66),
        }
    }
}

/// A collection of fills that the Chart inspector applies to all the
/// series at once (GRF-11).
#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize,
)]
pub enum Collection {
    /// The colors of new charts.
    #[default]
    Default,
    /// Soft colors.
    Pastel,
    /// Grays.
    Gray,
    /// Gradients of the default colors.
    Gradients,
    /// Textures.
    Textures,
}

impl Collection {
    /// All the collections, in the order of the inspector.
    pub const ALL: [Self; 5] = [
        Self::Default,
        Self::Pastel,
        Self::Gray,
        Self::Gradients,
        Self::Textures,
    ];

    /// The fill of the nth series.
    pub fn fill(self, n: usize) -> SeriesFill {
        const DEFAULT: [Rgba; 8] = [
            Rgba::rgb(0x35, 0x84, 0xe4),
            Rgba::rgb(0x33, 0xd1, 0x7a),
            Rgba::rgb(0xf6, 0xd3, 0x2d),
            Rgba::rgb(0xff, 0x78, 0x00),
            Rgba::rgb(0xe0, 0x1b, 0x24),
            Rgba::rgb(0x91, 0x41, 0xac),
            Rgba::rgb(0x98, 0x6a, 0x44),
            Rgba::rgb(0x77, 0x76, 0x7b),
        ];
        const PASTEL: [Rgba; 6] = [
            Rgba::rgb(0x99, 0xc1, 0xf1),
            Rgba::rgb(0x8f, 0xf0, 0xa4),
            Rgba::rgb(0xf9, 0xf0, 0x6b),
            Rgba::rgb(0xff, 0xbe, 0x6f),
            Rgba::rgb(0xf6, 0x61, 0x51),
            Rgba::rgb(0xdc, 0x8a, 0xdd),
        ];
        const GRAY: [Rgba; 5] = [
            Rgba::rgb(0x3d, 0x38, 0x46),
            Rgba::rgb(0x5e, 0x5c, 0x64),
            Rgba::rgb(0x77, 0x76, 0x7b),
            Rgba::rgb(0x9a, 0x99, 0x96),
            Rgba::rgb(0xc0, 0xbf, 0xbc),
        ];
        const TEXTURES: [Texture; 5] = [
            Texture::Fabric,
            Texture::Wood,
            Texture::Marble,
            Texture::Stone,
            Texture::Metal,
        ];
        match self {
            Self::Default => SeriesFill::Color(DEFAULT[n % DEFAULT.len()]),
            Self::Pastel => SeriesFill::Color(PASTEL[n % PASTEL.len()]),
            Self::Gray => SeriesFill::Color(GRAY[n % GRAY.len()]),
            Self::Gradients => {
                let c = DEFAULT[n % DEFAULT.len()];
                SeriesFill::Gradient(lighter(c), c)
            }
            Self::Textures => SeriesFill::Texture(TEXTURES[n % TEXTURES.len()]),
        }
    }
}

/// A color mixed with white, by a third.
pub fn lighter(c: Rgba) -> Rgba {
    let mix = |v: u8| (u16::from(v) + (255 - u16::from(v)) / 3) as u8;
    Rgba::rgb(mix(c.r), mix(c.g), mix(c.b))
}

/// A color mixed with black, by a quarter.
pub fn darker(c: Rgba) -> Rgba {
    let mix = |v: u8| (u16::from(v) * 3 / 4) as u8;
    Rgba {
        a: c.a,
        ..Rgba::rgb(mix(c.r), mix(c.g), mix(c.b))
    }
}

/// The shadow of new lines, bars and points.
pub const DEFAULT_SHADOW: Shadow = Shadow {
    angle: 315,
    offset: Length::from_millipoints(2_830),
    blur: Length::from_points(3),
    opacity: 38,
    color: Rgba::BLACK,
};

fn default_shadow() -> Shadow {
    DEFAULT_SHADOW
}

/// A line of a chart that is not of a series: a gridline, an error bar or a
/// reference line (T121, T124, T125).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct ChartLine {
    /// Its kind, color and width.
    pub line: Border,
    /// The shadow it casts, if any.
    pub shadow: Option<Shadow>,
}

impl ChartLine {
    /// A line with no shadow.
    const fn new(width: u32, color: Rgba, style: LineStyle) -> Self {
        let line = Border {
            width,
            color,
            style,
        };
        Self { line, shadow: None }
    }

    /// The major gridlines and the radial lines of a new chart.
    pub const GRID: Self = Self::new(500, Rgba::rgb(0xd0, 0xd0, 0xd0), LineStyle::Solid);
    /// Its minor gridlines.
    pub const MINOR_GRID: Self = Self::new(500, Rgba::rgb(0xd0, 0xd0, 0xd0), LineStyle::Dashed);
    /// The radial lines of a new radar chart.
    pub const RADIAL: Self = Self::new(500, Rgba::rgb(0x77, 0x76, 0x7b), LineStyle::Solid);
    /// Its error bars.
    pub const ERROR_BAR: Self = Self::new(750, Rgba::rgb(0x24, 0x1f, 0x31), LineStyle::Solid);
    /// Its reference lines.
    pub const REFERENCE: Self = Self::new(1_750, Rgba::rgb(0x5e, 0x5c, 0x64), LineStyle::Solid);
}

fn grid() -> ChartLine {
    ChartLine::GRID
}

fn minor_grid() -> ChartLine {
    ChartLine::MINOR_GRID
}

fn radial() -> ChartLine {
    ChartLine::RADIAL
}

fn error_bar() -> ChartLine {
    ChartLine::ERROR_BAR
}

/// The reference lines of the files that say nothing of their look.
fn reference() -> ChartLine {
    ChartLine::new(1_000, ChartLine::REFERENCE.line.color, LineStyle::Dashed)
}

/// Where the tick marks of an axis are (T121).
#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize,
)]
pub enum TickPlace {
    /// From the edge of the plot into it.
    Inside,
    /// Half in the plot and half out of it.
    Centered,
    /// From the edge of the plot outward.
    #[default]
    Outside,
}

/// An axis of a chart.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum AxisId {
    /// The axis of the values: of y, for a chart of points.
    Value,
    /// The second axis of the values of a 2-axis chart.
    Second,
    /// The axis of the values of x of a chart of points.
    X,
    /// The axis of the categories.
    Category,
}

/// Which side of the plot of a chart in 3D the labels of its value axis are
/// on (T121).
#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize,
)]
pub enum AxisSide {
    /// The left.
    #[default]
    Automatic,
    /// The left, however the chart is turned.
    Left,
    /// The right.
    Right,
}

/// The mark of the points of a line or a scatter chart (GRF-17).
#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize,
)]
pub enum Symbol {
    /// No mark.
    #[default]
    None,
    /// A circle.
    Circle,
    /// A triangle.
    Triangle,
    /// A square.
    Square,
    /// A diamond.
    Diamond,
    /// A triangle that points down.
    InvertedTriangle,
}

/// Where the value labels of a series sit (GRF-12).
#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize,
)]
pub enum LabelPosition {
    /// Above the bar or the point, or outside the end of a bar.
    #[default]
    Outside,
    /// Inside the end of the bar.
    InsideEnd,
    /// In the middle of the bar or the slice.
    Middle,
    /// Inside the base of the bar.
    InsideBase,
}

/// How a value is written on an axis or in a label (GRF-10, GRF-12, T122):
/// in a format of the cells of a table, between two texts.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(from = "StoredNumberStyle", into = "StoredNumberStyle")]
pub struct NumberStyle {
    /// The format; none for that of the data, a number with as many decimals
    /// as it has.
    pub format: Option<Format>,
    /// Text before the number, as a currency.
    pub prefix: String,
    /// Text after the number, as a unit or %.
    pub suffix: String,
}

/// [`NumberStyle`] in a file. The three fields that phase C5 made a format of
/// a cell are still written, for a Desk of before it.
#[derive(serde::Serialize, serde::Deserialize)]
struct StoredNumberStyle {
    decimals: Option<u8>,
    prefix: String,
    suffix: String,
    thousands: bool,
    parentheses: bool,
    #[serde(default)]
    format: Option<Format>,
}

impl From<StoredNumberStyle> for NumberStyle {
    fn from(stored: StoredNumberStyle) -> Self {
        let own = stored.decimals.is_some() || !stored.thousands || stored.parentheses;
        let number = || Format::Number {
            decimals: stored.decimals,
            thousands: stored.thousands,
            negative: match stored.parentheses {
                true => Negative::Parentheses,
                false => Negative::Minus,
            },
        };
        Self {
            format: stored.format.or_else(|| own.then(number)),
            prefix: stored.prefix,
            suffix: stored.suffix,
        }
    }
}

impl From<NumberStyle> for StoredNumberStyle {
    fn from(style: NumberStyle) -> Self {
        let (decimals, thousands, negative) = match &style.format {
            Some(Format::Number {
                decimals,
                thousands,
                negative,
            }) => (*decimals, *thousands, *negative),
            _ => (None, true, Negative::Minus),
        };
        Self {
            decimals,
            prefix: style.prefix,
            suffix: style.suffix,
            thousands,
            parentheses: matches!(negative, Negative::Parentheses | Negative::RedParentheses),
            format: style.format,
        }
    }
}

impl NumberStyle {
    /// A value written in this style, as numbers are written in a locale.
    pub fn write(&self, value: f64, locale: &Locale) -> String {
        let plain = Format::Number {
            decimals: None,
            thousands: true,
            negative: Negative::Minus,
        };
        let format = self.format.as_ref().unwrap_or(&plain);
        let shown = |value: f64| format.show(&format.value_of(value), locale).text;
        let (negative, decimals) = match format {
            Format::Number {
                negative, decimals, ..
            }
            | Format::Currency {
                negative, decimals, ..
            }
            | Format::Percent {
                negative, decimals, ..
            } => (*negative, *decimals),
            // The others write their sign themselves.
            _ => return format!("{}{}{}", self.prefix, shown(value), self.suffix),
        };
        // An axis adds steps up, which leaves digits past the sixth decimal.
        // They go away but where a person asked for so many decimals.
        let value = match (value * 1e6).round() / 1e6 {
            rounded if rounded.is_finite() && decimals.is_none() => rounded,
            _ => value,
        };
        // The sign goes before the text in front of the number.
        let number = shown(value.abs());
        let nothing = !number.chars().any(|c| c.is_ascii_digit() && c != '0');
        let body = format!("{}{number}{}", self.prefix, self.suffix);
        match negative {
            _ if value >= 0.0 || nothing => body,
            Negative::Parentheses | Negative::RedParentheses => format!("({body})"),
            Negative::Minus | Negative::Red => format!("-{body}"),
        }
    }
}

/// Which value a label of a point shows, in a scatter or a bubble chart
/// (T122).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum PointValue {
    /// Its place along x.
    X,
    /// Its place along y.
    Y,
    /// The size of a bubble.
    Size,
}

/// Where the label of a point is, from the point: up, across it or down, and
/// to its left, in its middle or to its right (T122).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[expect(missing_docs, reason = "each name says the place")]
pub enum PointPlace {
    TopLeft,
    Top,
    TopRight,
    Left,
    Middle,
    Right,
    BottomLeft,
    Bottom,
    BottomRight,
}

impl PointPlace {
    /// How far right and down the label is, each from -1 to 1.
    pub(crate) fn way(self) -> (f32, f32) {
        match self {
            Self::TopLeft => (-1.0, -1.0),
            Self::Top => (0.0, -1.0),
            Self::TopRight => (1.0, -1.0),
            Self::Left => (-1.0, 0.0),
            Self::Middle => (0.0, 0.0),
            Self::Right => (1.0, 0.0),
            Self::BottomLeft => (-1.0, 1.0),
            Self::Bottom => (0.0, 1.0),
            Self::BottomRight => (1.0, 1.0),
        }
    }
}

/// The sums above the stacks of a stacked chart (T123).
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct SummaryLabels {
    /// How they are written.
    pub number: NumberStyle,
    /// How far from the stack they are, in points, beside where they are at
    /// first.
    pub offset: i16,
    /// Their text, formatted apart from the rest of the chart; none for that
    /// of the chart.
    pub text: Option<ChartText>,
}

/// The value labels of a series (GRF-12).
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct ValueLabels {
    /// Whether they show.
    pub show: bool,
    /// Where they sit.
    pub position: LabelPosition,
    /// How they are written.
    pub number: NumberStyle,
    /// Their text, formatted apart from the rest of the chart (B-013);
    /// none for that of the chart. New in W4: files written before take
    /// none.
    #[serde(default)]
    pub text: Option<ChartText>,
    /// Whether the name of the series shows too, in a scatter or a bubble
    /// chart.
    #[serde(default)]
    pub series_name: bool,
    /// Which value of a point shows; none for the size of a bubble and the y
    /// of another point.
    #[serde(default)]
    pub value: Option<PointValue>,
    /// Where they are beside a point; none for the middle of a bubble and
    /// above another point.
    #[serde(default)]
    pub place: Option<PointPlace>,
    /// Whether one that would cover another is left out. A chart of an older
    /// file shows them all.
    #[serde(default)]
    pub fit: bool,
}

/// Which way error bars go (GRF-13).
#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize,
)]
pub enum ErrorDirection {
    /// Above and below.
    #[default]
    Both,
    /// Above.
    Positive,
    /// Below.
    Negative,
}

/// How long error bars are (GRF-13).
#[derive(Clone, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum ErrorAmount {
    /// A fixed value.
    Fixed(Num),
    /// A percentage of each value.
    Percent(Num),
    /// A number of standard deviations of the series.
    StandardDeviation(Num),
    /// The standard error of the series.
    StandardError,
    /// Values of their own for each point: positive and negative.
    Custom(Arc<[(Num, Num)]>),
}

/// The error bars of a series (GRF-13).
#[derive(Clone, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct ErrorBars {
    /// Which way they go.
    pub direction: ErrorDirection,
    /// How long they are.
    pub amount: ErrorAmount,
    /// Always false: `x_errors` of a series has the ones along x. No Desk
    /// wrote it true, so there is nothing to read from it, but an older one
    /// does not read a chart without it.
    #[serde(default)]
    pub along_x: bool,
    /// Their line.
    #[serde(default = "error_bar")]
    pub line: ChartLine,
    /// What each end of a bar ends in.
    #[serde(default = "bar_end")]
    pub ends: LineEnd,
    /// Whether one that would cover another is left out. A chart of an older
    /// file shows them all.
    #[serde(default)]
    pub fit: bool,
}

fn bar_end() -> LineEnd {
    LineEnd::Bar
}

impl ErrorBars {
    /// Error bars both ways, as long as an amount, with the look of new ones.
    pub fn new(amount: ErrorAmount) -> Self {
        Self {
            direction: ErrorDirection::Both,
            amount,
            along_x: false,
            line: ChartLine::ERROR_BAR,
            ends: LineEnd::Bar,
            fit: true,
        }
    }
}

/// The kind of a trendline (GRF-14).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum TrendKind {
    /// A straight line.
    Linear,
    /// a + b ln x.
    Logarithmic,
    /// A polynomial of an order from 2 to 6.
    Polynomial(u8),
    /// a x^b.
    Power,
    /// a e^(bx).
    Exponential,
    /// The average of the last points, over a period from 2.
    MovingAverage(u8),
}

/// A trendline of a series (GRF-14).
#[derive(Clone, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct Trendline {
    /// Its kind.
    pub kind: TrendKind,
    /// Whether the equation shows.
    pub show_equation: bool,
    /// Whether R² shows.
    pub show_r_squared: bool,
    /// A label of its own, shown beside it when not empty.
    pub label: String,
    /// Its color; none for that of the series.
    pub color: Option<Rgba>,
    /// Its width, in thousandths of a point.
    #[serde(default = "trend_width")]
    pub width: u32,
    /// How it is drawn.
    #[serde(default = "trend_style")]
    pub style: LineStyle,
    /// The shadow it casts, if any.
    #[serde(default)]
    pub shadow: Option<Shadow>,
}

fn trend_width() -> u32 {
    1_000
}

fn trend_style() -> LineStyle {
    LineStyle::Dashed
}

impl Trendline {
    /// A trendline with nothing written beside it, with the look of new ones.
    pub fn new(kind: TrendKind) -> Self {
        Self {
            kind,
            show_equation: false,
            show_r_squared: false,
            label: String::new(),
            color: None,
            width: 2_000,
            style: LineStyle::Solid,
            shadow: None,
        }
    }

    /// Its line, for a series of a color.
    pub(crate) fn line(&self, series: Rgba) -> ChartLine {
        ChartLine {
            line: Border {
                width: self.width,
                color: self.color.unwrap_or_else(|| darker(series)),
                style: self.style,
            },
            shadow: self.shadow,
        }
    }
}

/// The look of a series (GRF-11, GRF-12, GRF-16, GRF-17).
#[derive(Clone, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct SeriesStyle {
    /// How bars, areas and slices are filled.
    pub fill: SeriesFill,
    /// How opaque, in percent.
    pub opacity: u8,
    /// The outline: width in thousandths of a point and color; none for
    /// no outline.
    pub stroke: Option<(u32, Rgba)>,
    /// How the outline is drawn.
    #[serde(default)]
    pub stroke_style: LineStyle,
    /// Whether it casts a shadow.
    pub shadow: bool,
    /// The shadow it casts.
    #[serde(default = "default_shadow")]
    pub shadow_look: Shadow,
    /// The mark of its points.
    pub symbol: Symbol,
    /// The mark of its points where it is drawn as an area. It is apart from
    /// that of a line, so that the areas of an older file still have none.
    #[serde(default)]
    pub area_symbol: Symbol,
    /// The size of the mark, in points; 0 for one that goes with the line.
    pub symbol_size: u8,
    /// The outline of the mark, if it has one.
    #[serde(default = "symbol_stroke")]
    pub symbol_stroke: Option<Border>,
    /// What fills the mark; none for the color of the line.
    #[serde(default)]
    pub symbol_fill: Option<SeriesFill>,
    /// Whether the line between points is a curve.
    pub curved: bool,
    /// Whether a line chart or a radar shows its points alone, without the
    /// line that joins them. A scatter chart has [`Self::connect`].
    #[serde(default)]
    pub no_line: bool,
    /// The width of its line, in thousandths of a point.
    pub line_width: u32,
    /// How its line is drawn.
    #[serde(default)]
    pub line_style: LineStyle,
    /// For a 2-axis chart: whether it goes by the second value axis; none
    /// for every other series, as a new chart has them.
    #[serde(default)]
    pub second_axis: Option<bool>,
    /// Whether points of a scatter chart are joined by a line.
    pub connect: bool,
    /// The value labels.
    pub labels: ValueLabels,
    /// The error bars, along the values.
    pub errors: Option<ErrorBars>,
    /// For a scatter or a bubble chart: the error bars along x.
    #[serde(default)]
    pub x_errors: Option<ErrorBars>,
    /// The trendline.
    pub trend: Option<Trendline>,
    /// What it draws in a mixed or 2-axis chart.
    pub kind: SeriesKind,
    /// How far the slice of a pie stands out, in percent of the radius
    /// (GRF-15).
    pub explode: u8,
}

fn symbol_stroke() -> Option<Border> {
    Some(Border::solid(750, Rgba::WHITE))
}

impl SeriesStyle {
    /// The look of the nth series of a new chart.
    pub fn nth(n: usize) -> Self {
        Self {
            fill: Collection::Default.fill(n),
            opacity: 100,
            stroke: None,
            stroke_style: LineStyle::Solid,
            shadow: false,
            shadow_look: DEFAULT_SHADOW,
            symbol: Symbol::Circle,
            area_symbol: Symbol::None,
            symbol_size: 6,
            symbol_stroke: symbol_stroke(),
            symbol_fill: None,
            curved: false,
            no_line: false,
            line_width: 2_000,
            line_style: LineStyle::Solid,
            second_axis: None,
            connect: false,
            labels: ValueLabels {
                fit: true,
                ..ValueLabels::default()
            },
            errors: None,
            x_errors: None,
            trend: None,
            kind: if n == 0 {
                SeriesKind::Column
            } else {
                SeriesKind::Line
            },
            explode: 0,
        }
    }

    /// The shadow it casts, if any.
    pub fn cast(&self) -> Option<Shadow> {
        self.shadow.then_some(self.shadow_look)
    }

    /// How large its marks are, in points: three times its line, but no less
    /// than those of a new chart, when they go with it.
    pub fn mark_size(&self) -> u8 {
        match self.symbol_size {
            0 => (self.line_width.saturating_mul(3) / 1000).clamp(6, 72) as u8,
            size => size,
        }
    }

    /// The main color of the fill.
    pub fn color(&self) -> Rgba {
        let color = match &self.fill {
            SeriesFill::Color(c) => Some(*c),
            SeriesFill::Gradient(_, c) => Some(*c),
            SeriesFill::Texture(t) => Some(t.base()),
            SeriesFill::Fill(fill) => fill.one_color(),
        };
        // A picture and no fill have no color: the line of their series is
        // gray.
        let shown = color.filter(|color| color.a > 0);
        shown.unwrap_or(Rgba::rgb(0x77, 0x76, 0x7b))
    }

    /// The line that joins its points.
    fn joining(&self) -> Border {
        Border {
            width: self.line_width,
            color: self.color(),
            style: self.line_style,
        }
    }
}

/// The scale of a value axis (GRF-10).
#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize,
)]
pub enum Scale {
    /// Linear.
    #[default]
    Linear,
    /// Logarithmic, in powers of 10.
    Logarithmic,
    /// Percent: each category of stacked series adds up to 100%.
    Percent,
}

/// A value axis (GRF-10).
#[derive(Clone, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct ValueAxis {
    /// The least value; none for automatic.
    pub min: Option<Num>,
    /// The greatest value; none for automatic.
    pub max: Option<Num>,
    /// How many steps between the least and the greatest; none for
    /// automatic.
    pub steps: Option<u8>,
    /// Whether the labels show.
    pub labels: bool,
    /// Whether the label of the least value shows.
    pub min_label: bool,
    /// Whether the major gridlines show.
    pub gridlines: bool,
    /// Whether the minor gridlines show.
    pub minor_gridlines: bool,
    /// Whether tick marks show.
    pub ticks: bool,
    /// Whether the axis line shows.
    pub line: bool,
    /// The title; none when it does not show.
    pub title: Option<String>,
    /// The scale.
    pub scale: Scale,
    /// How the labels are written.
    pub number: NumberStyle,
    /// The reference lines across the plot at values of this axis (W144).
    /// New in W4: files written before take none.
    #[serde(default)]
    pub reference_lines: Vec<ReferenceLine>,
    /// The look of the major gridlines.
    #[serde(default = "grid")]
    pub grid: ChartLine,
    /// The look of the minor gridlines.
    #[serde(default = "minor_grid")]
    pub minor_grid: ChartLine,
    /// Where the tick marks are.
    #[serde(default)]
    pub tick_place: TickPlace,
    /// Whether shorter tick marks show at the steps between the major ones.
    #[serde(default)]
    pub minor_ticks: bool,
    /// Which side of a chart in 3D its labels are on.
    #[serde(default)]
    pub side: AxisSide,
    /// How many minor gridlines and tick marks go between two major ones, as Minor
    /// Steps of the Axis tab of Pages 15.4 (B-087), from 1 to 9. New in
    /// W5: files written before take 1, the line halfway they had.
    #[serde(default = "one_minor_step")]
    pub minor_steps: u8,
    /// The angle the labels are written at, counterclockwise in degrees
    /// from -90 to 90, as Label Angle of the Axis tab (B-087). New in W5:
    /// files written before take 0.
    #[serde(default)]
    pub label_angle: i16,
}

fn one_minor_step() -> u8 {
    1
}

/// The value a reference line marks (W144), as Pages 15.4 offers them in
/// Reference Lines of the Axis tab.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum ReferenceKind {
    /// The average of the values the axis shows.
    Average,
    /// Their median.
    Median,
    /// The least of them.
    Minimum,
    /// The greatest of them.
    Maximum,
    /// A value given.
    Custom(Num),
}

impl ReferenceKind {
    /// The value it marks among the values the axis shows; none when
    /// there are none.
    pub fn value(self, values: &[f64]) -> Option<f64> {
        let mut values: Vec<f64> = values.iter().copied().filter(|v| v.is_finite()).collect();
        values.sort_by(f64::total_cmp);
        let n = values.len();
        match self {
            Self::Custom(v) => v.0.is_finite().then_some(v.0),
            _ if n == 0 => None,
            Self::Average => Some(values.iter().sum::<f64>() / n as f64),
            Self::Median if n % 2 == 1 => Some(values[n / 2]),
            Self::Median => Some((values[n / 2 - 1] + values[n / 2]) / 2.0),
            Self::Minimum => values.first().copied(),
            Self::Maximum => values.last().copied(),
        }
    }
}

/// A line across the plot at a value of an axis, with its name and its
/// value beside it (W144).
#[derive(Clone, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct ReferenceLine {
    /// What it marks.
    pub kind: ReferenceKind,
    /// Its name, written beside it when `show_name`.
    pub name: String,
    /// Whether the name shows.
    pub show_name: bool,
    /// Whether the value shows, as the labels of the axis write it.
    pub show_value: bool,
    /// Its line.
    #[serde(default = "reference")]
    pub line: ChartLine,
    /// The text of its name and its value, when formatted apart from the rest
    /// of the chart (T121).
    #[serde(default)]
    pub text: Option<ChartText>,
}

impl Default for ValueAxis {
    fn default() -> Self {
        Self {
            min: None,
            max: None,
            steps: None,
            labels: true,
            min_label: true,
            gridlines: true,
            minor_gridlines: false,
            ticks: false,
            line: false,
            title: None,
            scale: Scale::Linear,
            number: NumberStyle::default(),
            reference_lines: Vec::new(),
            grid: ChartLine::GRID,
            minor_grid: ChartLine::MINOR_GRID,
            tick_place: TickPlace::Outside,
            minor_ticks: false,
            side: AxisSide::Automatic,
            minor_steps: 1,
            label_angle: 0,
        }
    }
}

/// The category axis (GRF-10).
#[derive(Clone, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct CategoryAxis {
    /// Whether the labels show.
    pub labels: bool,
    /// The labels show every so many categories, from 1.
    pub every: u16,
    /// Whether the last label shows even when it is not one of those.
    pub last: bool,
    /// Whether gridlines between the categories show.
    pub gridlines: bool,
    /// Whether tick marks show.
    pub ticks: bool,
    /// Whether the axis line shows.
    pub line: bool,
    /// The title; none when it does not show.
    pub title: Option<String>,
    /// The angle the labels are written at, counterclockwise in degrees
    /// from -90 to 90, as Label Angle of the Axis tab (B-087). New in W5:
    /// files written before take 0.
    #[serde(default)]
    pub label_angle: i16,
    /// The look of the gridlines.
    #[serde(default = "grid")]
    pub grid: ChartLine,
    /// Where the tick marks are.
    #[serde(default)]
    pub tick_place: TickPlace,
    /// The look of the radial lines of a radar chart, which show with the
    /// line of the axis.
    #[serde(default = "radial")]
    pub radial: ChartLine,
    /// Whether only the labels that have room show, every so many
    /// categories, in the place of `every`. A chart of an older file has
    /// this off.
    #[serde(default)]
    pub fit: bool,
    /// Whether the name of its series is at the foot of each bar.
    #[serde(default)]
    pub series_names: bool,
}

impl Default for CategoryAxis {
    fn default() -> Self {
        Self {
            labels: true,
            every: 1,
            last: false,
            gridlines: false,
            ticks: true,
            line: true,
            title: None,
            label_angle: 0,
            grid: ChartLine::GRID,
            tick_place: TickPlace::Outside,
            radial: ChartLine::RADIAL,
            fit: true,
            series_names: false,
        }
    }
}

/// How a 3D chart is lit (GRF-20).
#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize,
)]
pub enum Lighting {
    /// Light from above: the top lighter and the side darker. An older file
    /// has the names that the first lights had.
    #[default]
    #[serde(rename = "Soft")]
    Default,
    /// The same, half as strong.
    SoftLight,
    /// Light that fills the shades: the top lighter, and the side hardly
    /// darker.
    SoftFill,
    /// Light from the front, the same on every face.
    #[serde(rename = "Flat")]
    Center,
    /// Light from the right.
    CenterRight,
    /// Strong light from the left.
    #[serde(rename = "Strong")]
    CenterLeft,
    /// Light from above on faces that shine.
    Glossy,
}

/// The scene of a 3D chart (GRF-20).
#[derive(Clone, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct Scene {
    /// The angle the chart is seen from, left to right, in degrees from
    /// -45 to 45.
    pub yaw: i8,
    /// The angle the chart is seen from, from above, in degrees from 0 to
    /// 45.
    pub pitch: i8,
    /// How deep the bars are, in percent of their width.
    pub depth: u16,
    /// The light.
    pub lighting: Lighting,
    /// Whether the edges of a pie are beveled.
    pub bevel: bool,
    /// The shape of the columns and bars, as Bar Shape of the 3D Scene of
    /// Pages 15.4 (B-086). New in W5: files written before take boxes.
    #[serde(default)]
    pub bar_shape: BarShape,
}

/// The shape of the columns and bars of a 3D chart (B-086).
#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize,
)]
pub enum BarShape {
    /// A box, with its front, top and side.
    #[default]
    Rectangle,
    /// A cylinder, round along its length.
    Cylinder,
}

impl Default for Scene {
    fn default() -> Self {
        Self {
            yaw: 20,
            pitch: 15,
            depth: 100,
            lighting: Lighting::Default,
            bevel: false,
            bar_shape: BarShape::Rectangle,
        }
    }
}

/// The options of a pie (GRF-15).
#[derive(Clone, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct PieOptions {
    /// How far the first slice is turned, clockwise from the top, in
    /// degrees.
    pub rotation: u16,
    /// How far the labels sit from the center, in percent of the radius.
    pub label_distance: u16,
    /// Whether the labels of all the slices have their names.
    pub series_names: bool,
    /// Whether the value labels of all the slices show percentages of the whole.
    pub percentages: bool,
    /// Whether the shadow falls from the whole pie rather than from each
    /// slice.
    pub group_shadow: bool,
    /// The lines from the slices to labels outside them, if any.
    #[serde(default)]
    pub leader: Option<LeaderLines>,
    /// Whether the title is in the hole of a donut rather than over it.
    #[serde(default)]
    pub title_in_middle: bool,
}

/// The lines from the slices of a pie to their labels (T128).
#[derive(Clone, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct LeaderLines {
    /// Whether the labels are in a column on each side, at the end of a line
    /// with an elbow, rather than around the pie at the end of a straight
    /// one.
    pub angled: bool,
    /// Their kind, color and width.
    pub line: Border,
    /// What each ends in, at the slice and at the label.
    pub ends: (LineEnd, LineEnd),
}

impl Default for LeaderLines {
    fn default() -> Self {
        Self {
            angled: false,
            line: Border::solid(500, Rgba::rgb(0x77, 0x76, 0x7b)),
            ends: (LineEnd::None, LineEnd::None),
        }
    }
}

/// What a series of a radar chart draws (T130).
#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize,
)]
pub enum RadarStyle {
    /// The area inside its points.
    Area,
    /// The line through them.
    Line,
    /// Both.
    #[default]
    AreaAndLine,
}

fn series_gap() -> u16 {
    50
}

/// The place and the look of the legend of a chart (T121).
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct LegendLook {
    /// Its left, its top and its width, as shares of the width, the height
    /// and the width of the chart; none for over the plot, which then has less
    /// room.
    #[serde(default)]
    pub place: Option<[Num; 3]>,
    /// What fills it.
    pub fill: Option<CellFill>,
    /// The line around it.
    pub stroke: Option<Border>,
    /// The shadow it casts.
    pub shadow: Option<Shadow>,
}

impl LegendLook {
    /// Its left, its top and its width in a chart of a size. Its width and
    /// the first line of its names stay inside, whatever a file says.
    pub fn placed(&self, width: f64, height: f64) -> Option<[f64; 3]> {
        let [left, top, wide] = self.place?.map(|share| share.0.clamp(0.0, 1.0));
        // The height of a line of small letters.
        let lowest = (height - 10.0).max(0.0);
        let top = (top * height).min(lowest);
        Some([left.min(1.0 - wide) * width, top, wide * width])
    }
}

/// The options of a radar chart (T130), beside
/// [`Chart::radar_circular`].
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct RadarOptions {
    /// What each series draws.
    pub style: RadarStyle,
    /// How far the first category is turned, clockwise from the top, in
    /// degrees.
    pub rotation: u16,
    /// Whether the radial lines go on past the edge of the grid.
    pub extend: bool,
    /// How far the names of the categories are from the edge, in percent of
    /// the radius.
    pub label_distance: u16,
}

impl Default for PieOptions {
    fn default() -> Self {
        Self {
            rotation: 0,
            label_distance: 70,
            series_names: false,
            percentages: true,
            group_shadow: true,
            leader: None,
            title_in_middle: false,
        }
    }
}

/// The options of a bubble chart (W141).
#[derive(Clone, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct BubbleOptions {
    /// How big the biggest bubble is, in percent of a sixth of the
    /// shorter side of the plot.
    pub scale: u16,
    /// Whether the size value sets the diameter of a bubble rather than
    /// its area.
    pub by_diameter: bool,
    /// Whether bubbles of negative sizes show, as rings.
    pub negative: bool,
}

impl Default for BubbleOptions {
    fn default() -> Self {
        Self {
            scale: 100,
            by_diameter: false,
            negative: false,
        }
    }
}

/// The text of a chart (GRF-08).
#[derive(Clone, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct ChartText {
    /// The font family.
    pub font: String,
    /// The size, in thousandths of a point.
    pub size: u32,
    /// The color.
    pub color: Rgba,
    /// Bold.
    pub bold: bool,
    /// Italic.
    pub italic: bool,
    /// The weight of its face, when that is not the regular or the bold one.
    #[serde(default)]
    pub weight: Option<u16>,
    /// Whether a line goes under it.
    #[serde(default)]
    pub underline: bool,
    /// Whether a line goes through it.
    #[serde(default)]
    pub strikethrough: bool,
    /// What fills the frame of each of its lines (T121).
    #[serde(default)]
    pub background: Option<CellFill>,
    /// The shadow it casts.
    #[serde(default)]
    pub shadow: Option<Shadow>,
}

impl ChartText {
    /// The weight of its face.
    pub fn face(&self) -> u16 {
        let usual = if self.bold { 700 } else { 400 };
        self.weight.unwrap_or(usual)
    }

    /// Takes a face of a weight.
    pub fn set_face(&mut self, weight: u16) {
        self.bold = weight >= 600;
        self.weight = Some(weight).filter(|weight| ![400, 700].contains(weight));
    }
}

impl Default for ChartText {
    fn default() -> Self {
        Self {
            font: "Helvetica Neue".to_owned(),
            size: 10_000,
            color: Rgba::rgb(0x24, 0x1f, 0x31),
            bold: false,
            italic: false,
            weight: None,
            underline: false,
            strikethrough: false,
            background: None,
            shadow: None,
        }
    }
}

/// Where the data of a chart pasted from Desk Tables comes from: the
/// document and the tables, kept with the data as they were last read, so
/// the chart opens without them (GRF-06, IOP-02, IOP-21).
#[derive(Clone, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct DataLink {
    /// The path or URI of the spreadsheet.
    pub source: String,
    /// The ranges it reads, as Sheet 1::Table 1::A1:D3.
    pub ranges: Vec<String>,
}

/// A chart (GRF-01 to GRF-20).
#[derive(Clone, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct Chart {
    /// What it draws.
    pub kind: ChartKind,
    /// Whether it is drawn in 3D.
    pub three_d: bool,
    /// The data; for a chart of the cells of a spreadsheet, what they showed
    /// when the document last read them.
    pub data: ChartData,
    /// The cells that it shows, in a spreadsheet (T117).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cells: Option<ChartCells>,
    /// Whether each row of the data is a series, rather than each column
    /// (GRF-02).
    pub series_in_rows: bool,
    /// The title; none when it does not show (GRF-07).
    pub title: Option<String>,
    /// Where the title stands over the chart; in the middle at first (T121).
    #[serde(default)]
    pub title_align: HAlign,
    /// Whether the legend shows (GRF-07).
    pub legend: bool,
    /// The look of each series, in order; series past the end take the
    /// look of a new chart.
    pub series: Vec<SeriesStyle>,
    /// The value axis, the vertical one of columns (Y1).
    pub value_axis: ValueAxis,
    /// The second value axis of a 2-axis chart, on the right (Y2).
    pub value_axis2: ValueAxis,
    /// For a scatter chart: the axis of the x values.
    pub x_axis: ValueAxis,
    /// The category axis.
    pub category_axis: CategoryAxis,
    /// The room between bars of a set, in percent of their width
    /// (GRF-16).
    pub bar_gap: u16,
    /// The room between sets of bars, in percent of the width of a bar.
    pub set_gap: u16,
    /// The options of a pie.
    pub pie: PieOptions,
    /// The scene of a 3D chart.
    pub scene: Scene,
    /// The text.
    pub text: ChartText,
    /// The spreadsheet that the data comes from, when it was pasted from
    /// Desk Tables and stays linked to it (GRF-06).
    pub link: Option<DataLink>,
    /// The size of the hole of a donut, in percent of its radius (W145).
    /// The fields from here are new in W4; files written before them
    /// take their defaults.
    #[serde(default = "default_inner_radius")]
    pub inner_radius: u8,
    /// How round the ends of bars and columns are, in percent of their
    /// width, up to 50 for a half circle (W145).
    #[serde(default)]
    pub corner_radius: u8,
    /// Whether only the outer end of a stack of bars is rounded, rather
    /// than the end of each bar (W145).
    #[serde(default)]
    pub outside_corners_only: bool,
    /// For a scatter or a bubble chart: whether the first series holds
    /// the x values of all the others, rather than each series having its
    /// own (W142).
    #[serde(default)]
    pub share_x: bool,
    /// The options of a bubble chart.
    #[serde(default)]
    pub bubble: BubbleOptions,
    /// Whether the grid of a radar chart is of circles rather than of
    /// polygons (W141).
    #[serde(default)]
    pub radar_circular: bool,
    /// How far one series of a line or an area chart in 3D is from the next,
    /// in percent of how deep each is.
    #[serde(default = "series_gap")]
    pub series_gap: u16,
    /// The place and the look of the legend.
    #[serde(default)]
    pub legend_look: LegendLook,
    /// The other options of a radar chart.
    #[serde(default)]
    pub radar: RadarOptions,
    /// For a column, bar, scatter or bubble chart in 2D: the interactive
    /// chart, which shows one data set at a time (W141). None for a chart
    /// that shows them all.
    #[serde(default)]
    pub interactive: Option<Interactive>,
    /// The text of the title, the legend and the axes, each formatted
    /// apart from the rest of the chart (B-013).
    #[serde(default)]
    pub part_text: PartText,
    /// Whether the lines of the axes of a scatter or a bubble chart show
    /// as their Axis Line says (W143). A chart written before drew both
    /// lines whatever they said, and [`Chart::upgrade`] keeps it so.
    #[serde(default)]
    pub own_axis_lines: bool,
    /// What fills the plot behind the series, if anything (T131).
    #[serde(default)]
    pub background: Option<CellFill>,
    /// The line around the plot, if there is one (T131).
    #[serde(default)]
    pub border: Option<Border>,
    /// Whether the bars or the areas cast one shadow together, rather than
    /// each its own; [`PieOptions::group_shadow`] says it of a pie.
    #[serde(default)]
    pub group_shadow: bool,
    /// The sums above the stacks of a stacked chart, if they show.
    #[serde(default)]
    pub summary: Option<SummaryLabels>,
}

/// A part of a chart whose text can be formatted apart from the rest
/// (GRF-08, B-013).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ChartPart {
    /// The whole chart, and any text of no part of its own.
    Chart,
    /// The title.
    Title,
    /// The legend.
    Legend,
    /// The labels of an axis.
    Axis(AxisId),
    /// The name of an axis.
    AxisName(AxisId),
    /// The name and the value of a reference line of an axis, by its place
    /// among them.
    Reference(AxisId, usize),
    /// The value labels and the trendline of a series.
    Series(usize),
    /// The sums above the stacks.
    Summary,
}

/// A title that a person writes in a chart.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum ChartTitle {
    /// That of the chart.
    Chart,
    /// That of the category axis, or of the x axis of a scatter chart.
    CategoryAxis,
    /// That of the value axis.
    ValueAxis,
    /// That of the second value axis of a 2-axis chart.
    SecondAxis,
}

impl ChartTitle {
    /// All of them, in the order that a search goes through them.
    pub const ALL: [Self; 4] = [
        Self::Chart,
        Self::CategoryAxis,
        Self::ValueAxis,
        Self::SecondAxis,
    ];
}

/// The text of the parts of a chart formatted apart from the rest
/// (B-013); none for a part in the text of the chart.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct PartText {
    /// The title.
    pub title: Option<ChartText>,
    /// The legend.
    pub legend: Option<ChartText>,
    /// The labels of the value axis.
    pub value_axis: Option<ChartText>,
    /// The labels of the category axis, or of the x axis of a chart of
    /// points.
    pub category_axis: Option<ChartText>,
    /// The other texts of the axes. With none, as in a chart of an older file,
    /// they are in the text of the labels.
    #[serde(default)]
    pub axes: Option<AxisTexts>,
}

/// The texts of the axes of a chart but for their labels (T121); none for one
/// in the text of the chart.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct AxisTexts {
    /// The labels of the second value axis.
    pub second_axis: Option<ChartText>,
    /// The name of the value axis.
    pub value_name: Option<ChartText>,
    /// The name of the second value axis.
    pub second_name: Option<ChartText>,
    /// The name of the category axis, or of the x axis of a chart of points.
    pub category_name: Option<ChartText>,
}

impl PartText {
    /// The text of the labels or of the name of an axis.
    fn axis(&self, axis: AxisId, name: bool) -> Option<&ChartText> {
        let first = matches!(axis, AxisId::Value | AxisId::Second);
        let own = match (&self.axes, name, axis) {
            (Some(axes), false, AxisId::Second) => &axes.second_axis,
            (Some(axes), true, AxisId::Value) => &axes.value_name,
            (Some(axes), true, AxisId::Second) => &axes.second_name,
            (Some(axes), true, _) => &axes.category_name,
            _ if first => &self.value_axis,
            _ => &self.category_axis,
        };
        own.as_ref()
    }
}

/// How an interactive chart steps through its data sets (W141), as
/// Interactive Chart in the Chart tab of Pages 15.4 sets it.
#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize,
)]
pub struct Interactive {
    /// Whether a slider shows between the buttons, rather than the
    /// buttons alone.
    pub buttons_only: bool,
    /// Where the name of the data set shows.
    pub name: DataSetName,
    /// The data set shown, from 0; past the last, the last.
    pub shown: u32,
}

/// Where an interactive chart shows the name of its data set (W141).
#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize,
)]
pub enum DataSetName {
    /// Under the slider.
    #[default]
    Below,
    /// Over the slider.
    Above,
    /// Nowhere.
    None,
}

/// The hole of a new donut, as Pages draws it.
fn default_inner_radius() -> u8 {
    50
}

/// How a scatter or a bubble chart reads its series (W141, W142): each
/// plotted series takes the values of some series of the data, by their
/// index.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PointSeries {
    /// The series of the x values.
    pub x: usize,
    /// The series of the y values, whose name and look it takes.
    pub y: usize,
    /// For a bubble chart, the series of the sizes.
    pub size: Option<usize>,
}

impl Chart {
    /// Brings a chart read from a file written before W4 step 13 up to
    /// date: a scatter or a bubble chart drew the lines of both of its
    /// axes, so they are turned on.
    pub fn upgrade(&mut self) {
        if !self.own_axis_lines {
            if self.kind.has_x_values() {
                self.x_axis.line = true;
                self.value_axis.line = true;
            }
            self.own_axis_lines = true;
        }
    }

    /// A new chart of a kind, with the data of iWork (GRF-03).
    pub fn new(kind: ChartKind) -> Self {
        let mut data = ChartData::sample();
        // A bubble takes a third series for the sizes of the first two.
        if kind == ChartKind::Bubble {
            data.rows.push("Region 3".into());
            data.values
                .push([30.0, 12.0, 45.0, 20.0].map(|v| Some(Num(v))).to_vec());
        }
        let n = data.rows.len();
        Self {
            kind,
            three_d: false,
            data,
            cells: None,
            series_in_rows: true,
            title: None,
            legend: true,
            series: (0..n).map(SeriesStyle::nth).collect(),
            value_axis: ValueAxis::default(),
            value_axis2: ValueAxis {
                gridlines: false,
                ..ValueAxis::default()
            },
            // Pages 15.4 draws the line of the x axis of a scatter chart
            // and not that of its y axis.
            x_axis: ValueAxis {
                gridlines: false,
                line: true,
                ..ValueAxis::default()
            },
            category_axis: CategoryAxis::default(),
            bar_gap: 8,
            set_gap: 75,
            pie: PieOptions::default(),
            scene: Scene::default(),
            text: ChartText::default(),
            link: None,
            inner_radius: default_inner_radius(),
            corner_radius: 0,
            outside_corners_only: false,
            share_x: false,
            own_axis_lines: true,
            background: None,
            border: None,
            group_shadow: false,
            summary: None,
            bubble: BubbleOptions::default(),
            radar_circular: false,
            series_gap: series_gap(),
            legend_look: LegendLook::default(),
            title_align: HAlign::default(),
            radar: RadarOptions::default(),
            interactive: None,
            part_text: PartText::default(),
        }
    }

    /// Whether its series can cast one shadow together (B-123): bars, areas
    /// and the slices of a pie, in 2D.
    pub fn can_cast_one_shadow(&self) -> bool {
        let areas = matches!(self.kind, ChartKind::Area | ChartKind::StackedArea);
        !self.three_d && (areas || self.kind.is_round() || self.kind.has_bars())
    }

    /// Whether its series cast one shadow together.
    pub fn casts_one_shadow(&self) -> bool {
        let together = if self.kind.is_round() {
            self.pie.group_shadow
        } else {
            self.group_shadow
        };
        together && self.can_cast_one_shadow()
    }

    /// The outline of a bar, an area, a slice or a bubble of a series. Slices
    /// and bubbles have a white one until they get their own.
    pub fn outline(&self, style: &SeriesStyle) -> Option<Border> {
        let apart = self.kind.is_round() || self.kind == ChartKind::Bubble;
        let own = style.stroke.map(|(width, color)| Border {
            width,
            color,
            style: style.stroke_style,
        });
        own.or(apart.then_some(Border::solid(750, Rgba::WHITE)))
            .filter(|line| line.width > 0)
    }

    /// Gives a series an outline, or takes away the one it has.
    pub fn set_outline(&mut self, s: usize, line: Option<Border>) {
        let style = &mut self.styles_mut()[s];
        style.stroke = Some(line.map_or((0, Rgba::BLACK), |line| (line.width, line.color)));
        style.stroke_style = line.map_or(LineStyle::Solid, |line| line.style);
    }

    /// The line that joins the points of a series of lines, of a radar or of a
    /// scatter chart. That of a radar has a color apart from its area once it
    /// changes.
    pub fn line(&self, style: &SeriesStyle) -> Option<Border> {
        match self.kind {
            ChartKind::Scatter => style.connect.then(|| style.joining()),
            _ if style.no_line => None,
            ChartKind::Radar => self.outline(style).or(Some(style.joining())),
            _ => Some(style.joining()),
        }
    }

    /// Changes the line that joins the points of a series, or hides it.
    pub fn set_line(&mut self, s: usize, line: Option<Border>) {
        let scatter = self.kind == ChartKind::Scatter;
        let radar = self.kind == ChartKind::Radar;
        let style = &mut self.styles_mut()[s];
        if scatter {
            style.connect = line.is_some();
        } else {
            style.no_line = line.is_none();
        }
        let Some(line) = line else { return };
        if radar {
            self.set_outline(s, Some(line));
            return;
        }
        if line.color != style.color() {
            style.fill = SeriesFill::Color(line.color);
        }
        (style.line_width, style.line_style) = (line.width, line.style);
    }

    /// Whether a series goes by the second value axis of a 2-axis chart.
    pub fn on_second_axis(&self, s: usize) -> bool {
        self.kind == ChartKind::TwoAxis && self.style(s).second_axis.unwrap_or(s % 2 == 1)
    }

    /// The pictures that fill its background, its series, its legend and the
    /// frames of its texts, in order. The chart of a file does not have them,
    /// for each is a part of the file of its own.
    pub fn pictures(&self) -> impl Iterator<Item = &Picture> {
        let series = self.series.iter();
        let series =
            series.flat_map(|style| std::iter::once(&style.fill).chain(&style.symbol_fill));
        let series = series.filter_map(|fill| match fill {
            SeriesFill::Fill(fill) => Some(fill),
            _ => None,
        });
        let legend = self.legend_look.fill.iter();
        let texts = std::iter::once(&self.text).chain(self.own_texts());
        let behind = texts.filter_map(|text| text.background.as_ref());
        let fills = self.background.iter().chain(series).chain(legend);
        let fills = fills.chain(behind);
        fills.filter_map(|fill| match fill {
            CellFill::Image { picture, .. } => Some(picture),
            _ => None,
        })
    }

    /// Gives the chart of a file its pictures, each by its place in
    /// [`Self::pictures`]. A fill whose picture cannot be read goes away.
    pub fn read_pictures(&mut self, mut read: impl FnMut(usize) -> Option<Picture>) {
        let mut at = 0;
        let mut keeps = |fill: &mut CellFill| {
            let CellFill::Image { picture, .. } = fill else {
                return true;
            };
            at += 1;
            read(at - 1).map(|read| *picture = read).is_some()
        };
        if self.background.as_mut().is_some_and(|fill| !keeps(fill)) {
            self.background = None;
        }
        for (i, style) in self.series.iter_mut().enumerate() {
            if let SeriesFill::Fill(fill) = &mut style.fill
                && !keeps(fill)
            {
                style.fill = Collection::Default.fill(i);
            }
            if let Some(SeriesFill::Fill(fill)) = &mut style.symbol_fill
                && !keeps(fill)
            {
                style.symbol_fill = None;
            }
        }
        let legend = &mut self.legend_look.fill;
        if legend.as_mut().is_some_and(|fill| !keeps(fill)) {
            *legend = None;
        }
        let mut read = |text: &mut ChartText| {
            if text.background.as_mut().is_some_and(|fill| !keeps(fill)) {
                text.background = None;
            }
        };
        read(&mut self.text);
        self.own_text_places().flatten().for_each(read);
    }

    /// The error bars that a part of the chart is.
    pub fn error_bars(&self, part: Element) -> Option<ErrorBars> {
        let Element::ErrorBars(s, along_x) = part else {
            return None;
        };
        let style = self.style(s);
        if along_x {
            style.x_errors
        } else {
            style.errors
        }
    }

    fn error_bars_mut(&mut self, s: usize, along_x: bool) -> Option<&mut Option<ErrorBars>> {
        let style = self.styles_mut().get_mut(s)?;
        Some(match along_x {
            true => &mut style.x_errors,
            false => &mut style.errors,
        })
    }

    /// The line of the error bars, of the trendline or of the reference line
    /// that a part of the chart is.
    pub fn line_of(&self, part: Element) -> Option<ChartLine> {
        match part {
            Element::ErrorBars(..) => Some(self.error_bars(part)?.line),
            Element::Trendline(s) => {
                let style = self.style(s);
                Some(style.trend.as_ref()?.line(style.color()))
            }
            Element::Reference(axis, i) => Some(self.values_on(axis)?.reference_lines.get(i)?.line),
            Element::Series(_) | Element::Legend | Element::Text(_) => None,
        }
    }

    /// Changes the line of the error bars, of the trendline or of the
    /// reference line that a part of the chart is.
    pub fn change_line_of(&mut self, part: Element, change: impl FnOnce(&mut ChartLine)) {
        let Some(old) = self.line_of(part) else {
            return;
        };
        let mut new = old;
        change(&mut new);
        match part {
            Element::ErrorBars(s, along_x) => {
                if let Some(Some(errors)) = self.error_bars_mut(s, along_x) {
                    errors.line = new;
                }
            }
            Element::Trendline(s) => {
                let style = self.styles_mut().get_mut(s);
                if let Some(trend) = style.and_then(|style| style.trend.as_mut()) {
                    (trend.width, trend.style) = (new.line.width, new.line.style);
                    trend.shadow = new.shadow;
                    // It goes on with the color of its series until it gets one.
                    if new.line.color != old.line.color {
                        trend.color = Some(new.line.color);
                    }
                }
            }
            Element::Reference(axis, i) => {
                let lines = self.values_on_mut(axis);
                if let Some(line) = lines.and_then(|axis| axis.reference_lines.get_mut(i)) {
                    line.line = new;
                }
            }
            Element::Series(_) | Element::Legend | Element::Text(_) => {}
        }
    }

    /// Changes what the error bars that are a part of the chart end in.
    pub fn set_error_ends(&mut self, part: Element, ends: LineEnd) {
        if let Element::ErrorBars(s, along_x) = part
            && let Some(Some(errors)) = self.error_bars_mut(s, along_x)
        {
            errors.ends = ends;
        }
    }

    /// Takes away the error bars, the trendline or the reference line that is a
    /// part of the chart.
    pub fn remove_line(&mut self, part: Element) {
        match part {
            Element::ErrorBars(s, along_x) => {
                if let Some(errors) = self.error_bars_mut(s, along_x) {
                    *errors = None;
                }
            }
            Element::Trendline(s) => {
                if let Some(style) = self.styles_mut().get_mut(s) {
                    style.trend = None;
                }
            }
            Element::Reference(axis, i) => {
                let lines = self.values_on_mut(axis);
                let lines = lines.map(|axis| &mut axis.reference_lines);
                if let Some(lines) = lines.filter(|lines| i < lines.len()) {
                    lines.remove(i);
                }
            }
            Element::Series(_) | Element::Legend | Element::Text(_) => {}
        }
    }

    /// The text of a part: its own, or that of the chart (B-013).
    pub fn text_of(&self, part: ChartPart) -> &ChartText {
        let own = match part {
            ChartPart::Chart => None,
            ChartPart::Title => self.part_text.title.as_ref(),
            ChartPart::Legend => self.part_text.legend.as_ref(),
            ChartPart::Axis(axis) => self.part_text.axis(axis, false),
            ChartPart::AxisName(axis) => self.part_text.axis(axis, true),
            ChartPart::Reference(axis, i) => {
                let lines = self.values_on(axis).map(|axis| &axis.reference_lines);
                let own = lines.and_then(|lines| lines.get(i)?.text.as_ref());
                // Those of an older file are in the text of the labels.
                let old = self.part_text.axes.is_none();
                own.or_else(|| self.part_text.axis(axis, false).filter(|_| old))
            }
            ChartPart::Series(s) => self.series.get(s).and_then(|st| st.labels.text.as_ref()),
            ChartPart::Summary => self.summary.as_ref().and_then(|sums| sums.text.as_ref()),
        };
        own.unwrap_or(&self.text)
    }

    /// The text of a part, formatted apart from the rest of the chart, to
    /// change it; the whole chart's for [`ChartPart::Chart`]. A part that
    /// had none of its own takes a copy of that of the chart.
    pub fn text_of_mut(&mut self, part: ChartPart) -> &mut ChartText {
        let mut base = match part {
            ChartPart::Reference(..) => self.text_of(part).clone(),
            _ => self.text.clone(),
        };
        // The title stays as bold as it shows.
        base.bold |= part == ChartPart::Title && base.weight.is_none();
        let own = match part {
            ChartPart::Chart => return &mut self.text,
            ChartPart::Title => &mut self.part_text.title,
            ChartPart::Legend => &mut self.part_text.legend,
            ChartPart::Axis(axis) => self.axis_text_mut(axis, false),
            ChartPart::AxisName(axis) => self.axis_text_mut(axis, true),
            ChartPart::Reference(axis, i) => {
                let lines = self
                    .values_on(axis)
                    .map_or(0, |axis| axis.reference_lines.len());
                match axis {
                    _ if i >= lines => self.axis_text_mut(axis, false),
                    AxisId::Second => &mut self.value_axis2.reference_lines[i].text,
                    AxisId::X => &mut self.x_axis.reference_lines[i].text,
                    _ => &mut self.value_axis.reference_lines[i].text,
                }
            }
            ChartPart::Series(s) => {
                while self.series.len() <= s {
                    let next = SeriesStyle::nth(self.series.len());
                    self.series.push(next);
                }
                &mut self.series[s].labels.text
            }
            ChartPart::Summary => &mut self.summary.get_or_insert_default().text,
        };
        own.get_or_insert(base)
    }

    /// The text of the labels or of the name of an axis, to change it alone.
    fn axis_text_mut(&mut self, axis: AxisId, name: bool) -> &mut Option<ChartText> {
        if self.part_text.axes.is_none() {
            // What was in the text of the labels keeps it.
            for axis in [AxisId::Value, AxisId::Second, AxisId::X] {
                let text = self.part_text.axis(axis, false).cloned();
                let lines = self.values_on_mut(axis).into_iter();
                for line in lines.flat_map(|axis| &mut axis.reference_lines) {
                    line.text = line.text.take().or_else(|| text.clone());
                }
            }
        }
        let parts = &mut self.part_text;
        let axes = parts.axes.get_or_insert_with(|| AxisTexts {
            second_axis: parts.value_axis.clone(),
            value_name: parts.value_axis.clone(),
            second_name: parts.value_axis.clone(),
            category_name: parts.category_axis.clone(),
        });
        match (name, axis) {
            (false, AxisId::Value) => &mut parts.value_axis,
            (false, AxisId::Second) => &mut axes.second_axis,
            (false, AxisId::X | AxisId::Category) => &mut parts.category_axis,
            (true, AxisId::Value) => &mut axes.value_name,
            (true, AxisId::Second) => &mut axes.second_name,
            (true, AxisId::X | AxisId::Category) => &mut axes.category_name,
        }
    }

    /// Whether a part has text of its own (B-013).
    pub fn has_own_text(&self, part: ChartPart) -> bool {
        !matches!(part, ChartPart::Chart) && !std::ptr::eq(self.text_of(part), &self.text)
    }

    /// Changes the text of a part (B-013). Of the whole chart, the change
    /// goes to every part, as formatting the whole chart in Pages formats
    /// every title and label at once (GRF-08).
    pub fn change_text(&mut self, part: ChartPart, change: impl Fn(&mut ChartText)) {
        change(self.text_of_mut(part));
        if part == ChartPart::Chart {
            self.own_text_places().flatten().for_each(change);
        }
    }

    /// The texts of the parts that have one of their own.
    fn own_texts(&self) -> impl Iterator<Item = &ChartText> {
        let parts = &self.part_text;
        let own = [
            &parts.title,
            &parts.legend,
            &parts.value_axis,
            &parts.category_axis,
        ];
        let axes = parts.axes.iter().flat_map(|axes| {
            [
                &axes.second_axis,
                &axes.value_name,
                &axes.second_name,
                &axes.category_name,
            ]
        });
        let values = [&self.value_axis, &self.value_axis2, &self.x_axis];
        let lines = values.into_iter().flat_map(|axis| &axis.reference_lines);
        let lines = lines.map(|line| &line.text);
        let sums = self.summary.iter().map(|sums| &sums.text);
        let labels = self.series.iter().map(|style| &style.labels.text);
        let own = own.into_iter().chain(axes).chain(lines);
        own.chain(sums).chain(labels).flatten()
    }

    /// Where the texts of the parts are, in the order of [`Self::own_texts`].
    fn own_text_places(&mut self) -> impl Iterator<Item = &mut Option<ChartText>> {
        let parts = &mut self.part_text;
        let own = [
            &mut parts.title,
            &mut parts.legend,
            &mut parts.value_axis,
            &mut parts.category_axis,
        ];
        let axes = parts.axes.iter_mut().flat_map(|axes| {
            [
                &mut axes.second_axis,
                &mut axes.value_name,
                &mut axes.second_name,
                &mut axes.category_name,
            ]
        });
        let values = [
            &mut self.value_axis,
            &mut self.value_axis2,
            &mut self.x_axis,
        ];
        let lines = values
            .into_iter()
            .flat_map(|axis| &mut axis.reference_lines);
        let lines = lines.map(|line| &mut line.text);
        let sums = self.summary.iter_mut().map(|sums| &mut sums.text);
        let labels = self.series.iter_mut().map(|style| &mut style.labels.text);
        let own = own.into_iter().chain(axes).chain(lines);
        own.chain(sums).chain(labels)
    }

    /// Sets the size of the text of a part, in thousandths of a point
    /// (B-013). Of the whole chart, the parts with text of their own grow
    /// or shrink as much, and keep how much bigger or smaller they are.
    pub fn set_text_size(&mut self, part: ChartPart, size: u32) {
        let size = size.max(1);
        if part != ChartPart::Chart {
            self.text_of_mut(part).size = size;
            return;
        }
        let old = f64::from(self.text.size.max(1));
        let ratio = f64::from(size) / old;
        self.text.size = size;
        for t in self.own_text_places().flatten() {
            t.size = (f64::from(t.size) * ratio).round().clamp(1.0, 4_000_000.0) as u32;
        }
    }

    /// A title that the chart shows; none for one that is off, or that its
    /// kind does not draw.
    pub fn title_of(&self, title: ChartTitle) -> Option<&str> {
        let axes = !self.kind.is_round() && self.kind != ChartKind::Radar;
        let own = match title {
            ChartTitle::Chart => &self.title,
            _ if !axes => return None,
            ChartTitle::CategoryAxis if self.kind.has_x_values() => &self.x_axis.title,
            ChartTitle::CategoryAxis => &self.category_axis.title,
            ChartTitle::ValueAxis => &self.value_axis.title,
            ChartTitle::SecondAxis if self.kind != ChartKind::TwoAxis => return None,
            ChartTitle::SecondAxis => &self.value_axis2.title,
        };
        own.as_deref()
    }

    /// Writes a title; an empty one is off.
    pub fn set_title(&mut self, title: ChartTitle, text: &str) {
        let own = match title {
            ChartTitle::Chart => &mut self.title,
            ChartTitle::CategoryAxis if self.kind.has_x_values() => &mut self.x_axis.title,
            ChartTitle::CategoryAxis => &mut self.category_axis.title,
            ChartTitle::ValueAxis => &mut self.value_axis.title,
            ChartTitle::SecondAxis => &mut self.value_axis2.title,
        };
        *own = (!text.is_empty()).then(|| text.to_owned());
    }

    /// The weight of the face of the title: bold by default, as Pages draws
    /// it; with text of its own, as that text says (B-013).
    pub fn title_face(&self) -> u16 {
        let own = self.part_text.title.as_ref();
        own.map_or(self.text.weight.unwrap_or(700), ChartText::face)
    }

    /// Whether any part has text of its own (B-013).
    pub fn has_part_text(&self) -> bool {
        self.own_texts().next().is_some()
    }

    /// Gives every part the text of the chart again, as a chart style
    /// does (B-013).
    pub fn clear_part_text(&mut self) {
        self.own_text_places().for_each(|own| *own = None);
        self.part_text = PartText::default();
    }

    /// Gives a part the text of the chart again (B-013).
    pub fn clear_text(&mut self, part: ChartPart) {
        match part {
            ChartPart::Chart => {}
            ChartPart::Title => self.part_text.title = None,
            ChartPart::Legend => self.part_text.legend = None,
            ChartPart::Axis(axis) => *self.axis_text_mut(axis, false) = None,
            ChartPart::AxisName(axis) => *self.axis_text_mut(axis, true) = None,
            ChartPart::Reference(axis, i) => {
                // So that it is not in the text of the labels either.
                self.axis_text_mut(axis, false);
                let lines = self.values_on_mut(axis);
                let lines = lines.map(|axis| &mut axis.reference_lines);
                if let Some(line) = lines.and_then(|lines| lines.get_mut(i)) {
                    line.text = None;
                }
            }
            ChartPart::Summary => {
                if let Some(sums) = &mut self.summary {
                    sums.text = None;
                }
            }
            ChartPart::Series(s) => {
                if let Some(style) = self.series.get_mut(s) {
                    style.labels.text = None;
                }
            }
        }
    }

    /// The data set an interactive chart shows (W141); none for a chart
    /// that is not interactive, of a kind that cannot be, or in 3D, which
    /// shows them all.
    pub fn shown_data_set(&self) -> Option<usize> {
        let interactive = self.interactive?;
        if !self.kind.can_be_interactive() || self.three_d {
            return None;
        }
        let last = self.category_count().checked_sub(1)?;
        Some((interactive.shown as usize).min(last))
    }

    /// The chart of one data set: its data with that category alone
    /// (W141).
    pub fn data_set(&self, c: usize) -> Self {
        let mut one = self.clone();
        one.interactive = None;
        one.link = None;
        let data = &mut one.data;
        if self.series_in_rows {
            data.cols = data.cols.get(c).cloned().into_iter().collect();
            for row in &mut data.values {
                *row = row.get(c).copied().into_iter().collect();
            }
        } else {
            data.rows = data.rows.get(c).cloned().into_iter().collect();
            data.values = data.values.get(c).cloned().into_iter().collect();
        }
        one
    }

    /// The series that a scatter or a bubble chart plots, from the series
    /// of the data (W141, W142). Without shared x values, a scatter takes
    /// them by pairs (x, y) and a bubble by threes (x, y, size); with
    /// them, the first series is the x of all, and the rest go alone or
    /// by pairs (y, size). A last group without all its series is left
    /// out. Other kinds plot none.
    pub fn point_series(&self) -> Vec<PointSeries> {
        let n = self.series_count();
        let bubble = self.kind == ChartKind::Bubble;
        if !self.kind.has_x_values() {
            return Vec::new();
        }
        let group = if bubble { 2 } else { 1 };
        if self.share_x {
            (0..n.saturating_sub(1) / group)
                .map(|i| {
                    let y = 1 + i * group;
                    PointSeries {
                        x: 0,
                        y,
                        size: bubble.then_some(y + 1),
                    }
                })
                .collect()
        } else {
            let group = group + 1;
            (0..n / group)
                .map(|i| {
                    let x = i * group;
                    PointSeries {
                        x,
                        y: x + 1,
                        size: bubble.then_some(x + 2),
                    }
                })
                .collect()
        }
    }

    /// How many series.
    pub fn series_count(&self) -> usize {
        if self.series_in_rows {
            self.data.rows.len()
        } else {
            self.data.cols.len()
        }
    }

    /// How many categories (data sets).
    pub fn category_count(&self) -> usize {
        if self.series_in_rows {
            self.data.cols.len()
        } else {
            self.data.rows.len()
        }
    }

    /// The name of a series.
    pub fn series_name(&self, s: usize) -> &str {
        let names = if self.series_in_rows {
            &self.data.rows
        } else {
            &self.data.cols
        };
        names.get(s).map_or("", String::as_str)
    }

    /// The name of a category.
    pub fn category_name(&self, c: usize) -> &str {
        let names = if self.series_in_rows {
            &self.data.cols
        } else {
            &self.data.rows
        };
        names.get(c).map_or("", String::as_str)
    }

    /// The value of a series in a category.
    pub fn value(&self, s: usize, c: usize) -> Option<f64> {
        if self.series_in_rows {
            self.data.get(s, c)
        } else {
            self.data.get(c, s)
        }
    }

    /// The look of a series.
    pub fn style(&self, s: usize) -> SeriesStyle {
        self.series
            .get(s)
            .cloned()
            .unwrap_or_else(|| SeriesStyle::nth(s))
    }

    /// Whether the label of a slice of a pie or a donut has its name.
    pub fn names_slice(&self, s: usize) -> bool {
        self.pie.series_names || self.style(s).labels.series_name
    }

    /// How the label of a slice writes its number, which is the part of the
    /// whole in the format of percentages.
    pub fn slice_number(&self, s: usize) -> NumberStyle {
        let mut number = self.style(s).labels.number;
        let decimals = match number.format {
            Some(Format::Percent { .. }) => return number,
            Some(Format::Number { decimals, .. }) => decimals.unwrap_or(0),
            _ => 0,
        };
        if self.pie.percentages {
            number.format = Some(Format::Percent {
                decimals: Some(decimals),
                thousands: true,
                negative: Negative::Minus,
            });
        }
        number
    }

    /// Gives each slice of a pie or a donut what one switch says for all of
    /// them, as a new chart and one of an earlier Desk have it, so that the
    /// labels can differ.
    pub fn split_slice_labels(&mut self) {
        for s in 0..self.series_count() {
            let (name, number) = (self.names_slice(s), self.slice_number(s));
            let labels = &mut self.styles_mut()[s].labels;
            (labels.series_name, labels.number) = (name, number);
        }
        (self.pie.series_names, self.pie.percentages) = (false, false);
    }

    /// The looks of all its series, to change them.
    pub fn styles_mut(&mut self) -> &mut [SeriesStyle] {
        let count = self.series_count();
        for s in self.series.len()..count {
            self.series.push(SeriesStyle::nth(s));
        }
        &mut self.series[..count]
    }

    /// Its axes, in the order that the Axis tab lists them.
    pub fn axes(&self) -> &'static [AxisId] {
        match self.kind {
            ChartKind::Pie | ChartKind::Donut => &[],
            ChartKind::Scatter | ChartKind::Bubble => &[AxisId::X, AxisId::Value],
            ChartKind::TwoAxis => &[AxisId::Value, AxisId::Second, AxisId::Category],
            _ => &[AxisId::Value, AxisId::Category],
        }
    }

    /// An axis of values; none for that of the categories.
    pub fn values_on(&self, axis: AxisId) -> Option<&ValueAxis> {
        match axis {
            AxisId::Value => Some(&self.value_axis),
            AxisId::Second => Some(&self.value_axis2),
            AxisId::X => Some(&self.x_axis),
            AxisId::Category => None,
        }
    }

    /// An axis of values, to change it.
    pub fn values_on_mut(&mut self, axis: AxisId) -> Option<&mut ValueAxis> {
        match axis {
            AxisId::Value => Some(&mut self.value_axis),
            AxisId::Second => Some(&mut self.value_axis2),
            AxisId::X => Some(&mut self.x_axis),
            AxisId::Category => None,
        }
    }

    /// Whether reference lines can be added to it.
    pub fn takes_reference_lines(&self) -> bool {
        let across = !self.kind.is_round() && self.kind != ChartKind::Radar;
        across && !self.kind.is_stacked() && self.kind != ChartKind::TwoAxis && !self.three_d
    }

    /// How each of its labels writes its numbers, to change them.
    pub fn number_styles_mut(&mut self) -> impl Iterator<Item = &mut NumberStyle> {
        [
            &mut self.value_axis.number,
            &mut self.value_axis2.number,
            &mut self.x_axis.number,
        ]
        .into_iter()
        .chain(self.summary.as_mut().map(|sums| &mut sums.number))
        .chain(self.series.iter_mut().map(|s| &mut s.labels.number))
    }

    /// What a series is drawn as.
    pub fn drawn_as(&self, s: usize) -> SeriesKind {
        match self.kind {
            ChartKind::Mixed | ChartKind::TwoAxis => self.style(s).kind,
            ChartKind::Line => SeriesKind::Line,
            ChartKind::Area | ChartKind::StackedArea => SeriesKind::Area,
            _ => SeriesKind::Column,
        }
    }

    /// How many bars each category has side by side: one for a stack.
    pub fn bars_side_by_side(&self) -> usize {
        if self.kind.is_stacked() {
            return 1;
        }
        let bars = (0..self.series_count()).filter(|s| self.drawn_as(*s) == SeriesKind::Column);
        bars.count().max(1)
    }

    /// Gives a bubble chart with too few series for one bubble its sizes:
    /// those of its last series, so that its points show as bubbles. In a
    /// chart of cells they are the same cells.
    pub fn give_sizes(&mut self, name: &str) {
        let count = self.series_count();
        if self.kind != ChartKind::Bubble || !self.point_series().is_empty() || count == 0 {
            return;
        }
        let last = count - 1;
        let own = self.cells.as_mut().map(|cells| &mut cells.series);
        let from_cells = own.is_some();
        if let Some(series) = own
            && let Some(cells) = series.get(last).cloned()
        {
            series.push(cells);
        }
        let name = if from_cells {
            self.series_name(last)
        } else {
            name
        }
        .to_owned();
        let sizes: Vec<Option<f64>> = (0..self.category_count())
            .map(|c| {
                self.value(last, c)
                    .map(|v| if from_cells { v } else { v.abs() })
            })
            .collect();
        if self.series_in_rows {
            self.data.insert_row(count, name);
        } else {
            self.data.insert_col(count, name);
        }
        for (c, v) in sizes.into_iter().enumerate() {
            if self.series_in_rows {
                self.data.set(count, c, v);
            } else {
                self.data.set(c, count, v);
            }
        }
    }

    /// Changes the kind, as the chart menu does (GRF-04): the axes,
    /// gridlines, number formats, borders, rotation, shadows and 3D
    /// lighting stay; the value labels, the strokes, the shadows and the
    /// marks of the series go back to their defaults, and a scatter
    /// chart drops a last series without a pair. `sizes` names the series of
    /// sizes that a bubble chart may need.
    pub fn set_kind(&mut self, kind: ChartKind, sizes: &str) {
        if kind == self.kind {
            return;
        }
        self.kind = kind;
        if !kind.has_3d() {
            self.three_d = false;
        }
        self.give_sizes(sizes);
        for (i, s) in self.series.iter_mut().enumerate() {
            let fresh = SeriesStyle::nth(i);
            // The text of the series stays its own (B-013).
            let text = s.labels.text.take();
            s.labels = fresh.labels;
            s.labels.text = text;
            s.stroke = fresh.stroke;
            s.stroke_style = fresh.stroke_style;
            s.shadow = fresh.shadow;
            s.shadow_look = fresh.shadow_look;
            s.symbol = fresh.symbol;
            s.area_symbol = fresh.area_symbol;
            s.symbol_size = fresh.symbol_size;
            s.symbol_stroke = fresh.symbol_stroke;
            s.symbol_fill = fresh.symbol_fill;
            s.no_line = fresh.no_line;
            s.line_style = fresh.line_style;
            // Only a scatter and a bubble chart have error bars along x.
            if !kind.has_x_values() {
                s.x_errors = None;
            }
            if !kind.has_trendlines() {
                s.trend = None;
            }
            if !kind.has_error_bars() {
                s.errors = None;
            }
        }
    }

    /// Gives every series one of some fills, in order and from the first
    /// again after the last (GRF-11).
    pub fn set_fills(&mut self, fills: &[SeriesFill]) {
        self.styles_mut();
        for (style, fill) in self.series.iter_mut().zip(fills.iter().cycle()) {
            style.fill = fill.clone();
        }
    }

    /// Whether the series have these fills, as [`Self::set_fills`] gives them.
    pub fn has_fills(&self, fills: &[SeriesFill]) -> bool {
        !fills.is_empty()
            && (0..self.series_count()).all(|s| self.style(s).fill == fills[s % fills.len()])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pasted_numbers_take_the_last_mark_as_the_decimal_one() {
        // Review RV, batch 4: 1.234,56 was read as 1.23456.
        let data = ChartData::from_text("\tA\tB\tC\tD\nx\t1.234,56\t1,234.56\t2,5\t3.5");
        let row: Vec<Option<f64>> = (0..4).map(|c| data.get(0, c)).collect();
        assert_eq!(row, [Some(1234.56), Some(1234.56), Some(2.5), Some(3.5)]);
    }

    #[test]
    fn w141_w142_scatter_and_bubble_series_take_their_values_by_groups() {
        let ps = |x, y, size| PointSeries { x, y, size };
        let mut chart = Chart::new(ChartKind::Scatter);
        for name in ["C", "D", "E"] {
            chart.data.insert_row(chart.data.rows.len(), name.into());
        }
        // Five series: two pairs and one left over.
        assert_eq!(chart.point_series(), [ps(0, 1, None), ps(2, 3, None)]);
        chart.share_x = true;
        assert_eq!(
            chart.point_series(),
            (1..5).map(|y| ps(0, y, None)).collect::<Vec<_>>()
        );
        chart.kind = ChartKind::Bubble;
        assert_eq!(chart.point_series(), [ps(0, 1, Some(2)), ps(0, 3, Some(4))]);
        chart.share_x = false;
        assert_eq!(chart.point_series(), [ps(0, 1, Some(2))]);
        chart.kind = ChartKind::Radar;
        assert!(chart.point_series().is_empty());
        // A chart of two series made a bubble chart gets their sizes.
        let mut chart = Chart::new(ChartKind::Column);
        chart.set_kind(ChartKind::Bubble, "Size");
        assert_eq!(chart.point_series(), [ps(0, 1, Some(2))]);
        assert_eq!(chart.value(2, 3), Some(58.0));
        // A new bubble chart has its three series.
        assert_eq!(Chart::new(ChartKind::Bubble).point_series().len(), 1);
    }

    #[test]
    fn w141_w145_charts_of_older_files_take_the_new_defaults() {
        let chart = Chart::new(ChartKind::Column);
        let mut json: serde_json::Value = serde_json::to_value(&chart).unwrap();
        let map = json.as_object_mut().unwrap();
        for key in [
            "inner_radius",
            "corner_radius",
            "outside_corners_only",
            "share_x",
            "bubble",
            "radar_circular",
        ] {
            assert!(map.remove(key).is_some(), "{key}");
        }
        let read: Chart = serde_json::from_value(json).unwrap();
        assert_eq!(read, chart);
        assert_eq!(read.inner_radius, 50);
        assert_eq!(read.bubble.scale, 100);
    }

    #[test]
    fn b_087_axes_of_older_files_take_one_minor_step_and_level_labels() {
        let chart = Chart::new(ChartKind::Scatter);
        let mut json: serde_json::Value = serde_json::to_value(&chart).unwrap();
        let map = json.as_object_mut().unwrap();
        for axis in ["value_axis", "value_axis2", "x_axis"] {
            let axis = map[axis].as_object_mut().unwrap();
            assert!(axis.remove("minor_steps").is_some());
            assert!(axis.remove("label_angle").is_some());
        }
        let scene = map["scene"].as_object_mut().unwrap();
        assert!(scene.remove("bar_shape").is_some());
        let category = map["category_axis"].as_object_mut().unwrap();
        assert!(category.remove("label_angle").is_some());
        let read: Chart = serde_json::from_value(json).unwrap();
        assert_eq!(read, chart);
        assert_eq!(read.x_axis.minor_steps, 1);
        assert_eq!(read.category_axis.label_angle, 0);
    }

    #[test]
    fn w141_the_new_kinds_are_flat_and_keep_what_they_draw() {
        for kind in [ChartKind::Donut, ChartKind::Radar, ChartKind::Bubble] {
            assert!(!kind.has_3d(), "{kind:?}");
            let bubble = kind == ChartKind::Bubble;
            assert_eq!(kind.has_error_bars(), bubble, "{kind:?}");
        }
        // The error bars that a bubble chart keeps from a scatter chart are
        // those that its pane shows (GRF-13).
        let mut points = Chart::new(ChartKind::Scatter);
        let bars = ErrorBars::new(ErrorAmount::Fixed(Num(5.0)));
        points.series[0].errors = Some(bars.clone());
        points.series[0].x_errors = Some(bars);
        points.set_kind(ChartKind::Bubble, "");
        let kept = &points.series[0];
        assert!(kept.errors.is_some() && kept.x_errors.is_some());
        points.set_kind(ChartKind::Radar, "");
        let kept = &points.series[0];
        assert!(kept.errors.is_none() && kept.x_errors.is_none());
        assert!(ChartKind::Bubble.has_trendlines());
        assert!(!ChartKind::Donut.has_trendlines());
        let mut chart = Chart::new(ChartKind::Pie);
        chart.three_d = true;
        chart.set_kind(ChartKind::Donut, "");
        assert!(!chart.three_d);
    }

    #[test]
    fn data_with_a_value_for_each_row_and_column_is_consistent() {
        let mut data = ChartData::sample();
        assert!(data.is_consistent());
        data.values[1].pop();
        assert!(!data.is_consistent());
        let mut data = ChartData::sample();
        data.rows.push("Region 3".into());
        assert!(!data.is_consistent());
    }

    #[test]
    fn w144_reference_lines_are_kept_and_older_charts_have_none() {
        let mut chart = Chart::new(ChartKind::Column);
        chart.value_axis.reference_lines.push(ReferenceLine {
            kind: ReferenceKind::Custom(Num(42.0)),
            name: "Goal".into(),
            show_name: true,
            show_value: false,
            line: ChartLine::REFERENCE,
            text: None,
        });
        let json = serde_json::to_value(&chart).unwrap();
        let back: Chart = serde_json::from_value(json.clone()).unwrap();
        assert_eq!(back, chart);
        // A chart written before W4 has no field for them.
        let mut old = json;
        old["value_axis"]
            .as_object_mut()
            .unwrap()
            .remove("reference_lines");
        let back: Chart = serde_json::from_value(old).unwrap();
        assert!(back.value_axis.reference_lines.is_empty());
    }

    #[test]
    fn w143_a_scatter_written_before_keeps_the_lines_of_its_axes() {
        let chart = Chart::new(ChartKind::Scatter);
        assert!(chart.own_axis_lines && chart.x_axis.line && !chart.value_axis.line);
        let mut old = serde_json::to_value(&chart).unwrap();
        old.as_object_mut().unwrap().remove("own_axis_lines");
        old["x_axis"]["line"] = false.into();
        let mut back: Chart = serde_json::from_value(old.clone()).unwrap();
        back.upgrade();
        assert!(back.own_axis_lines && back.x_axis.line && back.value_axis.line);
        // A column chart drew its lines as they said already.
        old["kind"] = serde_json::to_value(ChartKind::Column).unwrap();
        let mut column: Chart = serde_json::from_value(old).unwrap();
        column.upgrade();
        assert!(!column.value_axis.line);
        // Upgraded once, a line turned off stays off.
        back.value_axis.line = false;
        back.upgrade();
        assert!(!back.value_axis.line);
    }

    #[test]
    fn b013_a_part_of_a_chart_keeps_text_of_its_own() {
        let mut chart = Chart::new(ChartKind::Column);
        assert!(!chart.has_own_text(ChartPart::Legend));
        chart.change_text(ChartPart::Legend, |t| t.size = 14_000);
        chart.change_text(ChartPart::Series(1), |t| t.bold = true);
        assert_eq!(chart.text_of(ChartPart::Legend).size, 14_000);
        assert_eq!(chart.text_of(ChartPart::Legend).font, chart.text.font);
        assert!(chart.text_of(ChartPart::Series(1)).bold);
        assert!(!chart.text_of(ChartPart::Series(0)).bold);
        assert_eq!(chart.text.size, 10_000);
        assert!(chart.has_own_text(ChartPart::Legend));
        // The whole chart changes every part, and leaves the rest of
        // each as it was.
        chart.change_text(ChartPart::Chart, |t| t.font = "Cantarell".into());
        for part in [
            ChartPart::Chart,
            ChartPart::Title,
            ChartPart::Legend,
            ChartPart::Series(1),
        ] {
            assert_eq!(chart.text_of(part).font, "Cantarell");
        }
        assert_eq!(chart.text_of(ChartPart::Legend).size, 14_000);
        // A series past the looks it had gets one.
        chart.change_text(ChartPart::Series(5), |t| t.italic = true);
        assert!(chart.text_of(ChartPart::Series(5)).italic);
        // Kept as JSON; older charts have none.
        let json = serde_json::to_value(&chart).unwrap();
        let back: Chart = serde_json::from_value(json.clone()).unwrap();
        assert_eq!(back, chart);
        let mut old = json;
        old.as_object_mut().unwrap().remove("part_text");
        for style in old["series"].as_array_mut().unwrap() {
            style["labels"].as_object_mut().unwrap().remove("text");
        }
        let back: Chart = serde_json::from_value(old).unwrap();
        assert_eq!(back.part_text, PartText::default());
        assert!(!back.has_own_text(ChartPart::Series(1)));
        // Review of #282: the size of the whole chart scales the parts of
        // their own; a new type keeps the text of each series; a title is
        // bold until its own text says not.
        chart.set_text_size(ChartPart::Chart, 20_000);
        assert_eq!(chart.text.size, 20_000);
        assert_eq!(chart.text_of(ChartPart::Legend).size, 28_000);
        chart.set_text_size(ChartPart::Legend, 9_000);
        assert_eq!(chart.text_of(ChartPart::Legend).size, 9_000);
        assert_eq!(chart.text.size, 20_000);
        chart.set_kind(ChartKind::Line, "");
        assert!(chart.text_of(ChartPart::Series(1)).bold);
        assert_eq!(chart.title_face(), 700);
        chart.change_text(ChartPart::Title, |t| t.bold = false);
        assert_eq!(chart.title_face(), 400);
        assert!(chart.has_part_text());
        // Use Chart Font.
        chart.clear_text(ChartPart::Legend);
        chart.clear_text(ChartPart::Series(1));
        assert!(!chart.has_own_text(ChartPart::Legend));
        assert!(!chart.text_of(ChartPart::Series(1)).bold);
    }

    #[test]
    fn t121_the_texts_of_the_axes_are_apart() {
        // C5-chart-panes AC-61. T121.
        let mut chart = Chart::new(ChartKind::TwoAxis);
        chart.value_axis.reference_lines = vec![ReferenceLine {
            kind: ReferenceKind::Average,
            name: String::new(),
            show_name: true,
            show_value: true,
            line: ChartLine::REFERENCE,
            text: None,
        }];
        let others = [
            ChartPart::Axis(AxisId::Second),
            ChartPart::AxisName(AxisId::Value),
            ChartPart::AxisName(AxisId::Second),
            ChartPart::Reference(AxisId::Value, 0),
        ];
        // In a file of an older Desk they were in the text of the labels, and
        // stay in it when that of the labels changes.
        chart.part_text.value_axis = Some(ChartText {
            size: 20_000,
            ..chart.text.clone()
        });
        let mut json = serde_json::to_value(&chart).unwrap();
        json["part_text"].as_object_mut().unwrap().remove("axes");
        let mut chart: Chart = serde_json::from_value(json).unwrap();
        let sizes = |chart: &Chart| others.map(|part| chart.text_of(part).size);
        assert_eq!(sizes(&chart), [20_000; 4]);
        chart.set_text_size(ChartPart::Axis(AxisId::Value), 30_000);
        assert_eq!(sizes(&chart), [20_000; 4]);
        for part in others {
            assert!(chart.has_own_text(part), "{part:?}");
            chart.clear_text(part);
            assert!(!chart.has_own_text(part), "{part:?}");
        }
        assert_eq!(chart.text_of(ChartPart::Axis(AxisId::Value)).size, 30_000);
        // The size of the whole chart goes to each, and a style to all.
        for part in others {
            chart.set_text_size(part, 5_000);
        }
        chart.set_text_size(ChartPart::Chart, 2 * chart.text.size);
        assert_eq!(sizes(&chart), [10_000; 4]);
        let json = serde_json::to_value(&chart).unwrap();
        assert_eq!(serde_json::from_value::<Chart>(json).unwrap(), chart);
        chart.clear_part_text();
        assert!(!chart.has_part_text());
        assert_eq!(sizes(&chart), [chart.text.size; 4]);
    }

    #[test]
    fn w141_an_interactive_chart_is_kept_and_its_data_sets_are_its_categories() {
        let mut chart = Chart::new(ChartKind::Bar);
        chart.interactive = Some(Interactive {
            buttons_only: true,
            name: DataSetName::Above,
            shown: 2,
        });
        let json = serde_json::to_value(&chart).unwrap();
        let back: Chart = serde_json::from_value(json.clone()).unwrap();
        assert_eq!(back, chart);
        let mut old = json;
        old.as_object_mut().unwrap().remove("interactive");
        let back: Chart = serde_json::from_value(old).unwrap();
        assert_eq!(back.interactive, None);
        assert_eq!(back.shown_data_set(), None);

        // Series in rows: a data set is a column, 2009.
        assert_eq!(chart.shown_data_set(), Some(2));
        let one = chart.data_set(2);
        assert_eq!(one.data.cols, ["2009"]);
        assert_eq!(one.data.values, [[Some(Num(53.0))], [Some(Num(70.0))]]);
        assert!(one.interactive.is_none() && one.data.is_consistent());
        // Series in columns: a row.
        chart.series_in_rows = false;
        let one = chart.data_set(1);
        assert_eq!(one.data.rows, ["Region 2"]);
        assert_eq!(one.data.cols.len(), 4);
        assert!(one.data.is_consistent());
        // Past the last, the last; of no data, none.
        chart.interactive = Some(Interactive {
            shown: 7,
            ..Interactive::default()
        });
        assert_eq!(chart.shown_data_set(), Some(1));
        chart.data.rows.clear();
        chart.data.normalize();
        assert_eq!(chart.shown_data_set(), None);
        assert!(chart.data_set(0).data.is_consistent());
        // Only columns, bars, scatter and bubbles, in 2D.
        let kinds: Vec<ChartKind> = ChartKind::ALL
            .into_iter()
            .filter(|k| k.can_be_interactive())
            .collect();
        assert_eq!(
            kinds,
            [
                ChartKind::Column,
                ChartKind::Bar,
                ChartKind::Scatter,
                ChartKind::Bubble
            ]
        );
    }

    /// Every key of a tree of JSON named so, taken out.
    fn without(value: &mut serde_json::Value, keys: &[&str]) {
        if let Some(map) = value.as_object_mut() {
            map.retain(|key, _| !keys.contains(&key.as_str()));
            map.values_mut().for_each(|value| without(value, keys));
        }
        if let Some(list) = value.as_array_mut() {
            list.iter_mut().for_each(|value| without(value, keys));
        }
    }

    #[test]
    fn t121_the_lines_are_kept_and_an_older_chart_takes_those_it_had() {
        // B-123 AC-7. T121, T124.
        let mut chart = Chart::new(ChartKind::Scatter);
        let look = &mut chart.series[0];
        look.errors = Some(ErrorBars::new(ErrorAmount::StandardError));
        // As they were.
        look.trend = Some(Trendline {
            width: 1_000,
            style: LineStyle::Dashed,
            ..Trendline::new(TrendKind::Linear)
        });
        chart.value_axis.reference_lines.push(ReferenceLine {
            kind: ReferenceKind::Median,
            name: "Middle".into(),
            show_name: true,
            show_value: true,
            line: reference(),
            text: None,
        });
        let mut old = serde_json::to_value(&chart).unwrap();
        without(
            &mut old,
            &[
                "grid",
                "minor_grid",
                "radial",
                "tick_place",
                "minor_ticks",
                "line_style",
                "stroke_style",
                "shadow_look",
                "symbol_stroke",
                "area_symbol",
                "symbol_fill",
                "no_line",
                "x_errors",
                "ends",
                "width",
            ],
        );
        let errors = &mut old["series"][0]["errors"];
        errors.as_object_mut().unwrap().remove("line");
        let trend = old["series"][0]["trend"].as_object_mut().unwrap();
        trend.remove("style");
        trend.remove("shadow");
        let line = &mut old["value_axis"]["reference_lines"][0];
        line.as_object_mut().unwrap().remove("line");
        let back: Chart = serde_json::from_value(old).unwrap();
        assert_eq!(back, chart);

        // Changed, they come back the same.
        let look = &mut chart.series[0];
        look.x_errors = look.errors.take();
        look.stroke_style = LineStyle::Dashed;
        look.symbol = Symbol::InvertedTriangle;
        look.symbol_stroke = None;
        look.symbol_fill = Some(SeriesFill::from(None));
        look.no_line = true;
        let axis = &mut chart.value_axis;
        axis.grid.shadow = Some(DEFAULT_SHADOW);
        axis.grid.line.style = LineStyle::Dotted;
        axis.tick_place = TickPlace::Inside;
        axis.reference_lines[0].line.line.width = 4_000;
        let json = serde_json::to_string(&chart).unwrap();
        assert_eq!(serde_json::from_str::<Chart>(&json).unwrap(), chart);
    }

    #[test]
    fn t131_a_picture_that_cannot_be_read_leaves_no_fill() {
        // B-123 AC-11. T131.
        let image = r#"{"Image": {"mode": "Stretch", "tint": null}}"#;
        let image: CellFill = serde_json::from_str(image).unwrap();
        let mut chart = Chart::new(ChartKind::Column);
        chart.background = Some(image.clone());
        chart.series[1].fill = SeriesFill::Fill(image.clone());
        chart.series[1].symbol_fill = Some(SeriesFill::Fill(image.clone()));
        chart.legend_look.fill = Some(image);
        assert_eq!(chart.pictures().count(), 4);
        let mut asked = Vec::new();
        chart.read_pictures(|at| {
            asked.push(at);
            None
        });
        assert_eq!(asked, [0, 1, 2, 3]);
        assert_eq!(chart, Chart::new(ChartKind::Column));
    }

    #[test]
    fn t126_a_fill_of_a_series_is_one_of_an_object_with_the_same_colors() {
        // C5-chart-panes AC-38. T126.
        for collection in Collection::ALL {
            let own = collection.fill(1);
            let fill = own.as_fill().unwrap();
            let back = SeriesFill::from(Some(fill.clone()));
            assert_eq!(back.as_fill(), Some(fill), "{collection:?}");
        }
        let gradient = Collection::Gradients.fill(0).as_fill();
        assert!(matches!(
            gradient,
            Some(CellFill::Gradient { angle: 27_000, .. })
        ));
        let Some(CellFill::Advanced(wood)) = SeriesFill::Texture(Texture::Wood).as_fill() else {
            panic!("bands");
        };
        let ends = [wood.stops[0], wood.stops[1], wood.stops[8]].map(|stop| (stop.at, stop.color));
        let (base, grain) = (Texture::Wood.base(), Texture::Wood.grain());
        assert_eq!(ends, [(0, base), (125, grain), (1000, base)]);
        assert_eq!(SeriesFill::from(None).as_fill(), None);
        // A line of a series with no fill still shows.
        let mut style = SeriesStyle::nth(0);
        style.fill = SeriesFill::from(None);
        assert_eq!(style.color().a, 255);
    }

    #[test]
    fn t126_the_lines_of_a_series_are_those_of_its_kind() {
        // C5-chart-panes AC-39 and AC-41. T126.
        let red = Border {
            style: LineStyle::Dashed,
            ..Border::solid(3_000, Rgba::rgb(200, 0, 0))
        };
        let looks = |chart: &Chart| {
            let style = chart.style(0);
            (chart.outline(&style), chart.line(&style))
        };
        let white = Some(Border::solid(750, Rgba::WHITE));
        for (kind, first) in [
            (ChartKind::Column, None),
            (ChartKind::Pie, white),
            (ChartKind::Donut, white),
            (ChartKind::Bubble, white),
        ] {
            let mut chart = Chart::new(kind);
            assert_eq!(looks(&chart).0, first, "{kind:?}");
            chart.set_outline(0, Some(red));
            assert_eq!(looks(&chart).0, Some(red), "{kind:?}");
            chart.set_outline(0, None);
            assert_eq!(looks(&chart).0, None, "{kind:?}");
        }
        for kind in [ChartKind::Line, ChartKind::Scatter, ChartKind::Radar] {
            let mut chart = Chart::new(kind);
            let fill = chart.style(0).fill;
            chart.set_line(0, Some(red));
            assert_eq!(looks(&chart).1, Some(red), "{kind:?}");
            // The area of a radar keeps its color.
            let kept = chart.style(0).fill == fill;
            assert_eq!(kept, kind == ChartKind::Radar, "{kind:?}");
            chart.set_line(0, None);
            assert_eq!(looks(&chart).1, None, "{kind:?}");
            chart.set_line(0, Some(red));
            assert_eq!(looks(&chart).1, Some(red), "{kind:?}");
        }
        // Only a new color takes the place of a gradient.
        let mut chart = Chart::new(ChartKind::Line);
        chart.set_fills(&[Collection::Gradients.fill(0)]);
        let (fill, line) = (chart.style(0).fill, looks(&chart).1.unwrap());
        chart.set_line(
            0,
            Some(Border {
                width: 5_000,
                ..line
            }),
        );
        assert_eq!(chart.style(0).fill, fill);
    }
}

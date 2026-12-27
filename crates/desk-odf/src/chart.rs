// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: MPL-2.0

//! Charts: the embedded objects (`draw:object`) whose package entry holds
//! an `office:chart`, with their data in a table of their own.

use std::cell::RefCell;
use std::collections::{BTreeSet, HashMap};
use std::sync::Arc;

use crate::budget::{self, Cost};
use crate::data_style::DataStyle;
use crate::draw::{FillImage, Gradient, StrokeDash};
use crate::error::OdfError;
use crate::ns::{CHART, DESK, DRAW, OFFICE, STYLE, SVG, TABLE, TEXT};
use crate::read::Reader;
use crate::sheet::CellRange;
use crate::text::Properties;
use crate::units::{Color, Length};
use crate::write::VERSION;
use crate::xml::{Element, Writer, parse};

/// The most series that a chart is read with, as many as a table has lines.
const MAX_SERIES: usize = 65_535;

/// The most pictures that the fills of a chart are read with.
const MAX_IMAGES: usize = 1000;

/// The media type of a chart object.
pub const CHART_TYPE: &str = "application/vnd.oasis.opendocument.chart";

/// A chart, as the standard keeps it: what other programs read.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ChartDocument {
    /// `chart:class`, without its prefix: `bar`, `line`, `area`,
    /// `circle`, `ring`, `scatter`, `bubble`, `radar` or `stock`.
    pub class: String,
    /// `svg:width` of the chart.
    pub width: Option<Length>,
    /// `svg:height` of the chart.
    pub height: Option<Length>,
    /// `chart:title`.
    pub title: Option<String>,
    /// `chart:legend-position` of its legend, when it has one: `start`,
    /// `end`, `top` or `bottom`.
    pub legend: Option<String>,
    /// `chart:vertical`: the bars lie across.
    pub horizontal: bool,
    /// `chart:stacked`.
    pub stacked: bool,
    /// `chart:percentage`.
    pub percentage: bool,
    /// `chart:three-dimensional`.
    pub three_d: bool,
    /// `chart:solid-type` is `cylinder`: the bars of a 3D chart are
    /// cylinders (B-086).
    pub cylinder: bool,
    /// The title of the axis of categories.
    pub x_title: Option<String>,
    /// The title of the axis of values.
    pub y_title: Option<String>,
    /// The names of the categories.
    pub categories: Vec<String>,
    /// The cells of a sheet that have those names (B-357).
    pub category_cells: Vec<CellRange>,
    /// The series.
    pub series: Vec<ChartSeries>,
    /// How it looks.
    pub looks: Option<ChartLooks>,
}

/// The look of a part of a chart, as its style says it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ChartLook {
    /// `style:chart-properties`: the name of each attribute and its value.
    pub chart: Vec<(&'static str, String)>,
    /// The other properties: its line, its fill and its text.
    pub properties: Properties,
    /// `style:data-style-name`: the name of one of [`ChartLooks::numbers`].
    pub number: Option<String>,
    /// `style:percentage-data-style-name`: that of a label which is a part of
    /// the whole.
    pub percentage: Option<String>,
}

impl ChartLook {
    /// The value of a property of the chart, by the name of its attribute.
    pub fn property(&self, name: &str) -> Option<&str> {
        let own = self.chart.iter().find(|(own, _)| *own == name);
        own.map(|(_, value)| value.as_str())
    }
}

/// The properties of `style:chart-properties` that are read.
const PROPERTIES: [&str; 48] = [
    "chart:angle-offset",
    "chart:auto-position",
    "chart:axis-label-position",
    "chart:data-label-number",
    "chart:data-label-series",
    "chart:data-label-text",
    "chart:display-label",
    "chart:error-category",
    "chart:error-lower-indicator",
    "chart:error-lower-limit",
    "chart:error-margin",
    "chart:error-percentage",
    "chart:error-upper-indicator",
    "chart:error-upper-limit",
    "chart:gap-width",
    "chart:hole-size",
    "chart:interpolation",
    "chart:interval-major",
    "chart:interval-minor-divisor",
    "chart:label-position",
    "chart:lines",
    "chart:link-data-style-to-source",
    "chart:logarithmic",
    "chart:maximum",
    "chart:minimum",
    "chart:overlap",
    "chart:pie-offset",
    "chart:regression-max-degree",
    "chart:regression-name",
    "chart:regression-period",
    "chart:regression-type",
    "chart:reverse-direction",
    "chart:solid-type",
    "chart:symbol-height",
    "chart:symbol-name",
    "chart:symbol-type",
    "chart:symbol-width",
    "chart:text-overlap",
    "chart:three-dimensional",
    "chart:tick-marks-major-inner",
    "chart:tick-marks-major-outer",
    "chart:tick-marks-minor-inner",
    "chart:tick-marks-minor-outer",
    "chart:stacked",
    "chart:percentage",
    "chart:vertical",
    "chart:deep",
    "style:rotation-angle",
];

/// Those that [`ChartDocument`] has.
const OF_CHART: [&str; 5] = [
    "chart:vertical",
    "chart:stacked",
    "chart:percentage",
    "chart:three-dimensional",
    "chart:solid-type",
];

/// The look of an axis of a chart.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AxisLook {
    /// The axis.
    pub axis: ChartLook,
    /// Its title.
    pub title: ChartLook,
    /// Its major gridlines, if it has them.
    pub major: Option<ChartLook>,
    /// Its minor gridlines, if it has them.
    pub minor: Option<ChartLook>,
}

/// The looks of the parts of a chart, and what they name.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ChartLooks {
    /// The whole chart: what is behind it, and its text.
    pub chart: ChartLook,
    /// Its title.
    pub title: ChartLook,
    /// Its legend.
    pub legend: ChartLook,
    /// The left and the top of its legend, when it has a place of its own.
    pub legend_at: Option<(Length, Length)>,
    /// `style:chart-properties` of the plot, beside those that
    /// [`ChartDocument`] has.
    pub plot: Vec<(&'static str, String)>,
    /// What is behind the plot.
    pub wall: ChartLook,
    /// The axis of the categories, or of the values along x.
    pub x: AxisLook,
    /// The axis of the values.
    pub y: AxisLook,
    /// The second axis of the values, and its title.
    pub y2: Option<(AxisLook, Option<String>)>,
    /// The data styles of the numbers.
    pub numbers: Vec<DataStyle>,
    /// The dashes of the lines.
    pub dashes: Vec<StrokeDash>,
    /// The gradients of the fills.
    pub gradients: Vec<Gradient>,
    /// The pictures of the fills, each with its path in the folder of the
    /// chart.
    pub fill_images: Vec<FillImage>,
}

/// A series of a chart.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ChartSeries {
    /// Its name.
    pub name: String,
    /// `chart:class` of the series, when it differs from the chart's.
    pub class: Option<String>,
    /// The values, one per category.
    pub values: Vec<Option<f64>>,
    /// The values along x of a scatter or bubble chart (`chart:domain`).
    pub x_values: Option<Vec<Option<f64>>>,
    /// The sizes of a bubble chart, whose [`Self::values`] are those along y.
    pub sizes: Option<Vec<Option<f64>>>,
    /// The color it is filled with.
    pub color: Option<Color>,
    /// The color of each of its points, when they have their own
    /// (`chart:data-point`), as the slices of a pie do.
    pub points: Vec<Option<Color>>,
    /// How it looks, in the place of its color.
    pub look: Option<SeriesLook>,
    /// The cells of a sheet that it shows (B-357).
    pub cells: SeriesCells,
}

/// The cells of a sheet that a series of a chart shows: none for what is in the
/// table of the chart alone.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SeriesCells {
    /// That of its name.
    pub name: Vec<CellRange>,
    /// Those of [`ChartSeries::values`].
    pub values: Vec<CellRange>,
    /// Those of [`ChartSeries::x_values`]: none for those of a series before it.
    pub x_values: Vec<CellRange>,
    /// Those of [`ChartSeries::sizes`].
    pub sizes: Vec<CellRange>,
}

/// The look of a series of a chart and of what goes with it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SeriesLook {
    /// The series.
    pub series: Arc<ChartLook>,
    /// Whether it goes by the second axis of the values.
    pub second_axis: bool,
    /// `chart:regression-curve`, and `chart:equation` in it.
    pub trend: Option<(Arc<ChartLook>, Option<TrendCaption>)>,
    /// `chart:error-indicator`.
    pub errors: Vec<ErrorLook>,
    /// `chart:data-point`: each of its points, in the place of
    /// [`ChartSeries::points`].
    pub points: Vec<Arc<ChartLook>>,
}

/// The error bars of a series.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ErrorLook {
    /// Whether they go along x.
    pub along_x: bool,
    /// Their line, and how long they are.
    pub look: Arc<ChartLook>,
    /// How far they go up and down from each point, when cells say it
    /// (`chart:error-upper-range` and `chart:error-lower-range`).
    pub amounts: Option<[Vec<Option<f64>>; 2]>,
}

/// What a trendline says of itself.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TrendCaption {
    /// `chart:display-equation`.
    pub equation: bool,
    /// `chart:display-r-square`.
    pub r_squared: bool,
    /// Its text and its numbers.
    pub look: Arc<ChartLook>,
}

/// A cell of the data of a chart: its text or its number.
#[derive(Clone, Debug, PartialEq)]
enum Datum {
    Text(String),
    Number(f64),
    Empty,
}

/// Parses `$B$2`, as a column and a row from 0.
fn cell_ref(s: &str) -> Option<(usize, usize)> {
    let s = s.trim().trim_start_matches('.').replace('$', "");
    let letters: String = s.chars().take_while(char::is_ascii_alphabetic).collect();
    let digits = &s[letters.len()..];
    if letters.is_empty() || letters.len() > 3 {
        return None;
    }
    let col = letters
        .to_ascii_uppercase()
        .bytes()
        .fold(0usize, |acc, b| acc * 26 + usize::from(b - b'A' + 1))
        - 1;
    let row = digits.parse::<usize>().ok()?.checked_sub(1)?;
    Some((col, row))
}

/// The data table of a chart.
#[derive(Default)]
struct Grid {
    rows: Vec<Vec<Datum>>,
    marks: Marks,
    /// Whether its rows are the series, and not its columns: the cells of
    /// a sheet go on along a row then.
    across: bool,
}

/// Where the cells of a sheet are in the table of a chart, by the text that
/// names them: the column and the row of the first, and how many they are.
type Marks = HashMap<String, (usize, usize, usize)>;

/// The longest address that is read, as each series may name the same one.
const MAX_ADDRESS: usize = 1 << 16;

impl Grid {
    /// The cells of the table that an address names, by column and row, at
    /// most `limit`: some of the table itself, or those that it has of a sheet.
    fn cells(&self, address: &str, limit: usize) -> Vec<(usize, usize)> {
        if address.len() > MAX_ADDRESS {
            return Vec::new();
        }
        let Some(&(col, row, count)) = self.marks.get(address) else {
            return range(address, &self.rows, limit);
        };
        let last = |first: usize, len: usize| first.saturating_add(count.min(limit)).min(len);
        if self.across {
            let width = self.rows.get(row).map_or(0, Vec::len);
            (col..last(col, width)).map(|col| (col, row)).collect()
        } else {
            let rows = row..last(row, self.rows.len());
            rows.map(|row| (col, row)).collect()
        }
    }
}

/// The cells of a sheet that an address names, within what the charts of the
/// document may still read: none for those of the table of the chart.
fn on_sheet(address: Option<&str>) -> Vec<CellRange> {
    let address = address.filter(|address| address.len() <= MAX_ADDRESS);
    let ranges = address.map(CellRange::parse_list).unwrap_or_default();
    // A range takes many times the bytes of a short address.
    let bytes = |range: &CellRange| size_of::<CellRange>() + range.sheet.len();
    let bytes = ranges.iter().map(bytes).sum();
    let local = ranges.iter().any(|range| range.sheet == LOCAL_TABLE);
    if local || bytes > budget::bytes_left() {
        return Vec::new();
    }
    budget::spend_chart_values(0, bytes);
    ranges
}

/// The name of the data table of a chart.
const LOCAL_TABLE: &str = "local-table";

/// The cells of a range of the data table such as
/// `local-table.$B$2:.$B$5`, by column and row, in order: cut to the grid
/// that holds the data, and to at most `limit` cells.
fn range(address: &str, grid: &[Vec<Datum>], limit: usize) -> Vec<(usize, usize)> {
    let address = address.split_whitespace().next().unwrap_or_default();
    let mut parts = address.split(':').map(|p| match p.rfind('.') {
        Some(i) => &p[i + 1..],
        None => p,
    });
    let Some(start) = parts.next().and_then(cell_ref) else {
        return Vec::new();
    };
    let end = parts.next().and_then(cell_ref).unwrap_or(start);
    // Past the grid every cell is empty: a range is read as far as the
    // grid goes, and at least its first cell.
    let last_row = end.1.min(grid.len().saturating_sub(1)).max(start.1);
    let width = grid.iter().map(Vec::len).max().unwrap_or(0);
    let last_col = end.0.min(width.saturating_sub(1)).max(start.0);
    let mut out = Vec::new();
    for row in start.1..=last_row {
        for col in start.0..=last_col {
            if out.len() >= limit {
                return out;
            }
            out.push((col, row));
        }
    }
    out
}

fn column_name(mut col: usize) -> String {
    let mut s = Vec::new();
    loop {
        s.push(b'A' + (col % 26) as u8);
        if col < 26 {
            break;
        }
        col = col / 26 - 1;
    }
    s.reverse();
    String::from_utf8(s).unwrap_or_default()
}

fn address(col: usize, row: usize) -> String {
    format!("${}${}", column_name(col), row + 1)
}

fn local_range(from: (usize, usize), to: (usize, usize)) -> String {
    format!(
        "{LOCAL_TABLE}.{}:.{}",
        address(from.0, from.1),
        address(to.0, to.1)
    )
}

/// The rows of the data table of a chart, within what the charts of the
/// document may still read.
fn grid(table: &Element) -> Grid {
    let mut grid = Grid::default();
    collect_rows(table, &mut grid.rows, &mut grid.marks);
    grid
}

fn datum_bytes(datum: &Datum) -> usize {
    match datum {
        Datum::Text(text) => text.len(),
        _ => 0,
    }
}

fn collect_rows(e: &Element, rows: &mut Vec<Vec<Datum>>, marks: &mut Marks) {
    for child in e.elements() {
        if child.name.is(TABLE, "table-row") {
            if rows.len() >= 10_000 {
                return;
            }
            let mut row: Vec<Datum> = Vec::new();
            for cell in child.elements() {
                if !cell.name.is(TABLE, "table-cell") && !cell.name.is(TABLE, "covered-table-cell")
                {
                    continue;
                }
                let datum = match cell.attr(OFFICE, "value-type") {
                    Some("float" | "percentage" | "currency") => cell
                        .attr(OFFICE, "value")
                        .and_then(|v| v.trim().parse().ok())
                        .filter(|v: &f64| v.is_finite())
                        .map_or(Datum::Empty, Datum::Number),
                    _ => {
                        let text: Vec<String> =
                            cell.children_named(TEXT, "p").map(Element::text).collect();
                        if text.is_empty() {
                            Datum::Empty
                        } else {
                            Datum::Text(text.join("\n"))
                        }
                    }
                };
                let mark = cell.child(DRAW, "g").and_then(|g| g.child(SVG, "desc"));
                if let Some(mark) = mark {
                    let address = mark.text();
                    let ranges = CellRange::parse_list(&address);
                    let count = ranges.iter().map(CellRange::len);
                    let count = count.fold(0, usize::saturating_add);
                    let place = (row.len(), rows.len(), count);
                    marks.entry(address).or_insert(place);
                }
                let n = cell
                    .attr(TABLE, "number-columns-repeated")
                    .and_then(|n| n.parse::<usize>().ok())
                    .unwrap_or(1)
                    .clamp(1, 1024);
                let cost = Cost {
                    cells: 1,
                    bytes: datum_bytes(&datum),
                };
                let wanted = n.min(1024 - row.len().min(1024));
                // The cell as written costs a cell; only its copies cost
                // its bytes again.
                let n = match budget::take_chart(wanted.min(1), Cost { cells: 1, bytes: 0 }) {
                    0 => 0,
                    _ => 1 + budget::take_chart(wanted - 1, cost),
                };
                for _ in 0..n {
                    row.push(datum.clone());
                }
                // A cell refused ends the row, or the next would move
                // into its column.
                if n < wanted {
                    break;
                }
            }
            // A row written once for several the same, as ODF allows.
            let repeated = child
                .attr(TABLE, "number-rows-repeated")
                .and_then(|n| n.trim().parse::<usize>().ok())
                .unwrap_or(1)
                .clamp(1, 10_000 - rows.len());
            // The row is counted once read; each other copy costs it again.
            let cost = Cost {
                cells: row.len().max(1),
                bytes: row.iter().map(datum_bytes).sum(),
            };
            let repeated = 1 + budget::take_chart(repeated - 1, cost);
            for _ in 0..repeated {
                rows.push(row.clone());
            }
        } else if child.name.ns == TABLE {
            collect_rows(child, rows, marks);
        }
    }
}

/// The values of a range, within what the charts of the document may
/// still read; the text they copy is counted too.
fn range_values<T>(address: &str, grid: &Grid, most: usize, of: fn(&Datum) -> T) -> Vec<T> {
    let cells = grid.cells(address, most.min(budget::chart_values_left()));
    let mut left = budget::bytes_left();
    let mut out = Vec::with_capacity(cells.len());
    for at in cells {
        let d = datum(&grid.rows, at);
        let bytes = datum_bytes(d);
        if bytes > left {
            break;
        }
        left -= bytes;
        out.push(of(d));
    }
    budget::spend_chart_values(out.len(), budget::bytes_left() - left);
    out
}

fn datum(grid: &[Vec<Datum>], (col, row): (usize, usize)) -> &Datum {
    grid.get(row)
        .and_then(|r| r.get(col))
        .unwrap_or(&Datum::Empty)
}

fn text_of(d: &Datum) -> String {
    match d {
        Datum::Text(t) => t.clone(),
        Datum::Number(n) => n.to_string(),
        Datum::Empty => String::new(),
    }
}

fn number_of(d: &Datum) -> Option<f64> {
    match d {
        Datum::Number(n) => Some(*n),
        Datum::Text(t) => t.trim().parse().ok(),
        Datum::Empty => None,
    }
}

fn title(e: Option<&Element>) -> Option<String> {
    let e = e?;
    let text: Vec<String> = e.children_named(TEXT, "p").map(Element::text).collect();
    Some(text.join("\n"))
}

/// The styles that a chart names while it is read.
struct Looks<'a> {
    styles: HashMap<&'a str, &'a Element>,
    reader: Reader,
    /// Those read, as many points may name one.
    read: RefCell<HashMap<&'a str, Arc<ChartLook>>>,
}

impl<'a> Looks<'a> {
    fn new(content: &'a Element, styles: Option<&'a Element>) -> Self {
        let own = content.child(OFFICE, "automatic-styles").into_iter();
        let own = own.flat_map(|e| e.children_named(STYLE, "style"));
        let own = own.filter_map(|e| Some((e.attr(STYLE, "name")?, e)));
        Self {
            // The first of a name wins.
            styles: own.collect::<Vec<_>>().into_iter().rev().collect(),
            reader: Reader::new(styles.into_iter().chain([content])),
            read: RefCell::default(),
        }
    }

    /// The look of a part of the chart: a plain one when it names no style.
    fn of(&self, part: Option<&Element>) -> Arc<ChartLook> {
        let named = part.and_then(|part| part.attr(CHART, "style-name"));
        let Some((name, style)) = named.and_then(|name| self.styles.get_key_value(name)) else {
            return Arc::default();
        };
        let read = || Arc::new(self.look(style));
        (self.read.borrow_mut().entry(name).or_insert_with(read)).clone()
    }

    fn look(&self, style: &Element) -> ChartLook {
        let name = |name| style.attr(STYLE, name).map(str::to_owned);
        ChartLook {
            chart: chart_properties(style),
            properties: self.reader.properties(style),
            number: name("data-style-name"),
            percentage: name("percentage-data-style-name"),
        }
    }

    /// The look of an axis and of its parts.
    fn axis(&self, axis: &Element) -> AxisLook {
        let grid = |class| {
            let mut grids = axis.children_named(CHART, "grid");
            let own = grids.find(|e| e.attr(CHART, "class").unwrap_or("major") == class);
            own.map(|e| (*self.of(Some(e))).clone())
        };
        AxisLook {
            axis: (*self.of(Some(axis))).clone(),
            title: (*self.of(axis.child(CHART, "title"))).clone(),
            major: grid("major"),
            minor: grid("minor"),
        }
    }

    /// Whether the series of a plot are the rows of its cells.
    fn plots_rows(&self, plot: &Element) -> bool {
        let style = (plot.attr(CHART, "style-name")).and_then(|name| self.styles.get(name));
        let own = style.and_then(|style| style.child(STYLE, "chart-properties"));
        own.and_then(|own| own.attr(CHART, "series-source")) == Some("rows")
    }

    /// The cells that say how long the error bars of a style are.
    fn amounts(&self, errors: &Element, grid: &Grid) -> Option<[Vec<Option<f64>>; 2]> {
        let style = self.styles.get(errors.attr(CHART, "style-name")?)?;
        let own = style.child(STYLE, "chart-properties")?;
        let ends = ["error-upper-range", "error-lower-range"].map(|name| own.attr(CHART, name));
        let read = |range| range_values(range, grid, usize::MAX, number_of);
        let some = ends.iter().any(Option::is_some);
        some.then(|| ends.map(|range| range.map(read).unwrap_or_default()))
    }

    /// The look of a series, whose values are so many.
    fn series(&self, series: &Element, values: usize, grid: &Grid) -> SeriesLook {
        let trend = series.child(CHART, "regression-curve").map(|curve| {
            let caption = curve.child(CHART, "equation").map(|caption| TrendCaption {
                equation: caption.attr(CHART, "display-equation") != Some("false"),
                r_squared: caption.attr(CHART, "display-r-square") == Some("true"),
                look: self.of(Some(caption)),
            });
            (self.of(Some(curve)), caption)
        });
        let errors = series.children_named(CHART, "error-indicator");
        let errors = errors.take(2).map(|e| ErrorLook {
            along_x: e.attr(CHART, "dimension") == Some("x"),
            look: self.of(Some(e)),
            amounts: self.amounts(e, grid),
        });
        // Each point, for as many as it is repeated.
        let mut points = Vec::new();
        for point in series.children_named(CHART, "data-point") {
            let repeated = point.attr(CHART, "repeated");
            let count = repeated.and_then(|n| n.parse().ok()).unwrap_or(1);
            let left = values.saturating_sub(points.len());
            points.extend(std::iter::repeat_n(self.of(Some(point)), left.min(count)));
        }
        SeriesLook {
            series: self.of(Some(series)),
            second_axis: series.attr(CHART, "attached-axis") == Some("secondary-y"),
            trend,
            errors: errors.collect(),
            points,
        }
    }
}

/// The `style:chart-properties` of a style that are read.
fn chart_properties(style: &Element) -> Vec<(&'static str, String)> {
    let own = style.child(STYLE, "chart-properties");
    let read = |own: &Element| {
        let value = |name: &&'static str| {
            let (prefix, local) = name.split_once(':')?;
            let space = if prefix == "style" { STYLE } else { CHART };
            Some((*name, own.attr(space, local)?.to_owned()))
        };
        PROPERTIES.iter().filter_map(value).collect()
    };
    own.map(read).unwrap_or_default()
}

/// The color of a series or of a point: that of its fill, or of its line.
fn color_of(look: &ChartLook) -> Option<Color> {
    let graphic = &look.properties.graphic;
    graphic.fill_color.or(graphic.stroke_color)
}

/// Reads the `content.xml` of a chart object, with its `styles.xml` when it
/// has one.
pub(crate) fn read_chart(
    content: &str,
    styles: Option<&str>,
) -> Result<Option<ChartDocument>, OdfError> {
    let root = parse(content)?;
    let Some(chart) = root
        .child(OFFICE, "body")
        .and_then(|b| b.child(OFFICE, "chart"))
        .and_then(|c| c.child(CHART, "chart"))
    else {
        return Ok(None);
    };
    let styles = styles.and_then(|styles| parse(styles).ok());
    let read = Looks::new(&root, styles.as_ref());
    let class = |c: Option<&str>| c.map(|c| c.rsplit(':').next().unwrap_or(c).to_owned());
    let legend = chart.child(CHART, "legend");
    let mut out = ChartDocument {
        class: class(chart.attr(CHART, "class")).unwrap_or_else(|| "bar".into()),
        width: chart.attr(SVG, "width").and_then(Length::parse),
        height: chart.attr(SVG, "height").and_then(Length::parse),
        title: title(chart.child(CHART, "title")),
        legend: legend.map(|l| l.attr(CHART, "legend-position").unwrap_or("end").to_owned()),
        ..ChartDocument::default()
    };
    let place = |name| legend?.attr(SVG, name).and_then(Length::parse);
    let mut looks = ChartLooks {
        chart: (*read.of(Some(chart))).clone(),
        title: (*read.of(chart.child(CHART, "title"))).clone(),
        legend: (*read.of(legend)).clone(),
        legend_at: place("x").zip(place("y")),
        ..ChartLooks::default()
    };
    let own = root.child(OFFICE, "automatic-styles");
    let common = styles.as_ref().and_then(|e| e.child(OFFICE, "styles"));
    for e in own.into_iter().chain(common).flat_map(Element::elements) {
        if let Some(number) = crate::data_style::read(e) {
            looks.numbers.push(number);
        } else if let Some(dash) = crate::draw::stroke_dash(e) {
            looks.dashes.push(dash);
        } else if let Some(gradient) = crate::draw::gradient(e) {
            looks.gradients.push(gradient);
        } else if let Some(image) = crate::draw::fill_image(e)
            && looks.fill_images.len() < MAX_IMAGES
        {
            looks.fill_images.push(image);
        }
    }
    let Some(plot) = chart.child(CHART, "plot-area") else {
        out.looks = Some(looks);
        return Ok(Some(out));
    };
    let own = read.of(Some(plot));
    let flag = |name| own.property(name) == Some("true");
    out.horizontal = flag("chart:vertical");
    out.stacked = flag("chart:stacked");
    out.percentage = flag("chart:percentage");
    out.three_d = flag("chart:three-dimensional")
        || plot.attr(DR3D_NS, "projection").is_some()
        || plot.child(DR3D_NS, "light").is_some();
    out.cylinder = own.property("chart:solid-type") == Some("cylinder");
    let others = own
        .chart
        .iter()
        .filter(|(name, _)| !OF_CHART.contains(name));
    looks.plot = others.cloned().collect();
    looks.wall = (*read.of(plot.child(CHART, "wall"))).clone();
    let table = chart.child(TABLE, "table");
    let mut grid = table.map(grid).unwrap_or_default();
    grid.across = read.plots_rows(plot);
    let mut values_axis = false;
    for axis in plot.children_named(CHART, "axis") {
        let dimension = axis.attr(CHART, "dimension");
        let second = axis
            .attr(CHART, "name")
            .is_some_and(|name| name.starts_with("secondary"));
        let t = title(axis.child(CHART, "title"));
        if dimension == Some("x") && !second {
            out.x_title = t;
            looks.x = read.axis(axis);
            if let Some(categories) = axis
                .child(CHART, "categories")
                .and_then(|c| c.attr(TABLE, "cell-range-address"))
            {
                out.categories = range_values(categories, &grid, usize::MAX, text_of);
                out.category_cells = on_sheet(Some(categories));
            }
        } else if dimension == Some("y") && !second && !values_axis {
            values_axis = true;
            out.y_title = t;
            looks.y = read.axis(axis);
        } else if dimension == Some("y") && looks.y2.is_none() {
            looks.y2 = Some((read.axis(axis), t));
        }
    }
    let bubbles = out.class == "bubble";
    // The values along x of the first series are those of the series that
    // have none.
    let mut shared_x: Option<&str> = None;
    for series in plot.children_named(CHART, "series").take(MAX_SERIES) {
        let numbers =
            |address: Option<&str>| address.map(|a| range_values(a, &grid, usize::MAX, number_of));
        let own = series.attr(CHART, "values-cell-range-address");
        let values = numbers(own).unwrap_or_default();
        let label = series.attr(CHART, "label-cell-address");
        let name = label
            .and_then(|a| range_values(a, &grid, 1, text_of).into_iter().next())
            .unwrap_or_default();
        let mut domains = series
            .children_named(CHART, "domain")
            .filter_map(|d| d.attr(TABLE, "cell-range-address"));
        // The domains of a bubble chart are its values along y and then
        // along x, and its values are the sizes.
        let y = bubbles.then(|| domains.next()).flatten();
        let x = domains.next();
        shared_x = shared_x.or(x);
        let x_values = numbers(x.or(shared_x));
        let (values, sizes) = match numbers(y) {
            Some(y) => (y, Some(values)),
            None => (values, None),
        };
        let (y, size) = if sizes.is_some() {
            (y, own)
        } else {
            (own, None)
        };
        let cells = SeriesCells {
            name: on_sheet(label),
            values: on_sheet(y),
            x_values: on_sheet(x),
            sizes: on_sheet(size),
        };
        let look = read.series(series, values.len(), &grid);
        // LibreOffice keeps the solid type on each series as well.
        out.cylinder |= look.series.property("chart:solid-type") == Some("cylinder");
        // The colors of the points, when one has its own.
        let mut points: Vec<_> = look.points.iter().map(|look| color_of(look)).collect();
        if points.iter().all(Option::is_none) {
            points.clear();
        }
        out.series.push(ChartSeries {
            name,
            class: class(series.attr(CHART, "class")).filter(|c| *c != out.class),
            values,
            x_values,
            sizes,
            color: color_of(&look.series),
            points,
            look: Some(look),
            cells,
        });
    }
    // The chart has a value of each series for each category.
    let rows = out.series.iter().map(|series| series.values.len());
    let rows = rows.max().unwrap_or(0).max(out.categories.len());
    let kept = take_series(rows, out.series.iter().map(|series| series.values.len()));
    out.series.truncate(kept);
    // Charts with no ranges keep their data in the order of the table:
    // names in the first row, categories in the first column.
    let grid = &grid.rows;
    if out.series.is_empty() && grid.len() > 1 {
        let columns = grid.iter().map(Vec::len).max().unwrap_or(0);
        let columns = 1 + take_series(
            grid.len(),
            std::iter::repeat_n(0, columns.saturating_sub(1)),
        );
        out.categories = grid
            .iter()
            .skip(1)
            .map(|r| text_of(r.first().unwrap_or(&Datum::Empty)))
            .collect();
        for col in 1..columns {
            out.series.push(ChartSeries {
                name: text_of(datum(grid, (col, 0))),
                values: (1..grid.len())
                    .map(|r| number_of(datum(grid, (col, r))))
                    .collect(),
                ..ChartSeries::default()
            });
        }
    }
    out.looks = Some(looks);
    Ok(Some(out))
}

/// How many series of a length the charts of the document may still have,
/// given how many values of each were read, which `range_values` counted.
fn take_series(rows: usize, read: impl Iterator<Item = usize>) -> usize {
    let most = budget::chart_values_left();
    let mut left = most;
    let mut taken = 0;
    for read in read {
        let Some(rest) = left.checked_sub(rows.saturating_sub(read)) else {
            break;
        };
        left = rest;
        taken += 1;
    }
    budget::spend_chart_values(most - left, 0);
    taken
}

const DR3D_NS: &str = "urn:oasis:names:tc:opendocument:xmlns:dr3d:1.0";

fn root(w: &mut Writer, name: &'static str) {
    w.start(name)
        .attr("xmlns:office", OFFICE)
        .attr("xmlns:style", STYLE)
        .attr("xmlns:text", TEXT)
        .attr("xmlns:table", TABLE)
        .attr("xmlns:draw", DRAW)
        .attr("xmlns:fo", crate::ns::FO)
        .attr("xmlns:svg", SVG)
        .attr("xmlns:xlink", crate::ns::XLINK)
        .attr("xmlns:chart", CHART)
        .attr("xmlns:number", crate::ns::NUMBER)
        .attr("xmlns:desk", DESK)
        .attr("office:version", VERSION);
}

/// Writes which cells of a sheet a cell of the data table is the first of, as
/// LibreOffice does.
fn write_mark(w: &mut Writer, mark: Option<String>) {
    if let Some(mark) = mark {
        w.start("draw:g");
        w.text_element("svg:desc", &mark);
        w.end();
    }
}

/// Whether a series shows cells of a sheet in all that it draws.
fn shows_cells(series: &ChartSeries) -> bool {
    let own = &series.cells;
    let all = |values: &Option<_>, cells: &[_]| values.is_none() || !cells.is_empty();
    !own.values.is_empty() && all(&series.x_values, &own.x_values) && all(&series.sizes, &own.sizes)
}

fn text_cell(w: &mut Writer, text: &str, mark: Option<String>) {
    w.start("table:table-cell")
        .attr("office:value-type", "string");
    w.text_element("text:p", text);
    write_mark(w, mark);
    w.end();
}

fn number_cell(w: &mut Writer, value: Option<f64>, mark: Option<String>) {
    w.start("table:table-cell");
    if let Some(v) = value {
        w.attr("office:value-type", "float")
            .attr("office:value", &v.to_string());
        w.text_element("text:p", &v.to_string());
    }
    write_mark(w, mark);
    w.end();
}

/// Writes a style of a chart.
fn write_look(w: &mut Writer, name: &str, look: &ChartLook) {
    w.start("style:style")
        .attr("style:name", name)
        .attr("style:family", "chart");
    w.attr_opt("style:data-style-name", look.number.as_deref());
    w.attr_opt(
        "style:percentage-data-style-name",
        look.percentage.as_deref(),
    );
    if !look.chart.is_empty() {
        w.start("style:chart-properties");
        for (name, value) in &look.chart {
            w.attr(name, value);
        }
        w.end();
    }
    crate::write::write_properties(w, &look.properties);
    w.end();
}

/// The name of the style of an axis and of its parts: `x`, `y` or `y2`,
/// and the part.
fn axis_looks<'a>(name: &str, axis: &'a AxisLook) -> Vec<(String, &'a ChartLook)> {
    let mut out = vec![
        (name.to_owned(), &axis.axis),
        (format!("{name}-title"), &axis.title),
    ];
    out.extend(axis.major.iter().map(|m| (format!("{name}-major"), m)));
    out.extend(axis.minor.iter().map(|m| (format!("{name}-minor"), m)));
    out
}

/// The fonts that the looks of a chart name.
fn fonts(chart: &ChartDocument) -> BTreeSet<&str> {
    let looks = chart.looks.iter().flat_map(|looks| {
        let axes = [
            Some(&looks.x),
            Some(&looks.y),
            looks.y2.as_ref().map(|y| &y.0),
        ];
        let axes = axes.into_iter().flatten();
        [&looks.chart, &looks.title, &looks.legend]
            .into_iter()
            .chain(axes.flat_map(|axis| [&axis.axis, &axis.title]))
    });
    let series = chart.series.iter().filter_map(|s| s.look.as_ref());
    let series = series.flat_map(|look| {
        let caption = look
            .trend
            .iter()
            .filter_map(|(_, caption)| caption.as_ref());
        std::iter::once(&*look.series)
            .chain(caption.map(|caption| &*caption.look))
            .chain(look.points.iter().map(|point| &**point))
    });
    looks
        .chain(series)
        .filter_map(|look| look.properties.text.font_family.as_deref())
        .collect()
}

/// Writes a title of a chart or of an axis, which names its style.
fn write_title(w: &mut Writer, text: &str, style: Option<&str>) {
    w.start("chart:title");
    w.attr_opt("chart:style-name", style);
    w.text_element("text:p", text);
    w.end();
}

/// Writes an axis; `categories` is the range of their names.
fn write_axis(
    w: &mut Writer,
    (dimension, name, style): (&str, &str, &str),
    look: Option<&AxisLook>,
    title: Option<&str>,
    categories: Option<&str>,
) {
    w.start("chart:axis")
        .attr("chart:dimension", dimension)
        .attr("chart:name", name);
    w.attr_opt("chart:style-name", look.map(|_| style));
    if let Some(title) = title {
        let own = look.map(|_| format!("{style}-title"));
        write_title(w, title, own.as_deref());
    }
    if let Some(range) = categories {
        w.start("chart:categories")
            .attr("table:cell-range-address", range)
            .end();
    }
    match look {
        Some(look) => {
            for (class, grid) in [("major", &look.major), ("minor", &look.minor)] {
                if grid.is_some() {
                    w.start("chart:grid")
                        .attr("chart:style-name", &format!("{style}-{class}"))
                        .attr("chart:class", class)
                        .end();
                }
            }
        }
        None if dimension == "y" => {
            w.start("chart:grid").attr("chart:class", "major").end();
        }
        None => {}
    }
    w.end();
}

/// Where the table of a chart has what a series shows, by column.
struct Places {
    x: Option<usize>,
    sizes: Option<usize>,
    values: usize,
    /// How far its error bars go up and down, for each of them.
    errors: Vec<Option<[usize; 2]>>,
}

/// A column of the table of a chart.
struct Column<'a> {
    name: String,
    values: &'a [Option<f64>],
    /// The cells of a sheet that have the name and the values.
    cells: [&'a [CellRange]; 2],
}

/// The columns of the table of a chart after that of the categories, and where
/// the series have theirs.
fn columns(chart: &ChartDocument) -> (Vec<Column<'_>>, Vec<Places>) {
    let mut table: Vec<Column<'_>> = Vec::new();
    let mut places = Vec::new();
    for s in &chart.series {
        let mut add = |what: &str, values, cells| {
            let name = format!("{}{what}", s.name);
            table.push(Column {
                name,
                values,
                cells,
            });
            table.len()
        };
        let own = &s.cells;
        places.push(Places {
            x: (s.x_values.as_ref()).map(|x| add(" X", x, [&[], &own.x_values])),
            values: add("", &s.values, [&own.name, &own.values]),
            sizes: (s.sizes.as_ref()).map(|sizes| add(" Size", sizes, [&[], &own.sizes])),
            errors: (s.look.iter().flat_map(|look| &look.errors))
                .map(|errors| {
                    let along = if errors.along_x { " X" } else { "" };
                    let [up, down] = errors.amounts.as_ref()?;
                    Some([
                        add(&format!("{along} +"), up, [&[], &[]]),
                        add(&format!("{along} −"), down, [&[], &[]]),
                    ])
                })
                .collect(),
        });
    }
    (table, places)
}

/// Writes the `content.xml` and `styles.xml` of a chart object.
pub(crate) fn write_chart(chart: &ChartDocument) -> (String, String) {
    let mut w = Writer::new();
    root(&mut w, "office:document-content");
    let looks = chart.looks.as_ref();
    // The table: names in the first row, categories in the first column, and
    // then what each series shows.
    let (table, places) = columns(chart);
    let rows = table.iter().map(|column| column.values.len()).max();
    let rows = rows.unwrap_or(0).max(chart.categories.len());
    let column = |col: usize| local_range((col, 1), (col, rows.max(1)));
    // A chart shows the cells of its sheet when each of its series does: other
    // programs take the data of all of them from one place.
    let linked = !chart.series.is_empty() && chart.series.iter().all(shows_cells);
    let on_sheet = |cells: &[CellRange]| linked.then(|| CellRange::addresses(cells));
    let of_column = |col: usize| {
        let cells = table
            .get(col - 1)
            .and_then(|column| on_sheet(column.cells[1]));
        cells.unwrap_or_else(|| column(col))
    };
    let fonts = fonts(chart);
    if !fonts.is_empty() {
        crate::write::font_faces(&mut w, &fonts);
    }
    w.start("office:automatic-styles");
    for number in looks.iter().flat_map(|looks| &looks.numbers) {
        crate::data_style::write(&mut w, number);
    }
    w.start("style:style")
        .attr("style:name", "pa")
        .attr("style:family", "chart");
    w.start("style:chart-properties");
    for (name, on) in [
        ("chart:vertical", chart.horizontal),
        ("chart:stacked", chart.stacked),
        ("chart:percentage", chart.percentage),
        ("chart:three-dimensional", chart.three_d),
    ] {
        if on {
            w.attr(name, "true");
        }
    }
    if chart.three_d && chart.cylinder {
        w.attr("chart:solid-type", "cylinder");
    }
    for (name, value) in looks.iter().flat_map(|looks| &looks.plot) {
        w.attr(name, value);
    }
    w.end().end();
    if let Some(looks) = looks {
        let mut named = vec![
            ("chart".to_owned(), &looks.chart),
            ("title".to_owned(), &looks.title),
            ("legend".to_owned(), &looks.legend),
            ("wall".to_owned(), &looks.wall),
        ];
        named.extend(axis_looks("x", &looks.x));
        named.extend(axis_looks("y", &looks.y));
        if let Some((axis, _)) = &looks.y2 {
            named.extend(axis_looks("y2", axis));
        }
        for (name, look) in named {
            write_look(&mut w, &name, look);
        }
    }
    for (i, (series, places)) in chart.series.iter().zip(&places).enumerate() {
        let name = format!("s{}", i + 1);
        if let Some(look) = &series.look {
            write_look(&mut w, &name, &look.series);
            if let Some((trend, caption)) = &look.trend {
                write_look(&mut w, &format!("{name}-trend"), trend);
                if let Some(caption) = caption {
                    write_look(&mut w, &format!("{name}-equation"), &caption.look);
                }
            }
            for (errors, cells) in look.errors.iter().zip(&places.errors) {
                let along = if errors.along_x { "x" } else { "y" };
                let mut own = (*errors.look).clone();
                if let Some([up, down]) = *cells {
                    own.chart.extend([
                        ("chart:error-upper-range", column(up)),
                        ("chart:error-lower-range", column(down)),
                    ]);
                }
                write_look(&mut w, &format!("{name}-errors-{along}"), &own);
            }
            for (at, point) in look.points.iter().enumerate() {
                write_look(&mut w, &format!("{name}-{}", at + 1), point);
            }
            continue;
        }
        let points = (1..).zip(&series.points);
        let points = points.map(|(at, color)| (format!("{name}-{at}"), *color));
        for (name, color) in std::iter::once((name.clone(), series.color)).chain(points) {
            w.start("style:style")
                .attr("style:name", &name)
                .attr("style:family", "chart");
            if let Some(color) = color {
                w.start("style:graphic-properties")
                    .attr("draw:fill", "solid")
                    .attr("draw:fill-color", &color.to_string())
                    .attr("svg:stroke-color", &color.to_string())
                    .end();
            }
            w.end();
        }
    }
    w.end();
    w.start("office:body").start("office:chart");
    w.start("chart:chart")
        .attr("chart:class", &format!("chart:{}", chart.class));
    if linked {
        // The data is that of the document around the chart.
        w.attr("xlink:href", "..").attr("xlink:type", "simple");
    }
    if let Some(width) = chart.width {
        w.attr("svg:width", &width.to_string());
    }
    if let Some(height) = chart.height {
        w.attr("svg:height", &height.to_string());
    }
    w.attr_opt("chart:style-name", looks.map(|_| "chart"));
    if let Some(title) = &chart.title {
        write_title(&mut w, title, looks.map(|_| "title"));
    }
    if let Some(position) = &chart.legend {
        w.start("chart:legend")
            .attr("chart:legend-position", position);
        if let Some((x, y)) = looks.and_then(|looks| looks.legend_at) {
            w.attr("svg:x", &x.to_string())
                .attr("svg:y", &y.to_string());
        }
        w.attr_opt("chart:style-name", looks.map(|_| "legend"));
        w.end();
    }
    w.start("chart:plot-area").attr("chart:style-name", "pa");
    if !linked {
        w.attr(
            "table:cell-range-address",
            &local_range((0, 0), (table.len(), rows)),
        )
        .attr("chart:data-source-has-labels", "both");
    }
    let categories = if linked {
        on_sheet(&chart.category_cells).filter(|cells| !cells.is_empty())
    } else {
        (rows > 0 && !chart.categories.is_empty()).then(|| local_range((0, 1), (0, rows)))
    };
    write_axis(
        &mut w,
        ("x", "primary-x", "x"),
        looks.map(|looks| &looks.x),
        chart.x_title.as_deref(),
        categories.as_deref(),
    );
    write_axis(
        &mut w,
        ("y", "primary-y", "y"),
        looks.map(|looks| &looks.y),
        chart.y_title.as_deref(),
        None,
    );
    if let Some((axis, title)) = looks.and_then(|looks| looks.y2.as_ref()) {
        let names = ("y", "secondary-y", "y2");
        write_axis(&mut w, names, Some(axis), title.as_deref(), None);
    }
    for (i, (s, places)) in chart.series.iter().zip(&places).enumerate() {
        w.start("chart:series")
            .attr("chart:style-name", &format!("s{}", i + 1))
            .attr(
                "chart:values-cell-range-address",
                &of_column(places.sizes.unwrap_or(places.values)),
            );
        let label = if linked {
            on_sheet(&s.cells.name).filter(|cells| !cells.is_empty())
        } else {
            Some(local_range((places.values, 0), (places.values, 0)))
        };
        w.attr_opt("chart:label-cell-address", label.as_deref());
        if let Some(class) = &s.class {
            w.attr("chart:class", &format!("chart:{class}"));
        }
        let look = s.look.as_ref();
        if look.is_some_and(|look| look.second_axis) {
            w.attr("chart:attached-axis", "secondary-y");
        }
        // Those of a bubble chart are its values along y and then along x.
        let y = places.sizes.map(|_| places.values);
        for domain in y.into_iter().chain(places.x) {
            w.start("chart:domain")
                .attr("table:cell-range-address", &of_column(domain))
                .end();
        }
        let name = format!("s{}", i + 1);
        if let Some((_, caption)) = look.and_then(|look| look.trend.as_ref()) {
            w.start("chart:regression-curve")
                .attr("chart:style-name", &format!("{name}-trend"));
            if let Some(caption) = caption {
                let flag = |on| if on { "true" } else { "false" };
                w.start("chart:equation")
                    .attr("chart:style-name", &format!("{name}-equation"))
                    .attr("chart:display-equation", flag(caption.equation))
                    .attr("chart:display-r-square", flag(caption.r_squared))
                    .end();
            }
            w.end();
        }
        for errors in look.iter().flat_map(|look| &look.errors) {
            let along = if errors.along_x { "x" } else { "y" };
            w.start("chart:error-indicator")
                .attr("chart:style-name", &format!("{name}-errors-{along}"))
                .attr("chart:dimension", along)
                .end();
        }
        for at in 0..look.map_or(s.points.len(), |look| look.points.len()) {
            w.start("chart:data-point")
                .attr("chart:style-name", &format!("{name}-{}", at + 1))
                .end();
        }
        w.end();
    }
    if looks.is_some() {
        w.start("chart:wall").attr("chart:style-name", "wall").end();
    }
    w.end();
    w.start("table:table").attr("table:name", LOCAL_TABLE);
    w.start("table:table-header-columns");
    w.start("table:table-column").end();
    w.end();
    w.start("table:table-columns");
    w.start("table:table-column")
        .attr(
            "table:number-columns-repeated",
            &table.len().max(1).to_string(),
        )
        .end();
    w.end();
    w.start("table:table-header-rows");
    w.start("table:table-row");
    // The first cell of those of a sheet says which they are.
    let mark = |cells: &[CellRange], row: usize| {
        let first = linked && row == 0 && !cells.is_empty();
        first.then(|| CellRange::addresses(cells))
    };
    text_cell(&mut w, "", None);
    for column in &table {
        text_cell(&mut w, &column.name, mark(column.cells[0], 0));
    }
    w.end();
    w.end();
    w.start("table:table-rows");
    for r in 0..rows {
        w.start("table:table-row");
        let name = chart.categories.get(r).map_or("", String::as_str);
        text_cell(&mut w, name, mark(&chart.category_cells, r));
        for column in &table {
            let value = column.values.get(r).copied().flatten();
            number_cell(&mut w, value, mark(column.cells[1], r));
        }
        w.end();
    }
    w.end();
    w.end();
    w.end().end().end().end();
    let content = w.finish();
    let mut w = Writer::new();
    root(&mut w, "office:document-styles");
    w.start("office:styles");
    if let Some(looks) = looks {
        for gradient in &looks.gradients {
            crate::draw::write_gradient(&mut w, gradient);
        }
        for dash in &looks.dashes {
            crate::draw::write_stroke_dash(&mut w, dash);
        }
        for image in &looks.fill_images {
            crate::draw::write_fill_image(&mut w, image);
        }
    }
    w.end();
    w.end();
    (content, w.finish())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A chart written and read, without its looks.
    fn read_again(chart: &ChartDocument) -> ChartDocument {
        let (content, styles) = write_chart(chart);
        let mut read = read_chart(&content, Some(&styles)).unwrap().unwrap();
        read.looks = None;
        for series in &mut read.series {
            series.look = None;
        }
        read
    }

    #[test]
    fn charts_survive_the_trip() {
        let chart = ChartDocument {
            class: "bar".into(),
            title: Some("Vendas".into()),
            legend: Some("end".into()),
            stacked: true,
            categories: vec!["Jan".into(), "Fev".into()],
            series: vec![
                ChartSeries {
                    name: "Norte".into(),
                    values: vec![Some(1.0), Some(2.5)],
                    color: Some(Color { r: 255, g: 0, b: 0 }),
                    points: vec![None, Some(Color { r: 0, g: 0, b: 255 })],
                    ..ChartSeries::default()
                },
                ChartSeries {
                    name: "Sul".into(),
                    values: vec![None, Some(4.0)],
                    x_values: Some(vec![Some(1.0), Some(2.0)]),
                    ..ChartSeries::default()
                },
            ],
            ..ChartDocument::default()
        };
        assert_eq!(read_again(&chart), chart);
        assert_eq!(column_name(27), "AB");
        assert_eq!(cell_ref("$AB$3"), Some((27, 2)));
    }

    /// A chart as LibreOffice keeps one of the cells of a sheet, whose series
    /// are the columns of the cells or their rows.
    fn of_a_sheet(source: &str, table: &str, plot: &str) -> ChartDocument {
        let content = format!(
            r#"<office:document-content xmlns:office="{OFFICE}" xmlns:chart="{CHART}" xmlns:style="{STYLE}" xmlns:draw="{DRAW}" xmlns:svg="{SVG}" xmlns:table="{TABLE}" xmlns:text="{TEXT}"><office:automatic-styles><style:style style:name="ch2" style:family="chart"><style:chart-properties {source}/></style:style></office:automatic-styles><office:body><office:chart><chart:chart chart:class="chart:bar"><chart:plot-area chart:style-name="ch2">{plot}</chart:plot-area><table:table table:name="local-table">{table}</table:table></chart:chart></office:chart></office:body></office:document-content>"#
        );
        read_chart(&content, None).unwrap().unwrap()
    }

    #[test]
    fn b_357_the_cells_of_a_sheet_are_found_in_the_table_of_the_chart() {
        let cell = |text: &str, mark: &str| {
            let mark = match mark {
                "" => String::new(),
                mark => format!("<draw:g><svg:desc>{mark}</svg:desc></draw:g>"),
            };
            match text.parse::<f64>() {
                Ok(n) => format!(
                    r#"<table:table-cell office:value-type="float" office:value="{n}">{mark}</table:table-cell>"#
                ),
                Err(_) => {
                    format!("<table:table-cell><text:p>{text}</text:p>{mark}</table:table-cell>")
                }
            }
        };
        let row = |cells: [(&str, &str); 3]| {
            let cells = cells.map(|(text, mark)| cell(text, mark)).concat();
            format!("<table:table-row>{cells}</table:table-row>")
        };
        let series = |cells: &str, label: &str| {
            format!(
                r#"<chart:series chart:values-cell-range-address="{cells}" chart:label-cell-address="{label}"/>"#
            )
        };
        let axis = |cells: &str| {
            format!(
                r#"<chart:axis chart:dimension="x"><chart:categories table:cell-range-address="{cells}"/></chart:axis>"#
            )
        };
        let texts = |texts: [&str; 2]| texts.map(str::to_owned).to_vec();
        let range = |start, end| {
            vec![CellRange {
                sheet: "It's".into(),
                start,
                end,
            }]
        };

        let table = [
            row([
                ("", ""),
                ("North", "'It''s'.C3:'It''s'.C3"),
                ("South", "'It''s'.D3:'It''s'.D3"),
            ]),
            row([
                ("Jan", "'It''s'.B4:'It''s'.B5"),
                ("1", "'It''s'.C4:'It''s'.C5"),
                ("2", "'It''s'.D4:'It''s'.D5"),
            ]),
            row([("Feb", ""), ("3", ""), ("4", "")]),
        ]
        .concat();
        let plot = [
            axis("'It''s'.B4:'It''s'.B5"),
            series("'It''s'.C4:'It''s'.C5", "'It''s'.C3:'It''s'.C3"),
            series("'It''s'.D4:'It''s'.D5", "'It''s'.D3:'It''s'.D3"),
        ]
        .concat();
        let chart = of_a_sheet("", &table, &plot);
        assert_eq!(chart.categories, texts(["Jan", "Feb"]));
        assert_eq!(chart.category_cells, range((3, 1), (4, 1)));
        assert_eq!(chart.series[1].name, "South");
        assert_eq!(chart.series[1].values, [Some(2.0), Some(4.0)]);
        assert_eq!(chart.series[1].cells.name, range((2, 3), (2, 3)));
        assert_eq!(chart.series[1].cells.values, range((3, 3), (4, 3)));

        // Its table has the rows of the sheet as rows.
        let table = [
            row([("", ""), ("North", "'It''s'.C3:'It''s'.D3"), ("South", "")]),
            row([
                ("Jan", "'It''s'.B4:'It''s'.B4"),
                ("1", "'It''s'.C4:'It''s'.D4"),
                ("2", ""),
            ]),
            row([
                ("Feb", "'It''s'.B5:'It''s'.B5"),
                ("3", "'It''s'.C5:'It''s'.D5"),
                ("4", ""),
            ]),
        ]
        .concat();
        let plot = [
            axis("'It''s'.C3:'It''s'.D3"),
            series("'It''s'.C4:'It''s'.D4", "'It''s'.B4:'It''s'.B4"),
            series("'It''s'.C5:'It''s'.D5", "'It''s'.B5:'It''s'.B5"),
        ]
        .concat();
        let chart = of_a_sheet(r#"chart:series-source="rows""#, &table, &plot);
        assert_eq!(chart.categories, texts(["North", "South"]));
        assert_eq!(chart.series[1].name, "Feb");
        assert_eq!(chart.series[1].values, [Some(3.0), Some(4.0)]);
        assert_eq!(chart.series[1].cells.values, range((4, 2), (4, 3)));

        // An address past the longest is not read.
        let long = "'It''s'.C4:'It''s'.C5 ".repeat(MAX_ADDRESS / 20);
        let chart = of_a_sheet("", &table, &series(&long, ""));
        assert!(chart.series[0].values.is_empty());
        assert!(chart.series[0].cells.values.is_empty());
    }

    /// B-357: a short address of a sheet takes many times its bytes once read.
    #[test]
    fn b_357_the_cells_that_charts_name_have_a_limit() {
        let address = "S.A1 ".repeat(10_000);
        let series =
            format!(r#"<chart:series chart:values-cell-range-address="{address}"/>"#).repeat(200);
        budget::start_document();
        let chart = of_a_sheet("", "", &series);
        let named = chart
            .series
            .iter()
            .map(|s| s.cells.values.len())
            .sum::<usize>();
        let most = budget::MAX_DOCUMENT_BYTES / size_of::<CellRange>();
        assert!(named > most / 2 && named < most, "{named} of {most}");
        budget::start_document();
    }

    #[test]
    fn b_355_the_look_of_a_chart_is_read_from_both_its_streams() {
        // As LibreOffice writes it: what is as usual is left out, a dash and a
        // style have their places in styles.xml, and one point stands for
        // several.
        let root = format!(
            r#"xmlns:office="{OFFICE}" xmlns:chart="{CHART}" xmlns:style="{STYLE}" xmlns:draw="{DRAW}" xmlns:svg="{SVG}" xmlns:table="{TABLE}""#
        );
        let styles = format!(
            r#"<office:document-styles {root}><office:styles><draw:stroke-dash draw:name="Fine" draw:dots1="1" draw:dots1-length="100%"/></office:styles></office:document-styles>"#
        );
        let content = format!(
            r##"<office:document-content {root}><office:automatic-styles><style:style style:name="ch1" style:family="chart"><style:chart-properties chart:symbol-type="automatic"/></style:style><style:style style:name="ch2" style:family="chart"><style:chart-properties chart:link-data-style-to-source="true"/><style:graphic-properties draw:stroke="dash" draw:stroke-dash="Fine" svg:stroke-width="2pt" svg:stroke-color="#ff0000"/></style:style><style:style style:name="ch3" style:family="chart"><style:graphic-properties draw:fill-color="#00ff00"/></style:style></office:automatic-styles><office:body><office:chart><chart:chart chart:class="chart:bubble"><chart:plot-area chart:style-name="ch1"><chart:series chart:style-name="ch2" chart:values-cell-range-address="local-table.$C$1:.$C$3"><chart:domain table:cell-range-address="local-table.$B$1:.$B$3"/><chart:domain table:cell-range-address="local-table.$A$1:.$A$3"/><chart:data-point chart:repeated="2"/><chart:data-point chart:style-name="ch3" chart:repeated="9"/></chart:series></chart:plot-area><table:table table:name="local-table">{}</table:table></chart:chart></office:chart></office:body></office:document-content>"##,
            [[1, 4, 7], [2, 5, 8], [3, 6, 9]]
                .map(|row| {
                    let cell = |n| {
                        format!(
                            r#"<table:table-cell office:value-type="float" office:value="{n}"/>"#
                        )
                    };
                    format!(
                        "<table:table-row>{}</table:table-row>",
                        row.map(cell).concat()
                    )
                })
                .concat()
        );
        let chart = read_chart(&content, Some(&styles)).unwrap().unwrap();
        let looks = chart.looks.as_ref().unwrap();
        assert_eq!(looks.dashes[0].name, "Fine");
        assert_eq!(looks.plot, [("chart:symbol-type", "automatic".to_owned())]);
        let series = &chart.series[0];
        let numbers = |of: [f64; 3]| of.map(Some).to_vec();
        assert_eq!(series.x_values, Some(numbers([1.0, 2.0, 3.0])));
        assert_eq!(series.values, numbers([4.0, 5.0, 6.0]));
        assert_eq!(series.sizes, Some(numbers([7.0, 8.0, 9.0])));
        let look = series.look.as_ref().unwrap();
        let linked = look.series.property("chart:link-data-style-to-source");
        assert_eq!(linked, Some("true"));
        let line = &look.series.properties.graphic;
        assert_eq!(line.stroke_dash.as_deref(), Some("Fine"));
        assert_eq!(look.points.len(), 3);
        assert_eq!(series.points, [None, None, Color::parse("#00ff00")]);
    }

    #[test]
    fn b_086_cylinders_are_read_from_the_series_as_libreoffice_keeps_them() {
        let content = format!(
            r#"<office:document-content xmlns:office="{OFFICE}" xmlns:chart="{CHART}" xmlns:style="{STYLE}"><office:automatic-styles><style:style style:name="ch3" style:family="chart"><style:chart-properties chart:solid-type="cylinder"/></style:style></office:automatic-styles><office:body><office:chart><chart:chart chart:class="chart:bar"><chart:plot-area><chart:series chart:style-name="ch3"/></chart:plot-area></chart:chart></office:chart></office:body></office:document-content>"#
        );
        assert!(read_chart(&content, None).unwrap().unwrap().cylinder);
        // Written by Desk, on the plot area of a 3D chart, and read back.
        let chart = ChartDocument {
            class: "bar".into(),
            three_d: true,
            cylinder: true,
            ..ChartDocument::default()
        };
        let (content, _) = write_chart(&chart);
        assert!(content.contains(r#"chart:solid-type="cylinder""#));
        assert_eq!(read_again(&chart), chart);
    }

    /// The content of a chart with one series over `rows`, whose data
    /// table is `table`.
    fn chart_with(rows: &str, table: &str) -> String {
        format!(
            r#"<office:document-content xmlns:office="{OFFICE}" xmlns:chart="{CHART}" xmlns:table="{TABLE}" xmlns:text="{TEXT}"><office:body><office:chart><chart:chart chart:class="chart:bar"><chart:plot-area><chart:series chart:values-cell-range-address="local-table.$B$2:.$B${rows}"/></chart:plot-area><table:table table:name="local-table">{table}</table:table></chart:chart></office:chart></office:body></office:document-content>"#
        )
    }

    fn row(repeated: usize, value: f64) -> String {
        format!(
            r#"<table:table-row table:number-rows-repeated="{repeated}"><table:table-cell><text:p>x</text:p></table:table-cell><table:table-cell office:value-type="float" office:value="{value}"/></table:table-row>"#
        )
    }

    #[test]
    fn rows_written_once_for_several_are_read_as_several() {
        // Two rows the same, written as one with number-rows-repeated:
        // the rows after it moved up and the series lost a value (review
        // RV, batch 1).
        let header = row(1, 0.0);
        let content = chart_with("4", &format!("{header}{}{}", row(2, 1.0), row(1, 2.0)));
        let chart = read_chart(&content, None).unwrap().unwrap();
        assert_eq!(chart.series[0].values, [Some(1.0), Some(1.0), Some(2.0)]);
    }

    #[test]
    fn a_chart_that_repeats_its_cells_without_end_is_read_within_bounds() {
        // A row repeated 10,000 times of 1,024 cells, and a series over a
        // range far past the data: each was expanded in full, about ten
        // million cells from a few hundred bytes.
        let wide = r#"<table:table-row table:number-rows-repeated="10000"><table:table-cell table:number-columns-repeated="1024" office:value-type="float" office:value="1"/></table:table-row>"#;
        let content = chart_with("1048576", wide);
        let chart = read_chart(&content, None).unwrap().unwrap();
        assert!(chart.series[0].values.len() <= budget::MAX_CHART_CELLS);
        let grid = vec![vec![Datum::Empty; 3]; 2];
        assert_eq!(range("$A$1:$AMJ$1048576", &grid, 10).len(), 6);
        assert_eq!(range("$A$1:$AMJ$1048576", &grid, 4).len(), 4);
    }

    #[test]
    fn the_charts_of_a_document_share_what_they_may_read() {
        // Each chart could read a million cells, and a document can hold
        // a thousand charts (review of batch 1).
        let wide = r#"<table:table-row table:number-rows-repeated="10000"><table:table-cell table:number-columns-repeated="1024" office:value-type="float" office:value="1"/></table:table-row>"#;
        let content = chart_with("10000", wide);
        budget::start_document();
        let first = read_chart(&content, None).unwrap().unwrap();
        let second = read_chart(&content, None).unwrap().unwrap();
        assert!(!first.series[0].values.is_empty());
        assert!(second.series[0].values.len() <= 1);
    }

    #[test]
    fn a_large_chart_keeps_all_its_series() {
        // The ranges of the series spent the budget of the data table, so
        // a chart of 700 series over 1,000 rows lost series without a
        // word (review of batch 1).
        let cells = r#"<table:table-cell office:value-type="float" office:value="1"/>"#;
        let table = format!(
            r#"<table:table-row table:number-rows-repeated="1000">{}</table:table-row>"#,
            cells.repeat(700)
        );
        let series: String = (0..700)
            .map(|i| {
                let col = column_name(i);
                format!(r#"<chart:series chart:values-cell-range-address="local-table.${col}$1:.${col}$1000"/>"#)
            })
            .collect();
        let content = format!(
            r#"<office:document-content xmlns:office="{OFFICE}" xmlns:chart="{CHART}" xmlns:table="{TABLE}" xmlns:text="{TEXT}"><office:body><office:chart><chart:chart chart:class="chart:bar"><chart:plot-area>{series}</chart:plot-area><table:table table:name="local-table">{table}</table:table></chart:chart></office:chart></office:body></office:document-content>"#
        );
        budget::start_document();
        let chart = read_chart(&content, None).unwrap().unwrap();
        assert_eq!(chart.series.len(), 700);
        assert!(chart.series.iter().all(|s| s.values.len() == 1000));
    }

    #[test]
    fn the_values_read_are_counted_once() {
        // The values of the ranges were paid when read and again when the
        // series were counted, so that a chart within the limit lost series.
        let table = r#"<table:table-row table:number-rows-repeated="10000"><table:table-cell office:value-type="float" office:value="1"/></table:table-row>"#;
        let series =
            r#"<chart:series chart:values-cell-range-address="local-table.$A$1:.$A$10000"/>"#
                .repeat(600);
        let content = format!(
            r#"<office:document-content xmlns:office="{OFFICE}" xmlns:chart="{CHART}" xmlns:table="{TABLE}" xmlns:text="{TEXT}"><office:body><office:chart><chart:chart chart:class="chart:bar"><chart:plot-area>{series}</chart:plot-area><table:table table:name="local-table">{table}</table:table></chart:chart></office:chart></office:body></office:document-content>"#
        );
        budget::start_document();
        let chart = read_chart(&content, None).unwrap().unwrap();
        assert_eq!(chart.series.len(), 600);
        assert_eq!(
            budget::chart_values_left(),
            budget::MAX_CHART_VALUES - 600 * 10_000
        );
    }

    #[test]
    fn a_chart_of_few_values_does_not_grow() {
        // Each series has a value for each category once the chart opens, so
        // that a long one made as many of all the empty ones.
        let long = r#"<table:table-row table:number-rows-repeated="10000"><table:table-cell office:value-type="float" office:value="1"/></table:table-row>"#;
        let wide = r#"<table:table-row><table:table-cell table:number-columns-repeated="1024" office:value-type="float" office:value="1"/></table:table-row>"#;
        let ranges = format!(
            r#"<chart:series chart:values-cell-range-address="local-table.$A$1:.$A$10000"/>{}"#,
            "<chart:series/>".repeat(2000)
        );
        for (series, rows) in [
            (ranges, long.to_owned()),
            (String::new(), format!("{wide}{long}")),
        ] {
            let content = format!(
                r#"<office:document-content xmlns:office="{OFFICE}" xmlns:chart="{CHART}" xmlns:table="{TABLE}" xmlns:text="{TEXT}"><office:body><office:chart><chart:chart chart:class="chart:bar"><chart:plot-area>{series}</chart:plot-area><table:table table:name="local-table">{rows}</table:table></chart:chart></office:chart></office:body></office:document-content>"#
            );
            budget::start_document();
            let chart = read_chart(&content, None).unwrap().unwrap();
            let longest = chart.series.iter().map(|s| s.values.len()).max().unwrap();
            assert!(longest >= 9_999, "{longest}");
            assert!(chart.series.len() * longest <= budget::MAX_CHART_VALUES);
        }
    }

    #[test]
    fn a_cell_refused_ends_its_row() {
        // The cells after a refused one moved into its column: the
        // number of a series came out in the column of the text (review
        // of batch 1). Here the copies of the text cannot be paid for.
        budget::start_document();
        budget::take_table(
            1,
            Cost {
                cells: 0,
                bytes: budget::MAX_DOCUMENT_BYTES - 5,
            },
        );
        let row = r#"<table:table-row><table:table-cell table:number-columns-repeated="3"><text:p>xxxxxxxxxx</text:p></table:table-cell><table:table-cell office:value-type="float" office:value="5"/></table:table-row>"#;
        let content = chart_with("1", row).replace("$B$2:.$B$1", "$B$1:.$B$1");
        let chart = read_chart(&content, None).unwrap().unwrap();
        assert_eq!(chart.series[0].values, [None]);
    }
}

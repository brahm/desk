// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! A chart from its ODF object, as another program made it (B-355): its data
//! and its look.

use std::cell::{OnceCell, RefCell};
use std::collections::HashMap;

use desk_chart::{
    AxisId, BarShape, Chart, ChartCells, ChartData, ChartKind, ChartLine, ChartPart, ChartText,
    ChartTitle, ErrorAmount, ErrorBars, ErrorDirection, LabelPosition, NumberStyle, PointPlace,
    RADAR_OPACITY, RadarStyle, Scale, SeriesCells, SeriesFill, SeriesKind, SeriesStyle, Symbol,
    TickPlace, TrendKind, Trendline, darker,
};
use desk_model::Picture;
use desk_odf as odf;
use desk_table::{Border, CellFill, Format, LineStyle, Locale, Num, Rgba};

use super::data_styles::{self, DateForms};
use super::formats::rgba;
use super::objects::{image_mode, model_gradient};

/// What a chart takes from the document around it.
pub(super) struct Around<'a> {
    pub(super) locale: &'a Locale,
    /// The pictures, by their path in the folder of the chart.
    pub(super) picture: &'a dyn Fn(&str) -> Option<Picture>,
    /// The references of cells of its sheets.
    pub(super) cells: &'a dyn Fn(&odf::CellRange) -> Option<String>,
}

/// A chart of the model from ODF: what Desk wrote of it, or what the
/// standard keeps.
pub(super) fn import_chart(
    desk: Option<&str>,
    odf_chart: Option<&odf::ChartDocument>,
    around: &Around<'_>,
) -> Option<Chart> {
    // What Desk wrote, when its data has a value for each row and column.
    if let Some(chart) = desk
        .and_then(|d| serde_json::from_str::<Chart>(d).ok())
        .filter(|c| c.data.is_consistent())
    {
        let mut chart = chart;
        chart.upgrade();
        return Some(chart);
    }
    let source = odf_chart?;
    let mut chart = Chart::new(kind_of(source));
    data(&mut chart, source);
    if let Some(cells) = cells(&chart, source, around.cells) {
        if chart.series_in_rows {
            chart.data = turned(chart.data);
            chart.series_in_rows = false;
        }
        chart.cells = Some(cells);
    }
    if source.cylinder && chart.kind.has_bars() {
        chart.scene.bar_shape = BarShape::Cylinder;
    }
    chart.three_d = source.three_d && chart.kind.has_3d();
    match source.class.as_str() {
        "radar" => chart.radar.style = RadarStyle::Line,
        "filled-radar" => chart.radar.style = RadarStyle::AreaAndLine,
        _ => {}
    }
    chart.legend = source.legend.is_some();
    if source.percentage && chart.kind.is_stacked() {
        chart.value_axis.scale = Scale::Percent;
    }
    let titles = [
        (ChartTitle::Chart, &source.title),
        (ChartTitle::CategoryAxis, &source.x_title),
        (ChartTitle::ValueAxis, &source.y_title),
    ];
    for (title, text) in titles {
        chart.set_title(title, text.as_deref().unwrap_or_default());
    }
    let none = odf::ChartLooks::default();
    let looks = source.looks.as_ref().unwrap_or(&none);
    let mut reading = Reading {
        looks,
        locale: around.locale,
        numbers: looks.numbers.iter().map(|own| (&*own.name, own)).collect(),
        dashes: looks.dashes.iter().map(|own| (&*own.name, own)).collect(),
        gradients: looks
            .gradients
            .iter()
            .map(|own| (&*own.name, own))
            .collect(),
        images: (looks.fill_images.iter())
            .map(|own| (&*own.name, &*own.href))
            .collect(),
        picture: around.picture,
        formats: RefCell::default(),
        forms: OnceCell::new(),
        chart: &mut chart,
    };
    reading.whole();
    reading.axes();
    if source.series.is_empty() {
    } else if reading.chart.kind.is_round() {
        reading.slices(source);
    } else {
        reading.all_series(source);
    }
    Some(chart)
}

/// What a chart draws.
fn kind_of(source: &odf::ChartDocument) -> ChartKind {
    let stacked = source.stacked || source.percentage;
    let looks = source.series.iter().filter_map(|s| s.look.as_ref());
    let mixed = matches!(source.class.as_str(), "bar" | "line" | "area")
        && source.series.iter().any(|s| s.class.is_some());
    match (source.class.as_str(), source.horizontal, stacked) {
        ("bar" | "line" | "area", false, _) if looks.clone().any(|look| look.second_axis) => {
            ChartKind::TwoAxis
        }
        (_, false, _) if mixed => ChartKind::Mixed,
        ("bar", false, true) => ChartKind::StackedColumn,
        ("bar", true, false) => ChartKind::Bar,
        ("bar", true, true) => ChartKind::StackedBar,
        ("line", ..) => ChartKind::Line,
        ("area", _, false) => ChartKind::Area,
        ("area", _, true) => ChartKind::StackedArea,
        ("circle", ..) => ChartKind::Pie,
        ("ring", ..) => ChartKind::Donut,
        ("radar" | "filled-radar", ..) => ChartKind::Radar,
        ("scatter", ..) => ChartKind::Scatter,
        ("bubble", ..) => ChartKind::Bubble,
        _ => ChartKind::Column,
    }
}

/// Gives a chart its data, with a series in each column.
fn data(chart: &mut Chart, source: &odf::ChartDocument) {
    let categories = source
        .series
        .iter()
        .map(|s| s.values.len())
        .max()
        .unwrap_or(0)
        .max(source.categories.len());
    let category = |i: usize| {
        let own = source.categories.get(i).cloned();
        own.unwrap_or_else(|| (i + 1).to_string())
    };
    let mut data = ChartData {
        rows: (0..categories).map(category).collect(),
        cols: Vec::new(),
        values: vec![Vec::new(); categories],
        formats: Vec::new(),
    };
    let mut push = |name: String, values: &[Option<f64>]| {
        data.cols.push(name);
        for (i, row) in data.values.iter_mut().enumerate() {
            row.push(values.get(i).copied().flatten().map(Num));
        }
    };
    // One column with the values along x is of all the series.
    let x = source.series.first().and_then(|s| s.x_values.as_ref());
    chart.share_x = chart.kind.has_x_values()
        && x.is_some()
        && source.series.len() > 1
        && source.series.iter().all(|s| s.x_values.as_ref() == x);
    for (i, s) in source.series.iter().enumerate() {
        if chart.kind.has_x_values() && (i == 0 || !chart.share_x) {
            let counted = || (1..=s.values.len()).map(|i| Some(i as f64)).collect();
            push(
                format!("{} X", s.name),
                &s.x_values.clone().unwrap_or_else(counted),
            );
        }
        push(s.name.clone(), &s.values);
        if chart.kind == ChartKind::Bubble {
            push(s.name.clone(), s.sizes.as_deref().unwrap_or(&s.values));
        }
    }
    chart.data = data;
    // Each slice is a series of Desk, and a category of ODF.
    chart.series_in_rows = chart.kind.is_round();
    chart.series.clear();
}

/// The most slices of a pie that show cells, each of which is a series.
const MOST_SLICES: usize = 1000;

/// The cells of the sheets that a chart shows, in the order of its data (B-357):
/// none when it has data of its own, or shows cells of no table.
fn cells(
    chart: &Chart,
    source: &odf::ChartDocument,
    reference: &dyn Fn(&odf::CellRange) -> Option<String>,
) -> Option<ChartCells> {
    if source.series.is_empty() || source.series.iter().any(|s| s.cells.values.is_empty()) {
        return None;
    }
    let all = |ranges: &[odf::CellRange]| ranges.iter().map(reference).collect::<Option<Vec<_>>>();
    // A name is that of one range.
    let name = |ranges: &[odf::CellRange]| match ranges.first() {
        Some(first) => reference(first).map(Some),
        None => Some(None),
    };
    if chart.kind.is_round() {
        let slices = chart.series_count();
        if slices > MOST_SLICES {
            return None;
        }
        // Up to the first cell that is not there.
        let each = |ranges| {
            one_by_one(ranges)
                .take(slices)
                .map_while(|cell| reference(&cell))
        };
        let names = each(&source.category_cells).map(Some);
        let names = names.chain(std::iter::repeat(None)).take(slices);
        let slice = |name| SeriesCells {
            name,
            values: Vec::new(),
        };
        let mut series: Vec<SeriesCells> = names.map(slice).collect();
        for own in &source.series {
            let cells = each(&own.cells.values);
            for (slice, cell) in series.iter_mut().zip(cells) {
                slice.values.push(cell);
            }
        }
        let categories = source.series.iter().map(|own| name(&own.cells.name));
        let categories = categories.collect::<Option<Vec<_>>>()?;
        return Some(ChartCells {
            // Those of a pie with one series or of a donut with rings that all
            // have a name.
            categories: categories
                .into_iter()
                .collect::<Option<_>>()
                .unwrap_or_default(),
            series,
        });
    }
    let mut series = Vec::new();
    let mut push = |name: Option<String>, values: Vec<String>| {
        series.push(SeriesCells { name, values });
    };
    // Those along x of the first series are of the series that have none.
    let shared = source.series.iter().map(|s| &s.cells.x_values);
    let shared = shared.clone().find(|x| !x.is_empty());
    for (i, s) in source.series.iter().enumerate() {
        if chart.kind.has_x_values() && (i == 0 || !chart.share_x) {
            let own = Some(&s.cells.x_values).filter(|x| !x.is_empty());
            // A series with none counts its points.
            push(None, all(own.or(shared).map_or(&[], Vec::as_slice))?);
        }
        push(name(&s.cells.name)?, all(&s.cells.values)?);
        if chart.kind == ChartKind::Bubble {
            push(name(&s.cells.name)?, all(&s.cells.sizes)?);
        }
    }
    let categories = if chart.kind.has_x_values() {
        Vec::new()
    } else {
        all(&source.category_cells)?
    };
    Some(ChartCells { categories, series })
}

/// Each cell of some ranges, by rows.
fn one_by_one(ranges: &[odf::CellRange]) -> impl Iterator<Item = odf::CellRange> {
    ranges.iter().flat_map(|range| {
        let columns = range.start.1..=range.end.1;
        let rows = range.start.0..=range.end.0;
        rows.flat_map(move |row| columns.clone().map(move |col| (row, col)))
            .map(|cell| odf::CellRange {
                sheet: range.sheet.clone(),
                start: cell,
                end: cell,
            })
    })
}

/// The data of a chart with its rows as columns.
fn turned(data: ChartData) -> ChartData {
    let values = (0..data.cols.len()).map(|col| {
        let of = |row: &Vec<Option<Num>>| row.get(col).copied().flatten();
        data.values.iter().map(of).collect()
    });
    ChartData {
        values: values.collect(),
        rows: data.cols,
        cols: data.rows,
        formats: Vec::new(),
    }
}

/// Whether a property of a look is on, or what it is when the look does not
/// say.
fn flag(look: &odf::ChartLook, name: &str, without: bool) -> bool {
    look.property(name).map_or(without, |value| value == "true")
}

fn number(look: &odf::ChartLook, name: &str) -> Option<f64> {
    let value = look.property(name)?.trim().trim_end_matches('%');
    value.parse().ok().filter(|value: &f64| value.is_finite())
}

/// The symbol that LibreOffice gives to the series of a chart one after the
/// other.
const AUTOMATIC: [Symbol; 4] = [
    Symbol::Square,
    Symbol::Diamond,
    Symbol::InvertedTriangle,
    Symbol::Triangle,
];

/// The most characters of the name of a trendline, as each series has its own
/// copy.
const MAX_LABEL: usize = 255;

/// A chart while its looks are read.
struct Reading<'a> {
    looks: &'a odf::ChartLooks,
    locale: &'a Locale,
    /// The data styles, the dashes and the gradients by their names.
    numbers: HashMap<&'a str, &'a odf::DataStyle>,
    dashes: HashMap<&'a str, &'a odf::StrokeDash>,
    gradients: HashMap<&'a str, &'a odf::Gradient>,
    /// The paths of the pictures by their names, and what reads one.
    images: HashMap<&'a str, &'a str>,
    picture: &'a dyn Fn(&str) -> Option<Picture>,
    /// What the data styles say, as each series can name the same one.
    formats: RefCell<HashMap<&'a str, Option<Format>>>,
    forms: OnceCell<DateForms>,
    chart: &'a mut Chart,
}

impl<'a> Reading<'a> {
    /// The line of a part; none for one that shows none. LibreOffice draws
    /// one of no width as thin as it can.
    fn line(&self, look: &odf::ChartLook) -> Option<Border> {
        let g = &look.properties.graphic;
        if g.stroke.as_deref() == Some("none") {
            return None;
        }
        let dashed = g.stroke.as_deref() == Some("dash");
        let named = g.stroke_dash.as_deref().filter(|_| dashed);
        let dash = named.and_then(|name| self.dashes.get(name));
        let width = g.stroke_width.map_or(0.0, |width| width.0);
        let dotted = |dash: &odf::StrokeDash| match dash.length {
            None => true,
            Some(odf::DashLength::Widths(widths)) => widths <= 1.0,
            Some(odf::DashLength::Length(long)) => long.0 <= width,
        };
        Some(Border {
            width: (width.clamp(0.5, 100.0) * 1000.0).round() as u32,
            color: g.stroke_color.map_or(Rgba::BLACK, rgba),
            style: match dash {
                Some(&dash) if dotted(dash) => LineStyle::Dotted,
                _ if dashed => LineStyle::Dashed,
                _ => LineStyle::Solid,
            },
        })
    }

    /// The fill of a part; none when its look does not say.
    fn fill(&self, look: &odf::ChartLook) -> Option<CellFill> {
        let g = &look.properties.graphic;
        let gradient = || {
            let name = g.fill_gradient_name.as_deref()?;
            self.gradients.get(name).map(|own| model_gradient(own))
        };
        let image = || {
            let picture = (self.picture)(self.images.get(g.fill_image_name.as_deref()?)?)?;
            let mode = image_mode(g, &picture);
            Some(CellFill::Image {
                picture,
                mode,
                tint: None,
            })
        };
        let color = || g.fill_color.map(|color| CellFill::Color(rgba(color)));
        match g.fill.as_deref() {
            Some("bitmap") => image().or_else(color),
            Some("none") => Some(CellFill::NOTHING),
            Some("gradient") => gradient().or_else(color),
            _ => color(),
        }
    }

    /// What is behind a part, if anything.
    fn behind(&self, look: &odf::ChartLook) -> Option<CellFill> {
        self.fill(look).filter(|fill| *fill != CellFill::NOTHING)
    }

    /// Gives a part its text, which shows so many times as big as it says.
    fn text(&mut self, part: ChartPart, look: &odf::ChartLook, times: f64) {
        let own = &look.properties.text;
        if *own == odf::TextProperties::default() {
            return;
        }
        let read = |text: &mut ChartText| {
            if let Some(font) = &own.font_family {
                text.font.clone_from(font);
            }
            if let Some(size) = own.font_size {
                text.size = (size.0 / times * 1000.0).round().clamp(1000.0, 1_000_000.0) as u32;
            }
            if let Some(color) = own.color {
                text.color = rgba(color);
            }
            text.set_face(own.font_weight.unwrap_or(400));
            text.italic = own.italic.unwrap_or(false);
            let shown = |line: Option<odf::Line>| line.is_some_and(|line| line != odf::Line::None);
            text.underline = shown(own.underline);
            text.strikethrough = shown(own.line_through);
        };
        let mut text = self.chart.text_of(part).clone();
        read(&mut text);
        let same = text == *self.chart.text_of(part);
        // The title is bold unless it says another face.
        if !same || part == ChartPart::Title {
            read(self.chart.text_of_mut(part));
        }
    }

    /// How the numbers of a part are written; none for those of the data.
    fn number(&self, name: Option<&str>) -> NumberStyle {
        let named = |name: &str| self.numbers.get(name).copied();
        let read = |own: &'a odf::DataStyle| {
            let read = || data_styles::import(own, &named, true, &self.forms, self.locale);
            let mut formats = self.formats.borrow_mut();
            formats.entry(&own.name).or_insert_with(read).clone()
        };
        let format = name.and_then(named).and_then(read);
        NumberStyle {
            format: format.filter(|format| *format != Format::Automatic),
            ..NumberStyle::default()
        }
    }

    /// The numbers of a look that does not take those of the data.
    fn own_number(&self, look: &odf::ChartLook) -> NumberStyle {
        let linked = flag(look, "chart:link-data-style-to-source", false);
        self.number(look.number.as_deref().filter(|_| !linked))
    }

    /// What is around the series.
    fn whole(&mut self) {
        let looks = self.looks;
        // The text of the chart is that of most of its parts, which a file
        // says for each.
        let texts = [&looks.chart, &looks.y.axis, &looks.x.axis, &looks.legend];
        let says = |look: &&&odf::ChartLook| look.properties.text.font_size.is_some();
        if let Some(look) = texts.iter().find(says) {
            self.text(ChartPart::Chart, look, 1.0);
        }
        self.text(ChartPart::Title, &looks.title, 1.4);
        self.text(ChartPart::Legend, &looks.legend, 1.0);
        if let Some(fill) = self.behind(&looks.title) {
            self.chart.text_of_mut(ChartPart::Title).background = Some(fill);
        }
        self.chart.legend_look.fill = self.behind(&looks.legend);
        // One with no line says nothing of it, or that it has none.
        let lined = |look: &odf::ChartLook| {
            let g = &look.properties.graphic;
            g.stroke.is_some() || g.stroke_width.is_some() || g.stroke_color.is_some()
        };
        let line = |look| lined(look).then(|| self.line(look)).flatten();
        let (legend, wall) = (line(&looks.legend), line(&looks.wall));
        self.chart.legend_look.stroke = legend;
        if !self.chart.three_d {
            self.chart.background = self.behind(&looks.wall);
            self.chart.border = wall;
        }
        let plot = odf::ChartLook {
            chart: looks.plot.clone(),
            ..odf::ChartLook::default()
        };
        if self.chart.kind.is_round() {
            let start = number(&plot, "chart:angle-offset").unwrap_or(90.0);
            self.chart.pie.rotation = (450.0 - start).rem_euclid(360.0) as u16;
        }
        if let Some(hole) = number(&plot, "chart:hole-size") {
            self.chart.inner_radius = hole.clamp(0.0, 99.0) as u8;
        }
    }

    /// The axes, with their gridlines.
    fn axes(&mut self) {
        let looks = self.looks;
        if self.chart.kind.is_round() {
            return;
        }
        if self.chart.kind.has_x_values() {
            self.values(AxisId::X, &looks.x);
        } else {
            self.categories(&looks.x);
        }
        self.values(AxisId::Value, &looks.y);
        if let Some((axis, title)) = &looks.y2
            && self.chart.kind == ChartKind::TwoAxis
        {
            let title = title.as_deref().unwrap_or_default();
            self.chart.set_title(ChartTitle::SecondAxis, title);
            self.values(AxisId::Second, axis);
        }
        let axis = &looks.y.axis;
        if let Some(gap) = number(axis, "chart:gap-width") {
            self.chart.set_gap = gap.clamp(0.0, 500.0) as u16;
        }
        if let Some(over) = number(axis, "chart:overlap").filter(|_| !self.chart.kind.is_stacked())
        {
            self.chart.bar_gap = (-over).clamp(0.0, 100.0) as u16;
        }
    }

    /// Where the marks of an axis are, the major or the minor ones: none for
    /// one that has none, or no line, as LibreOffice draws them together.
    fn ticks(&self, look: &odf::ChartLook, class: &str) -> Option<TickPlace> {
        self.line(look)?;
        let on =
            |side: &str, without| flag(look, &format!("chart:tick-marks-{class}-{side}"), without);
        match (on("inner", false), on("outer", class == "major")) {
            (true, true) => Some(TickPlace::Centered),
            (true, false) => Some(TickPlace::Inside),
            (false, true) => Some(TickPlace::Outside),
            (false, false) => None,
        }
    }

    /// The text of an axis and of its title, and the angle of its labels.
    fn axis_text(&mut self, id: AxisId, look: &odf::AxisLook) -> i16 {
        self.text(ChartPart::Axis(id), &look.axis, 1.0);
        self.text(ChartPart::AxisName(id), &look.title, 1.0);
        let angle = look.axis.property("style:rotation-angle");
        let angle = angle.and_then(|angle| angle.trim_end_matches("deg").parse::<f64>().ok());
        let angle = angle.unwrap_or(0.0).rem_euclid(360.0);
        let turned = if angle > 180.0 { angle - 360.0 } else { angle };
        turned.clamp(-90.0, 90.0).round() as i16
    }

    /// The look of gridlines, if they show.
    fn grid(&self, look: Option<&odf::ChartLook>) -> Option<ChartLine> {
        let line = self.line(look?)?;
        Some(ChartLine { line, shadow: None })
    }

    /// An axis of values.
    fn values(&mut self, id: AxisId, look: &odf::AxisLook) {
        let own = &look.axis;
        let label_angle = self.axis_text(id, look);
        let (ticks, minor) = (self.ticks(own, "major"), self.ticks(own, "minor"));
        let (major_grid, minor_grid) = (
            self.grid(look.major.as_ref()),
            self.grid(look.minor.as_ref()),
        );
        let (line, number_style) = (self.line(own).is_some(), self.own_number(own));
        let Some(axis) = self.chart.values_on_mut(id) else {
            return;
        };
        axis.labels = flag(own, "chart:display-label", true);
        axis.label_angle = label_angle;
        axis.line = line;
        axis.ticks = ticks.is_some();
        axis.minor_ticks = minor.is_some();
        axis.tick_place = ticks.or(minor).unwrap_or_default();
        axis.number = number_style;
        axis.gridlines = major_grid.is_some();
        axis.minor_gridlines = minor_grid.is_some();
        axis.grid = major_grid.unwrap_or(axis.grid);
        axis.minor_grid = minor_grid.unwrap_or(axis.minor_grid);
        if axis.scale != Scale::Percent {
            if flag(own, "chart:logarithmic", false) {
                axis.scale = Scale::Logarithmic;
            }
            let ends = ["chart:minimum", "chart:maximum"].map(|name| number(own, name));
            [axis.min, axis.max] = ends.map(|end| end.map(Num));
            if let ([Some(min), Some(max)], Some(step)) =
                (ends, number(own, "chart:interval-major"))
                && step > 0.0
                && max > min
            {
                let steps = ((max - min) / step).round();
                axis.steps = Some(steps.clamp(1.0, 100.0) as u8);
            }
        }
        if let Some(parts) = number(own, "chart:interval-minor-divisor") {
            axis.minor_steps = (parts - 1.0).clamp(1.0, 9.0) as u8;
        }
    }

    /// The axis of the categories.
    fn categories(&mut self, look: &odf::AxisLook) {
        let own = &look.axis;
        let label_angle = self.axis_text(AxisId::Category, look);
        let (ticks, line) = (self.ticks(own, "major"), self.line(own).is_some());
        let grid = self.grid(look.major.as_ref());
        let radar = self.chart.kind == ChartKind::Radar;
        let axis = &mut self.chart.category_axis;
        axis.labels = flag(own, "chart:display-label", true);
        axis.label_angle = label_angle;
        axis.fit = !flag(own, "chart:text-overlap", false);
        axis.ticks = ticks.is_some();
        axis.tick_place = ticks.unwrap_or_default();
        if radar {
            // The gridlines of the categories are the radial lines.
            axis.line = grid.is_some();
            axis.radial = grid.unwrap_or(axis.radial);
        } else {
            axis.line = line;
            axis.gridlines = grid.is_some();
            axis.grid = grid.unwrap_or(axis.grid);
        }
    }

    /// The series of a chart with axes or of a radar.
    fn all_series(&mut self, source: &odf::ChartDocument) {
        let places: Vec<usize> = match self.chart.kind.has_x_values() {
            true => self.chart.point_series().iter().map(|s| s.y).collect(),
            false => (0..source.series.len()).collect(),
        };
        for (i, (one, s)) in source.series.iter().zip(places).enumerate() {
            while self.chart.series.len() <= s {
                let next = SeriesStyle::nth(self.chart.series.len());
                self.chart.series.push(next);
            }
            let kind = match one.class.as_deref().unwrap_or(&source.class) {
                "line" => SeriesKind::Line,
                "area" => SeriesKind::Area,
                _ => SeriesKind::Column,
            };
            let several = matches!(self.chart.kind, ChartKind::Mixed | ChartKind::TwoAxis);
            if several {
                self.chart.series[s].kind = kind;
            }
            let Some(look) = &one.look else {
                if let Some(color) = one.color {
                    self.chart.series[s].fill = SeriesFill::Color(rgba(color));
                }
                continue;
            };
            if self.chart.kind == ChartKind::TwoAxis {
                self.chart.series[s].second_axis = Some(look.second_axis);
            }
            let lines = match self.chart.kind {
                _ if several => kind == SeriesKind::Line,
                ChartKind::Radar => self.chart.radar.style == RadarStyle::Line,
                kind => matches!(kind, ChartKind::Line | ChartKind::Scatter),
            };
            self.series(s, i, &look.series, lines);
            self.labels(s, &look.series, lines);
            let kind = self.chart.kind;
            if self.chart.three_d {
                continue;
            }
            if let Some((trend, caption)) = look.trend.as_ref().filter(|_| kind.has_trendlines()) {
                let color = self.chart.series[s].color();
                self.chart.series[s].trend = self.trend(trend, caption.as_ref(), color);
            }
            if kind.has_error_bars() {
                for errors in &look.errors {
                    let along_x = errors.along_x && kind.has_x_values();
                    let values = if along_x { one.x_values.as_ref() } else { None };
                    let bars = self.errors(errors, values.unwrap_or(&one.values));
                    let style = &mut self.chart.series[s];
                    *(if along_x {
                        &mut style.x_errors
                    } else {
                        &mut style.errors
                    }) = bars;
                }
            }
        }
        let filled = self.chart.radar.style == RadarStyle::AreaAndLine;
        if filled && self.chart.series.iter().all(|style| style.no_line) {
            self.chart.radar.style = RadarStyle::Area;
        }
    }

    /// The value of a property of a series, or of the plot when its look does
    /// not say it.
    fn of_plot<'l>(&'l self, look: &'l odf::ChartLook, name: &str) -> Option<&'l str> {
        let plot = || self.looks.plot.iter().find(|(own, _)| *own == name);
        look.property(name)
            .or_else(|| plot().map(|(_, value)| value.as_str()))
    }

    /// The fill of a series and its line; for one that is drawn as a line, its
    /// marks.
    fn series(&mut self, s: usize, at: usize, look: &odf::ChartLook, lines: bool) {
        let g = &look.properties.graphic;
        let line = self.line(look);
        if !lines {
            let outlined = g.stroke.is_some() || g.stroke_width.is_some();
            let fill = self.fill(look);
            let style = &mut self.chart.series[s];
            if let Some(fill) = fill {
                style.fill = match fill {
                    CellFill::Color(color) => SeriesFill::Color(color),
                    fill => SeriesFill::Fill(fill),
                };
            }
            // Desk fills a radar with this part of the opacity it shows.
            let radar = self.chart.kind == ChartKind::Radar;
            let part = if radar { f64::from(RADAR_OPACITY) } else { 1.0 };
            let opacity = g.opacity.unwrap_or(100.0) / part;
            let style = &mut self.chart.series[s];
            style.opacity = opacity.clamp(0.0, 100.0).round() as u8;
            if radar {
                // The points of a filled radar have no marks in ODF.
                style.symbol = Symbol::None;
                self.chart.set_line(s, line.filter(|_| outlined));
            } else if outlined {
                style.stroke = Some(line.map_or((0, Rgba::BLACK), |line| (line.width, line.color)));
                style.stroke_style = line.map_or(LineStyle::Solid, |line| line.style);
            }
            return;
        }
        let joined = self.of_plot(look, "chart:lines") != Some("false");
        let line = line.filter(|_| joined);
        let curved = self.of_plot(look, "chart:interpolation");
        let curved = curved.is_some_and(|how| how.contains("spline"));
        let symbol = match self.of_plot(look, "chart:symbol-type") {
            Some("automatic") => AUTOMATIC[at % AUTOMATIC.len()],
            Some("named-symbol") => symbol(self.of_plot(look, "chart:symbol-name")),
            Some("image") => Symbol::Circle,
            _ => Symbol::None,
        };
        let size = self.of_plot(look, "chart:symbol-width");
        let size = size.and_then(odf::Length::parse).map_or(7.0, |size| size.0);
        let scatter = self.chart.kind == ChartKind::Scatter;
        let style = &mut self.chart.series[s];
        (style.no_line, style.connect) = (!scatter && line.is_none(), scatter && line.is_some());
        let mark = g.fill_color.map(rgba);
        if let Some(color) = line.map(|line| line.color).or(mark) {
            style.fill = SeriesFill::Color(color);
            let other = mark.filter(|mark| *mark != color);
            style.symbol_fill = other.map(SeriesFill::Color);
        }
        if let Some(line) = line {
            (style.line_width, style.line_style) = (line.width, line.style);
        }
        style.curved = curved;
        style.symbol = symbol;
        style.symbol_size = size.clamp(1.0, 72.0).round() as u8;
        style.symbol_stroke = None;
    }

    /// The value labels of a series.
    fn labels(&mut self, s: usize, look: &odf::ChartLook, lines: bool) {
        let what = self.of_plot(look, "chart:data-label-number");
        let show = what.is_some_and(|what| what != "none");
        let name = self.of_plot(look, "chart:data-label-series") == Some("true");
        if !show && !name {
            return;
        }
        let place = self
            .of_plot(look, "chart:label-position")
            .map(str::to_owned);
        let number = self.own_number(look);
        let labels = &mut self.chart.series[s].labels;
        (labels.show, labels.series_name, labels.number) = (show, name, number);
        match place.as_deref() {
            Some("inside") if !lines => labels.position = LabelPosition::InsideEnd,
            Some("center") if !lines => labels.position = LabelPosition::Middle,
            Some("near-origin") if !lines => labels.position = LabelPosition::InsideBase,
            place => {
                labels.place = match place {
                    Some("top-left") => Some(PointPlace::TopLeft),
                    Some("top-right") => Some(PointPlace::TopRight),
                    Some("left") => Some(PointPlace::Left),
                    Some("center") => Some(PointPlace::Middle),
                    Some("right") => Some(PointPlace::Right),
                    Some("bottom-left") => Some(PointPlace::BottomLeft),
                    Some("bottom") => Some(PointPlace::Bottom),
                    Some("bottom-right") => Some(PointPlace::BottomRight),
                    _ => None,
                };
            }
        }
        self.text(ChartPart::Series(s), look, 0.9);
    }

    /// The trendline of a series of a color.
    fn trend(
        &self,
        look: &odf::ChartLook,
        caption: Option<&odf::TrendCaption>,
        series: Rgba,
    ) -> Option<Trendline> {
        let line = self.line(look)?;
        let whole = |name, without: f64, least: f64, most: f64| {
            number(look, name).unwrap_or(without).clamp(least, most) as u8
        };
        let kind = match look.property("chart:regression-type")? {
            "logarithmic" => TrendKind::Logarithmic,
            "polynomial" => {
                TrendKind::Polynomial(whole("chart:regression-max-degree", 2.0, 2.0, 6.0))
            }
            "power" => TrendKind::Power,
            "exponential" => TrendKind::Exponential,
            "moving-average" => {
                TrendKind::MovingAverage(whole("chart:regression-period", 2.0, 2.0, 255.0))
            }
            "none" => return None,
            _ => TrendKind::Linear,
        };
        let name = look.property("chart:regression-name").unwrap_or_default();
        Some(Trendline {
            show_equation: caption.is_some_and(|caption| caption.equation),
            show_r_squared: caption.is_some_and(|caption| caption.r_squared),
            label: name.chars().take(MAX_LABEL).collect(),
            color: Some(line.color).filter(|color| *color != darker(series)),
            width: line.width,
            style: line.style,
            ..Trendline::new(kind)
        })
    }

    /// Error bars, of values that some of their kinds are as long as.
    fn errors(&self, errors: &odf::ErrorLook, values: &[Option<f64>]) -> Option<ErrorBars> {
        let look = &*errors.look;
        let line = self.line(look)?;
        let known = || values.iter().flatten().copied();
        let limit = || {
            let upper = number(look, "chart:error-upper-limit");
            upper.or_else(|| number(look, "chart:error-lower-limit"))
        };
        let amount = match look.property("chart:error-category")? {
            "constant" => ErrorAmount::Fixed(Num(limit()?)),
            "percentage" => ErrorAmount::Percent(Num(number(look, "chart:error-percentage")?)),
            "standard-deviation" => ErrorAmount::StandardDeviation(Num(1.0)),
            "standard-error" => ErrorAmount::StandardError,
            "cell-range" => {
                let [up, down] = errors.amounts.as_ref()?;
                let points = up.len().max(down.len()).min(values.len());
                let at = |amounts: &[Option<f64>], i: usize| {
                    Num(amounts.get(i).copied().flatten().unwrap_or(0.0))
                };
                ErrorAmount::Custom((0..points).map(|i| (at(up, i), at(down, i))).collect())
            }
            // A part of the greatest value.
            "error-margin" => {
                let most = known().fold(0.0_f64, |most, value| most.max(value.abs()));
                let part = number(look, "chart:error-margin")? / 100.0;
                ErrorAmount::Fixed(Num(most * part))
            }
            "variance" => {
                let count = known().count() as f64;
                let mean = known().sum::<f64>() / count;
                let squares = known().map(|value| (value - mean).powi(2)).sum::<f64>();
                let variance = squares / (count - 1.0);
                ErrorAmount::Fixed(Num(Some(variance).filter(|v| v.is_finite())?))
            }
            _ => return None,
        };
        let [up, down] = ["chart:error-upper-indicator", "chart:error-lower-indicator"]
            .map(|name| flag(look, name, false));
        Some(ErrorBars {
            direction: match (up, down) {
                (true, true) => ErrorDirection::Both,
                (true, false) => ErrorDirection::Positive,
                (false, true) => ErrorDirection::Negative,
                (false, false) => return None,
            },
            line: ChartLine { line, shadow: None },
            ..ErrorBars::new(amount)
        })
    }

    /// The slices of a pie or a donut: what each says, over what the series
    /// says of all.
    fn slices(&mut self, source: &odf::ChartDocument) {
        let Some(one) = source.series.first() else {
            return;
        };
        let count = self.chart.series_count();
        for s in 0..count {
            self.chart.series.push(SeriesStyle::nth(s));
        }
        let Some(look) = &one.look else {
            for (style, color) in self.chart.series.iter_mut().zip(&one.points) {
                if let Some(color) = color {
                    style.fill = SeriesFill::Color(rgba(*color));
                }
            }
            return;
        };
        (self.chart.pie.series_names, self.chart.pie.percentages) = (false, false);
        let mut distance = None;
        for s in 0..count {
            let own = look.points.get(s).unwrap_or(&look.series);
            // The one color of the series is not that of its slices.
            let colored = |look: &odf::ChartLook| self.fill(look);
            let fill = look.points.get(s).and_then(|point| colored(point));
            let graphic = |look: &odf::ChartLook| {
                let g = &look.properties.graphic;
                g.stroke.is_some() || g.stroke_width.is_some()
            };
            let lined = if graphic(own) { own } else { &look.series };
            let line = graphic(lined).then(|| self.line(lined));
            let of = |name| {
                own.property(name)
                    .or_else(|| self.of_plot(&look.series, name))
            };
            let what = of("chart:data-label-number").unwrap_or("none");
            let part = matches!(what, "percentage" | "value-and-percentage");
            let show = what != "none";
            let name = of("chart:data-label-text") == Some("true");
            let explode = own.property("chart:pie-offset");
            let explode = explode.and_then(|far| far.parse::<f64>().ok());
            distance = distance.or(match of("chart:label-position") {
                Some("center") => Some(50),
                Some("inside") => Some(80),
                Some("outside") => Some(120),
                _ => None,
            });
            let style = match part {
                true => own.percentage.as_ref().or(look.series.percentage.as_ref()),
                false => own.number.as_ref().or(look.series.number.as_ref()),
            };
            let mut number = self.number(style.map(String::as_str));
            if part && !matches!(number.format, Some(Format::Percent { .. })) {
                number.format = Some(Format::Percent {
                    decimals: Some(0),
                    thousands: true,
                    negative: desk_table::Negative::Minus,
                });
            }
            let opacity = own.properties.graphic.opacity.unwrap_or(100.0);
            let written = own.properties.text != odf::TextProperties::default();
            let written = if written { own } else { &look.series };
            let slice = &mut self.chart.series[s];
            if let Some(fill) = fill {
                slice.fill = match fill {
                    CellFill::Color(color) => SeriesFill::Color(color),
                    fill => SeriesFill::Fill(fill),
                };
            }
            if let Some(line) = line {
                slice.stroke = Some(line.map_or((0, Rgba::BLACK), |line| (line.width, line.color)));
                slice.stroke_style = line.map_or(LineStyle::Solid, |line| line.style);
            }
            slice.opacity = opacity.clamp(0.0, 100.0).round() as u8;
            slice.explode = explode.unwrap_or(0.0).clamp(0.0, 100.0) as u8;
            let labels = &mut slice.labels;
            (labels.show, labels.series_name, labels.number) = (show, name, number);
            self.text(ChartPart::Series(s), written, 1.0);
        }
        if let Some(distance) = distance {
            self.chart.pie.label_distance = distance;
        }
    }
}

/// The mark of Desk that is the nearest to a named one of ODF.
fn symbol(name: Option<&str>) -> Symbol {
    match name.unwrap_or("square") {
        "circle" => Symbol::Circle,
        "arrow-up" | "arrow-left" | "arrow-right" => Symbol::Triangle,
        "arrow-down" => Symbol::InvertedTriangle,
        "diamond" | "star" | "x" | "plus" | "asterisk" | "hourglass" => Symbol::Diamond,
        _ => Symbol::Square,
    }
}

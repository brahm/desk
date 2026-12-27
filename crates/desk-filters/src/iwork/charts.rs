// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The charts of a document of iWork in the model (B-365). The names of
//! what a file of '09 says of a chart come from the documents of the project,
//! and so do the codes of its numbers that a comment gives as read. The other
//! codes follow the order in which the Chart Inspector lists the choices
//! (D-280).

use desk_chart::{
    AxisId, Chart, ChartKind, ChartLine, ChartPart, ChartText, ChartTitle, ErrorAmount, ErrorBars,
    ErrorDirection, LabelPosition, NumberStyle, Scale, SeriesFill, SeriesKind, SeriesStyle, Symbol,
    TickPlace, TrendKind, Trendline,
};
use desk_iwork::charts as source;
use desk_iwork::sf::{Properties, Value};
use desk_iwork::tables::CellFormat;
use desk_model::table::{Border, Format, Num};
use desk_model::{Fill, Length, LineStyle, Picture, Rgba, Shadow};

use super::objects::model_fill;
use super::tables::{border, cell_format, negative};
use super::text::{char_attrs, flag};
use crate::charts::{LABELS, TITLE};

/// How wide the marks of the points of a line are, which the file says only of
/// a scatter chart.
const MARK: f64 = 10.0;

/// The kind of a chart by its code. The codes of the charts in 3D are not
/// known: the file of one has yet to show them.
fn kind_of(code: u32) -> Option<ChartKind> {
    Some(match code {
        1 => ChartKind::Pie,
        2 => ChartKind::Column,
        3 => ChartKind::StackedColumn,
        4 => ChartKind::Bar,
        5 => ChartKind::StackedBar,
        11 => ChartKind::Area,
        12 => ChartKind::StackedArea,
        13 => ChartKind::Line,
        21 => ChartKind::Scatter,
        23 => ChartKind::Mixed,
        24 => ChartKind::TwoAxis,
        _ => return None,
    })
}

/// A share of the whole as a number from 0 to 100.
fn percent(share: f64) -> u8 {
    (share * 100.0).round().clamp(0.0, 100.0) as u8
}

fn shadow(value: Option<&Value>) -> Option<Shadow> {
    let Some(Value::Shadow(shadow)) = value else {
        return None;
    };
    Some(Shadow {
        angle: (shadow.angle.round() as i32).rem_euclid(360),
        offset: Length::from_pt(shadow.offset),
        blur: Length::from_pt(shadow.radius),
        opacity: percent(shadow.opacity),
        color: super::rgba(shadow.color),
    })
}

fn line(value: Option<&Value>) -> Option<Border> {
    match value {
        Some(Value::Stroke(stroke)) => border(stroke),
        _ => None,
    }
}

/// A line of the plot, with its opacity and its shadow, from the start of the
/// names of its properties.
fn plot_line(look: &Properties, name: &str) -> Option<ChartLine> {
    let mut line = line(look.get(&format!("{name}StrokeProperty")))?;
    if let Some(opacity) = look.number(&format!("{name}OpacityProperty")) {
        line.color.a = (f64::from(line.color.a) * opacity.clamp(0.0, 1.0)).round() as u8;
    }
    let shadow = shadow(look.get(&format!("{name}ShadowProperty")));
    Some(ChartLine { line, shadow })
}

/// How the numbers of an axis or of the labels are written.
fn number(look: &Properties, kind: &str, format: &str) -> NumberStyle {
    let number = || match look.get(&format!("{format}NumberFormatProperty")) {
        Some(Value::NumberFormat(format)) => format.clone(),
        _ => desk_iwork::tables::NumberFormat::default(),
    };
    let pattern = |kind: &str| {
        let pattern = look.string(&format!("{format}{kind}FormatProperty"));
        pattern.unwrap_or_default().to_owned()
    };
    let format = match look.number(kind).map(|code| code as u32) {
        Some(257) => cell_format(&CellFormat::Currency(number())),
        Some(258) => cell_format(&CellFormat::Percent(number())),
        Some(259) => cell_format(&CellFormat::Scientific(number())),
        Some(261) => cell_format(&CellFormat::DateTime(pattern("DateTime"))),
        Some(268) => cell_format(&CellFormat::Duration(pattern("Duration"))),
        Some(270) => cell_format(&CellFormat::Custom(number())),
        // 255, read: a number, as the data has it unless it says more.
        _ => {
            let number = number();
            Format::Number {
                decimals: number.decimals.map(|decimals| decimals.min(30)),
                thousands: number.thousands,
                negative: negative(&number),
            }
        }
    };
    NumberStyle {
        format: (format != Format::Automatic).then_some(format),
        ..NumberStyle::default()
    }
}

/// Gives a text of the chart what a paragraph style says of its letters.
fn write_text(text: &mut ChartText, look: &Properties) {
    let letters = char_attrs(look);
    if let Some(font) = &letters.font_family {
        text.font = font.to_string();
    }
    if let Some(size) = letters.font_size {
        text.size = (size.to_pt() * 1000.0).round().clamp(1.0, 4_000_000.0) as u32;
    }
    if let Some(weight) = letters.weight {
        text.set_face(weight.value());
    }
    text.color = letters.color.unwrap_or(text.color);
    text.italic = letters.italic.unwrap_or(text.italic);
    text.underline = letters
        .underline
        .is_some_and(|line| line != LineStyle::None);
    text.strikethrough = letters
        .strikethrough
        .is_some_and(|line| line != LineStyle::None);
    text.shadow = letters.shadow.flatten();
    text.background = letters.background.flatten().map(Fill::Color);
}

struct Reader<'a, P> {
    chart: Chart,
    source: &'a source::Chart,
    /// The style of the chart.
    look: &'a Properties,
    picture: P,
}

/// A chart of '09 as a chart of Desk, with a style; none for one in 3D, whose
/// code Desk does not know.
pub(super) fn chart_of(
    source: &source::Chart,
    look: &Properties,
    picture: impl Fn(&str) -> Option<Picture>,
) -> Option<Chart> {
    let mut chart = Chart::new(kind_of(source.kind)?);
    chart.data.rows.clone_from(&source.rows);
    chart.data.cols.clone_from(&source.columns);
    let at = |column: usize, row: usize| source.numbers.get(column)?.get(row).copied().flatten();
    let columns = 0..source.columns.len();
    let numbers = |row| columns.clone().map(move |column| at(column, row).map(Num));
    chart.data.values = (0..source.rows.len())
        .map(|row| numbers(row).collect())
        .collect();
    chart.series_in_rows = !source.series_in_columns;
    chart.series = (0..chart.series_count().min(source.series.len()))
        .map(SeriesStyle::nth)
        .collect();
    let mut reader = Reader {
        chart,
        source,
        look,
        picture,
    };
    reader.whole();
    reader.axes();
    match reader.chart.kind.has_x_values() {
        true => reader.points(),
        false => {
            for s in 0..reader.chart.series.len() {
                reader.series(s, s);
            }
        }
    }
    Some(reader.chart)
}

impl<P: Fn(&str) -> Option<Picture>> Reader<'_, P> {
    fn on(&self, name: &str) -> bool {
        flag(self.look, name) == Some(true)
    }

    fn fill(&self, look: &Properties, name: &str) -> Option<Fill> {
        model_fill(look.get(name), &self.picture)
    }

    /// Gives a part its text, which has a size of its own when the file says
    /// none.
    fn text(&mut self, part: ChartPart, name: &str, usual: f64) {
        let name = format!("SFC{name}ParagraphStyleProperty");
        let look = self.source.texts.iter().find(|(own, _)| *own == name);
        let mut text = ChartText {
            font: "Helvetica".to_owned(),
            size: (usual * 1000.0) as u32,
            color: Rgba::BLACK,
            ..ChartText::default()
        };
        if let Some((_, look)) = look {
            write_text(&mut text, look);
        }
        if part == ChartPart::Title {
            text.size = (f64::from(text.size) / TITLE).round() as u32;
        }
        if text != *self.chart.text_of(part) || part == ChartPart::Title {
            *self.chart.text_of_mut(part) = text;
        }
    }

    /// What is around the series.
    fn whole(&mut self) {
        // The words that Pages writes at first: those of the title and of the
        // categories are read. A file with others has yet to show where it has
        // them.
        let titles = [
            (ChartTitle::Chart, "ChartTitle", "Title"),
            (
                ChartTitle::CategoryAxis,
                "CategoryAxisTitle",
                "Category Title",
            ),
            (ChartTitle::ValueAxis, "ValueAxisTitle", "Value Title"),
            (ChartTitle::SecondAxis, "ValueY2AxisTitle", "Value Title"),
        ];
        for (title, name, words) in titles {
            if self.on(&format!("SFCShow{name}Property")) {
                self.chart.set_title(title, words);
            }
        }
        // The text that no part has of its own. The sizes are those of the
        // styles that Pages saves empty, read in what it prints.
        self.text(ChartPart::Chart, "CategoryAxis", 10.0);
        self.text(ChartPart::Title, "ChartTitle", 12.0);
        self.text(ChartPart::Legend, "Legend", 12.0);
        // The legend is over the chart in Pages, outside its frame.
        let mut legend = self.fill(self.look, "SFCLegendFillProperty");
        if let (Some(Fill::Color(color)), Some(opacity)) =
            (&mut legend, self.look.number("SFCLegendOpacityProperty"))
        {
            color.a = (f64::from(color.a) * opacity.clamp(0.0, 1.0)).round() as u8;
        }
        self.chart.legend_look.fill = legend;
        self.chart.legend_look.stroke = line(self.look.get("SFCLegendStrokeProperty"));
        self.chart.background = self.fill(self.look, "SFC2DChartBackgroundFillProperty");
        let gap = |name: &str| {
            let gap = self.look.number(name)?;
            Some(gap.round().clamp(0.0, 1000.0) as u16)
        };
        self.chart.bar_gap = gap("SFCInterBarGapProperty").unwrap_or(self.chart.bar_gap);
        self.chart.set_gap = gap("SFCInterSetGapProperty").unwrap_or(self.chart.set_gap);
        let start = self.look.number("SFCPieSeriesStartAngleProperty");
        self.chart.pie.rotation = start.unwrap_or(0.0).round().rem_euclid(360.0) as u16;
        self.chart.pie.percentages = self.on("SFCShowPieLabelAsPercentageProperty");
        self.chart.pie.series_names = false;
        self.chart.pie.group_shadow = false;
    }

    /// Where the tick marks of an axis are; none when it has none.
    fn ticks(&self, axis: &str) -> Option<TickPlace> {
        let marks = |size: &str| self.on(&format!("SFC{axis}Show{size}TickMarksProperty"));
        if !marks("Major") && !marks("Minor") {
            return None;
        }
        let place = format!("SFC{axis}TickMarkLocationProperty");
        Some(match self.look.number(&place).map(|place| place as i64) {
            Some(0) => TickPlace::Inside,
            Some(1) => TickPlace::Centered,
            // Read.
            _ => TickPlace::Outside,
        })
    }

    fn axes(&mut self) {
        let sides = [
            (AxisId::Value, "ValueAxis", "ValueAxis"),
            (AxisId::Second, "ValueY2Axis", "ValueAxisY2"),
            (AxisId::X, "HorizontalAxis", "ValueAxisHorizontal"),
        ];
        for (id, name, text) in sides {
            self.value_axis(id, name, text);
        }
        // An axis is along a side of the plot whichever way the bars go.
        self.chart.value_axis.line = self.on("SFC2DShowLeftBorderProperty");
        self.chart.value_axis2.line = self.on("SFC2DShowRightBorderProperty");
        self.chart.x_axis.line = self.on("SFC2DShowBottomBorderProperty");
        self.text(ChartPart::Axis(AxisId::Value), "ValueAxis", 10.0);
        self.text(ChartPart::AxisName(AxisId::Value), "ValueAxisTitle", 10.0);
        self.text(
            ChartPart::AxisName(AxisId::Category),
            "CategoryAxisTitle",
            10.0,
        );
        if self.chart.kind == ChartKind::TwoAxis {
            self.text(ChartPart::Axis(AxisId::Second), "ValueAxisY2", 10.0);
            self.text(
                ChartPart::AxisName(AxisId::Second),
                "ValueAxisY2Title",
                10.0,
            );
        }

        let place = self.ticks("CategoryAxis");
        let grid = plot_line(self.look, "SFC2DCategoryDirectionGridLine");
        let labels = flag(self.look, "SFCShowCategoryAxisLabelsProperty") != Some(false);
        let gridlines = self.on("SFC2DShowCategoryDirectionGridLinesProperty");
        let line = self.on("SFC2DShowBottomBorderProperty");
        let axis = &mut self.chart.category_axis;
        axis.labels = labels;
        axis.line = line;
        axis.ticks = place.is_some();
        axis.tick_place = place.unwrap_or(axis.tick_place);
        axis.gridlines = gridlines && grid.is_some();
        axis.grid = grid.unwrap_or(axis.grid);
        let x = &mut self.chart.x_axis;
        (x.gridlines, x.grid) = (axis.gridlines, axis.grid);
        (x.ticks, x.tick_place) = (axis.ticks, axis.tick_place);
    }

    /// An axis of values. The names of its numbers have an order of their
    /// own.
    fn value_axis(&mut self, id: AxisId, name: &str, format: &str) {
        let look = self.look;
        let limit = |end: &str| {
            look.number(&format!("SFC{name}{end}ValueProperty"))
                .map(Num)
        };
        let (min, max) = (limit("Minimum"), limit("Maximum"));
        let steps = look.number(&format!("SFC{name}NumberOfStepsProperty"));
        let min_label = flag(look, &format!("SFC{name}ShowMinimumValueProperty")) != Some(false);
        let logarithmic = self.on(&format!("SFC{name}LogarithmicProperty"));
        let of_whole = self.on(&format!("SFC{name}PercentageProperty"));
        let place = self.ticks(name);
        let minor_ticks = self.on(&format!("SFC{name}ShowMinorTickMarksProperty"));
        let number = number(
            look,
            &format!("SFC{format}FormatTypeProperty"),
            &format!("SFC{format}"),
        );
        // The gridlines are those of the first axis.
        let first = id == AxisId::Value;
        let shows =
            |kind: &str| first && self.on(&format!("SFC2DShowValueDirection{kind}LinesProperty"));
        let (major, minor) = (shows("Grid"), shows("MinorGrid"));
        let grid = plot_line(look, "SFC2DValueDirectionGridLine");
        let minor_grid = plot_line(look, "SFC2DValueDirectionMinorGridLine");
        let Some(axis) = self.chart.values_on_mut(id) else {
            return;
        };
        (axis.min, axis.max, axis.min_label) = (min, max, min_label);
        axis.steps = steps.map(|steps| steps.round().clamp(1.0, 100.0) as u8);
        axis.scale = match (logarithmic, of_whole) {
            (true, _) => Scale::Logarithmic,
            (_, true) => Scale::Percent,
            _ => Scale::Linear,
        };
        (axis.ticks, axis.minor_ticks) = (place.is_some(), minor_ticks);
        axis.tick_place = place.unwrap_or(axis.tick_place);
        axis.number = number;
        (axis.gridlines, axis.minor_gridlines) =
            (major && grid.is_some(), minor && minor_grid.is_some());
        axis.grid = grid.unwrap_or(axis.grid);
        axis.minor_grid = minor_grid.unwrap_or(axis.minor_grid);
    }

    /// The series of a chart of points. Each takes two of the table, x and y,
    /// and Pages calls it by the name of the first.
    fn points(&mut self) {
        let points = self.chart.point_series();
        for (n, points) in points.into_iter().enumerate() {
            if n >= self.source.series.len() {
                return;
            }
            let names = match self.chart.series_in_rows {
                true => &mut self.chart.data.rows,
                false => &mut self.chart.data.cols,
            };
            let name = names[points.x].clone();
            names[points.x] = format!("{name} X");
            names[points.y] = name;
            while self.chart.series.len() <= points.y {
                let next = SeriesStyle::nth(self.chart.series.len());
                self.chart.series.push(next);
            }
            self.series(points.y, n);
        }
    }

    /// Gives a series the look of one of the file.
    fn series(&mut self, s: usize, from: usize) {
        let Some(source) = self.source.series.get(from) else {
            return;
        };
        let Some(own) = self.source.looks.get(source.look) else {
            return;
        };
        let (settings, look) = (&source.settings, &own.style);
        let kind = self.chart.kind;
        let mixed = matches!(kind, ChartKind::Mixed | ChartKind::TwoAxis);
        let drawn = match kind {
            ChartKind::Line | ChartKind::Scatter => SeriesKind::Line,
            ChartKind::Area | ChartKind::StackedArea => SeriesKind::Area,
            _ if !mixed => SeriesKind::Column,
            // The line and the column are read.
            _ => match settings
                .number("SFC2DMixedChartSeriesTypeProperty")
                .map(|drawn| drawn as i64)
            {
                Some(1) => SeriesKind::Area,
                Some(2) => SeriesKind::Column,
                _ => SeriesKind::Line,
            },
        };
        self.chart.series[s].kind = drawn;
        if kind == ChartKind::TwoAxis {
            // Read: 1 is on the left, and 2 on the right.
            let second = settings.number("SFC2DPlotSeriesOnYAxisProperty") == Some(2.0);
            self.chart.series[s].second_axis = Some(second);
        }
        let part = match (kind, drawn) {
            (ChartKind::Pie, _) => "SFC2DPie",
            (ChartKind::Scatter, _) => "SFC2DScatter",
            (_, SeriesKind::Line) if mixed => "SFC2DMixedLine",
            (_, SeriesKind::Area) if mixed => "SFC2DMixedArea",
            (_, SeriesKind::Column) if mixed => "SFC2DMixedColumn",
            (_, SeriesKind::Line) => "SFC2DLine",
            (_, SeriesKind::Area) => "SFC2DArea",
            // The columns have a fill of their own, and the rest of the bars.
            (_, SeriesKind::Column) => "SFC2DBar",
        };
        let opacity = look.number("SFC2DOpacityProperty").unwrap_or(1.0);
        self.chart.series[s].opacity = percent(opacity);
        match drawn {
            SeriesKind::Line => self.lines(s, look, part),
            _ => {
                let columns = matches!(kind, ChartKind::Column | ChartKind::StackedColumn);
                let filled = if columns { "SFC2DColumn" } else { part };
                let fill = self.fill(look, &format!("{filled}FillProperty"));
                let outline = line(look.get(&format!("{part}StrokeProperty")));
                self.chart.set_outline(s, outline);
                let style = &mut self.chart.series[s];
                style.fill = SeriesFill::from(fill);
                if let SeriesFill::Color(color) = &mut style.fill {
                    style.opacity = percent(opacity * f64::from(color.a) / 255.0);
                    color.a = 255;
                }
                if drawn == SeriesKind::Area {
                    self.marks(s, look, part);
                }
            }
        }
        let cast = shadow(look.get(&format!("{part}ShadowProperty")));
        let style = &mut self.chart.series[s];
        style.shadow = cast.is_some();
        style.shadow_look = cast.unwrap_or(style.shadow_look);
        self.labels(s, own, drawn);
        let color = self.chart.series[s].color();
        let style = &mut self.chart.series[s];
        if kind == ChartKind::Pie {
            let explosion = look.number("SFCPieWedgeExplosionProperty");
            style.explode = explosion.unwrap_or(0.0).round().clamp(0.0, 100.0) as u8;
        }
        if kind.has_trendlines() {
            style.trend = trendline(settings, look, color);
        }
        if kind.has_error_bars() {
            style.errors = error_bars(settings, look, "Y");
        }
        if kind == ChartKind::Scatter {
            style.x_errors = error_bars(settings, look, "X");
        }
    }

    /// The line of a series, and the marks of its points.
    fn lines(&mut self, s: usize, look: &Properties, part: &str) {
        let joining = line(look.get(&format!("{part}StrokeProperty")));
        // Read: 1 joins the points with straight lines.
        let connected = match part {
            "SFC2DMixedLine" => look.number("SFC2DMixedConnectedPointsProperty"),
            "SFC2DScatter" => Some(
                look.number("SFC2DScatterConnectedPointsProperty")
                    .unwrap_or(0.0),
            ),
            _ => look.number("SFC2DLineConnectedPointsProperty"),
        };
        if let Some(line) = joining {
            self.chart.series[s].fill = SeriesFill::Color(line.color);
        }
        self.chart
            .set_line(s, joining.filter(|_| connected != Some(0.0)));
        self.chart.series[s].curved = connected == Some(2.0);
        self.marks(s, look, part);
    }

    fn marks(&mut self, s: usize, look: &Properties, part: &str) {
        let of = |name: &str| format!("{part}DataPoint{name}Property");
        let code = look.number(&of("Symbol")).unwrap_or(0.0) as i64;
        let symbol = match code {
            // Read, as is the plus sign, which is 7. Desk has no crosses, and
            // a full circle stands for them.
            0 => Symbol::None,
            1 => Symbol::Circle,
            2 => Symbol::Triangle,
            3 => Symbol::Square,
            4 => Symbol::Diamond,
            _ => Symbol::Circle,
        };
        let fill = self.fill(look, &of("Fill"));
        let edge = line(look.get(&of("Stroke")));
        let as_series = |of: &str| flag(look, &format!("{part}Use{of}ForDataPointFillProperty"));
        let style = &mut self.chart.series[s];
        match self.chart.kind {
            ChartKind::Area | ChartKind::StackedArea => style.area_symbol = symbol,
            _ if style.kind == SeriesKind::Area => style.area_symbol = symbol,
            _ => style.symbol = symbol,
        }
        let size = look.number(&of("SymbolSize")).unwrap_or(MARK);
        style.symbol_size = size.round().clamp(1.0, 72.0) as u8;
        style.symbol_stroke = edge;
        let own = as_series("SeriesFill") != Some(true) && as_series("StrokeColor") != Some(true);
        style.symbol_fill = fill
            .filter(|_| own)
            .map(|fill| SeriesFill::from(Some(fill)));
        if code > 4 {
            style.symbol_fill = None;
        }
    }

    fn labels(&mut self, s: usize, source: &source::Look, drawn: SeriesKind) {
        let look = &source.style;
        let pie = self.chart.kind == ChartKind::Pie;
        let name = match (self.chart.kind, drawn) {
            (ChartKind::Pie, _) => "Pie",
            (ChartKind::Mixed | ChartKind::TwoAxis, _) => "Mixed",
            (_, SeriesKind::Line) => "Line",
            (_, SeriesKind::Area) => "Area",
            (_, SeriesKind::Column) => "Bar",
        };
        let format = if pie { "Pie" } else { "" };
        let number = number(
            look,
            &format!("SFCSeriesValueLabel{format}FormatTypeProperty"),
            &format!("SFCSeriesValueLabel{format}"),
        );
        let place = match (self.chart.kind, drawn) {
            (ChartKind::StackedColumn | ChartKind::StackedBar, _) => {
                look.number("SFCStackedBarValueLabelPositionProperty")
            }
            (ChartKind::Mixed | ChartKind::TwoAxis, SeriesKind::Column) => {
                look.number("SFCMixedColumnValueLabelPositionProperty")
            }
            _ => look.number("SFCBarValueLabelPositionProperty"),
        };
        let labels = &mut self.chart.series[s].labels;
        labels.show = flag(look, &format!("SFC{name}ShowValueLabelProperty")) == Some(true);
        labels.number = number;
        labels.position = match place.map(|place| place as i64) {
            Some(1) => LabelPosition::Middle,
            Some(2) => LabelPosition::InsideBase,
            Some(3) => LabelPosition::Outside,
            // Read: at the top of the bar.
            _ => LabelPosition::InsideEnd,
        };
        if pie {
            labels.series_name = flag(look, "SFCPieShowSeriesNameLabelProperty") == Some(true);
            if let Some(distance) = look.number("SFCPieValueLabelPosition2Property") {
                self.chart.pie.label_distance = distance.round().clamp(0.0, 400.0) as u16;
            }
        }
        if let Some((_, text)) = source.texts.first() {
            let cast = shadow(look.get("SFCLabelShadowProperty"));
            let text_of = self.chart.text_of_mut(ChartPart::Series(s));
            write_text(text_of, text);
            if !pie {
                text_of.size = (f64::from(text_of.size) / LABELS).round() as u32;
            }
            text_of.shadow = cast.or(text_of.shadow);
        }
    }
}

/// The trendline of a series of a color.
fn trendline(settings: &Properties, look: &Properties, series: Rgba) -> Option<Trendline> {
    let get = |name: &str| settings.number(&format!("SFCTrendLine{name}Property"));
    let shows = |name: &str| get(name).is_some_and(|on| on != 0.0);
    let kind = match get("Type")? as i64 {
        // Read.
        1 => TrendKind::Linear,
        2 => TrendKind::Logarithmic,
        3 => TrendKind::Polynomial(get("Order").unwrap_or(2.0).clamp(2.0, 6.0) as u8),
        4 => TrendKind::Power,
        5 => TrendKind::Exponential,
        6 => TrendKind::MovingAverage(get("Period").unwrap_or(2.0).clamp(2.0, 255.0) as u8),
        _ => return None,
    };
    let mut trend = Trendline::new(kind);
    if let Some(line) = line(look.get("SFCTrendLineStrokeProperty")) {
        trend.color = Some(line.color).filter(|color| *color != series);
        (trend.width, trend.style) = (line.width, line.style);
    }
    trend.shadow = shadow(look.get("SFCTrendLineShadowProperty"));
    (trend.show_equation, trend.show_r_squared) = (shows("ShowEquation"), shows("ShowR2Value"));
    if shows("ShowLable") {
        let label = settings.string("SFCTrendLineLableStringProperty");
        trend.label = label.unwrap_or_default().to_owned();
    }
    Some(trend)
}

/// The error bars of a series along an axis, X or Y.
fn error_bars(settings: &Properties, look: &Properties, axis: &str) -> Option<ErrorBars> {
    let get = |name: &str| settings.number(&format!("SFCErrorBar{axis}{name}Property"));
    let direction = match get("AxisSetting")? as i64 {
        // Read.
        1 => ErrorDirection::Both,
        2 => ErrorDirection::Positive,
        3 => ErrorDirection::Negative,
        _ => return None,
    };
    let of = |name: &str| Num(get(name).unwrap_or(0.0).max(0.0));
    let amount = match get("AxisType").unwrap_or(1.0) as i64 {
        2 => ErrorAmount::Percent(of("PercentValue")),
        3 => ErrorAmount::StandardDeviation(of("StdDevValue")),
        4 => ErrorAmount::StandardError,
        // Read. The amounts typed for each point have no known place.
        _ => ErrorAmount::Fixed(of("FixedValue")),
    };
    let mut bars = ErrorBars::new(amount);
    bars.direction = direction;
    if let Some(line) = line(look.get(&format!("SFCErrorBar{axis}AxisStrokeProperty"))) {
        bars.line.line = line;
    }
    bars.line.shadow = shadow(look.get(&format!("SFCErrorBar{axis}AxisShadowProperty")));
    Some(bars)
}

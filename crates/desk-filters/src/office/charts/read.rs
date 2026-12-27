// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! A chart of Office as one of the model. What a file leaves to the program that
//! opens it is as Office draws it.

use std::cell::OnceCell;

use desk_chart::{
    AxisId, BarShape, Chart, ChartKind, ChartLine, ChartPart, ChartText, ChartTitle, ErrorAmount,
    ErrorBars, ErrorDirection, LabelPosition, NumberStyle, PointPlace, PointValue, RADAR_OPACITY,
    RadarStyle, Scale, SeriesFill, SeriesKind, SeriesStyle, Symbol, TickPlace, TrendKind,
    Trendline, darker,
};
use desk_model::{Gradient, GradientStop, ImageFill, Length, Picture, Rgba, Shadow};
use desk_ooxml::chart as c;
use desk_table::{Border, CellFill, Format, LineEnd, LineStyle, Locale, Num};

use super::super::{formats, units};
use super::{BUBBLES, DEGREE, LABELS, TITLE};
use crate::charts::{AXIS, FileSeries, give_data};
use crate::odt::data_styles::DateForms;

/// The most series of a chart, and slices of a pie.
const MAX_SERIES: usize = 65_535;

/// The most characters of the name of a trendline.
const MAX_LABEL: usize = 255;

/// The chart of a file; none for one with more series than Desk takes. `picture`
/// is a picture of the file by its place.
pub(crate) fn read(
    source: &c::Chart,
    locale: &Locale,
    picture: &dyn Fn(usize) -> Option<Picture>,
) -> Option<Chart> {
    let mut chart = Chart::new(kind_of(source)?);
    let round = chart.kind.is_round();
    // Those of one kind of a chart of two are all drawn, and a pie is alone.
    let groups = &source.groups[..if round { 1 } else { source.groups.len() }];
    let mut series: Vec<(&c::Group, &c::Series)> = groups
        .iter()
        .filter(|group| round || chart.kind.has_x_values() == has_x(group.drawn))
        .flat_map(|group| group.series.iter().map(move |series| (group, series)))
        .collect();
    series.sort_by_key(|(_, series)| series.order);
    series.truncate(if round { 1 } else { MAX_SERIES });
    let forms = OnceCell::new();
    let mut reading = Reading {
        locale,
        picture,
        forms: &forms,
        accents: &source.accents,
        chart: &mut chart,
    };
    reading.data(&series);
    reading.whole(source);
    if let Some((group, _)) = series.first() {
        reading.axes(source, group);
        reading.group(group);
    }
    if round {
        if let Some((_, one)) = series.first() {
            reading.slices(one);
        }
    } else {
        let places: Vec<usize> = match reading.chart.kind.has_x_values() {
            true => reading.chart.point_series().iter().map(|s| s.y).collect(),
            false => (0..series.len()).collect(),
        };
        for ((group, one), s) in series.iter().zip(places) {
            let second = is_second(source, group);
            reading.series(group, one, s, second);
        }
    }
    // The formats of the numbers go to what shows them.
    chart.leave_cells();
    Some(chart)
}

fn has_x(drawn: c::Drawn) -> bool {
    matches!(drawn, c::Drawn::Points | c::Drawn::Bubbles)
}

/// Whether a group goes by the second axis of the values.
fn is_second(source: &c::Chart, group: &c::Group) -> bool {
    let first = source.groups.first();
    first.is_some_and(|first| first.axes != group.axes)
}

/// What a chart draws.
fn kind_of(source: &c::Chart) -> Option<ChartKind> {
    let first = source.groups.first()?;
    let stacked = first.grouping != c::Grouping::Apart;
    let plain = |group: &c::Group| {
        matches!(
            group.drawn,
            c::Drawn::Columns | c::Drawn::Lines | c::Drawn::Areas
        )
    };
    if source.groups.len() > 1 && source.groups.iter().all(plain) {
        let second = source.groups.iter().any(|group| is_second(source, group));
        return Some(match second {
            true => ChartKind::TwoAxis,
            false => ChartKind::Mixed,
        });
    }
    Some(match first.drawn {
        c::Drawn::Columns if stacked => ChartKind::StackedColumn,
        c::Drawn::Columns => ChartKind::Column,
        c::Drawn::Bars if stacked => ChartKind::StackedBar,
        c::Drawn::Bars => ChartKind::Bar,
        c::Drawn::Lines => ChartKind::Line,
        c::Drawn::Areas if stacked => ChartKind::StackedArea,
        c::Drawn::Areas => ChartKind::Area,
        c::Drawn::Pie => ChartKind::Pie,
        c::Drawn::Ring(_) => ChartKind::Donut,
        c::Drawn::Points => ChartKind::Scatter,
        c::Drawn::Bubbles => ChartKind::Bubble,
        c::Drawn::Radar | c::Drawn::FilledRadar => ChartKind::Radar,
    })
}

/// A color with its opacity.
fn paint((color, opacity): c::Paint) -> Rgba {
    let alpha = f64::from(opacity.min(c::OPAQUE)) / f64::from(c::OPAQUE) * 255.0;
    Rgba {
        a: alpha.round() as u8,
        ..Rgba::rgb(color.0, color.1, color.2)
    }
}

fn border(line: c::Stroke) -> Border {
    Border {
        width: (line.width as f64 / 12.7).round().clamp(0.0, 100_000.0) as u32,
        color: paint(line.color),
        style: match line.dash {
            c::Dash::Solid => LineStyle::Solid,
            c::Dash::Dash => LineStyle::Dashed,
            c::Dash::Dot => LineStyle::Dotted,
        },
    }
}

/// The line of a part, or the one that Office draws when the file does not say.
fn line(look: &c::Look, without: Option<Border>) -> Option<Border> {
    look.line.map_or(without, |line| line.map(border))
}

fn shadow(shadow: Option<c::Shadow>) -> Option<Shadow> {
    let shadow = shadow?;
    let length = |emu: i64| Length::from_pt(units::length(emu).0);
    let opacity = f64::from(shadow.color.1) / 1000.0;
    Some(Shadow {
        angle: (-shadow.direction / DEGREE).rem_euclid(360) as i32,
        offset: length(shadow.distance),
        blur: length(shadow.blur),
        opacity: opacity.round().clamp(0.0, 100.0) as u8,
        color: paint((shadow.color.0, c::OPAQUE)),
    })
}

/// The angle of a text, counterclockwise.
fn angle(text: &c::TextLook) -> i16 {
    let angle = -text.rotation.unwrap_or(0) / DEGREE;
    angle.clamp(-90, 90) as i16
}

struct Reading<'a> {
    locale: &'a Locale,
    picture: &'a dyn Fn(usize) -> Option<Picture>,
    forms: &'a OnceCell<DateForms>,
    accents: &'a [desk_ooxml::Rgb],
    chart: &'a mut Chart,
}

impl Reading<'_> {
    /// Gives the chart its data.
    fn data(&mut self, series: &[(&c::Group, &c::Series)]) {
        let named = series.iter().map(|(_, s)| s);
        let named = named.clone().find(|s| !s.categories.is_empty());
        let categories = named.map_or(Vec::new(), |s| {
            let code = s.category_code.as_deref();
            let format = code.and_then(|code| formats::read(code, self.forms, self.locale));
            let shown = |text: &String| {
                let value: Option<f64> = format.as_ref().and_then(|_| text.trim().parse().ok());
                match (&format, value) {
                    (Some(format), Some(n)) => format.show(&format.value_of(n), self.locale).text,
                    _ => text.clone(),
                }
            };
            let most = if self.chart.kind.is_round() {
                MAX_SERIES
            } else {
                usize::MAX
            };
            s.categories.iter().take(most).map(shown).collect()
        });
        let rows: Vec<_> = (series.iter().map(|(_, s)| s))
            .map(|s| FileSeries {
                name: s.name.as_deref().unwrap_or_default(),
                values: match self.chart.kind.is_round() {
                    true => &s.values[..s.values.len().min(MAX_SERIES)],
                    false => &s.values,
                },
                x: s.x.as_deref(),
                sizes: s.sizes.as_deref(),
            })
            .collect();
        give_data(self.chart, &categories, &rows);
        self.data_formats(series);
    }

    /// Notes the format of the numbers of each series, which the axes and the
    /// labels take when they say none.
    fn data_formats(&mut self, series: &[(&c::Group, &c::Series)]) {
        let of = |code: &Option<String>| self.number(code.as_deref()).format;
        let mut out = vec![None; self.chart.series_count()];
        if self.chart.kind.has_x_values() {
            for (points, (_, own)) in self.chart.point_series().iter().zip(series) {
                (out[points.x], out[points.y]) = (of(&own.category_code), of(&own.code));
            }
        } else if self.chart.kind.is_round() {
            out.fill(series.first().and_then(|(_, own)| of(&own.code)));
        } else {
            out = series.iter().map(|(_, own)| of(&own.code)).collect();
        }
        self.chart.data.formats = out;
    }

    fn fill(&self, fill: &c::Fill) -> CellFill {
        match fill {
            c::Fill::None => CellFill::NOTHING,
            c::Fill::Solid(color) => CellFill::Color(paint(*color)),
            c::Fill::Gradient { stops, way } => {
                let turned = |angle: i64| (36_000 - angle * 100 / DEGREE).rem_euclid(36_000) as i32;
                let part = |share: u32| (share / 100).min(1000) as u16;
                match (&stops[..], way) {
                    ([(0, from), (c::OPAQUE, to)], c::GradientWay::Line(angle)) => {
                        CellFill::Gradient {
                            from: paint(*from),
                            to: paint(*to),
                            angle: turned(*angle),
                        }
                    }
                    _ => CellFill::Advanced(Gradient {
                        stops: (stops.iter())
                            .map(|(at, color)| GradientStop::new(part(*at), paint(*color)))
                            .collect(),
                        angle: match way {
                            c::GradientWay::Line(angle) => turned(*angle),
                            c::GradientWay::Point(..) => 0,
                        },
                        center: match way {
                            c::GradientWay::Line(_) => None,
                            c::GradientWay::Point(x, y) => Some((part(*x), part(*y))),
                        },
                    }),
                }
            }
            c::Fill::Picture { media, fit, .. } => match (self.picture)(*media) {
                Some(picture) => CellFill::Image {
                    picture,
                    mode: match fit {
                        c::PictureFit::Stretch => ImageFill::Stretch,
                        c::PictureFit::Tile(share) => {
                            ImageFill::Tile((share / 1000).clamp(1, 1000) as u16)
                        }
                    },
                    tint: None,
                },
                None => CellFill::Color(AXIS),
            },
        }
    }

    /// What is behind a part, if anything.
    fn behind(&self, look: &c::Look) -> Option<CellFill> {
        let fill = self.fill(look.fill.as_ref()?);
        (fill != CellFill::NOTHING).then_some(fill)
    }

    /// Gives a part its text, which shows so many times as big as it says.
    fn text(&mut self, part: ChartPart, look: &c::TextLook, times: f64) {
        let plain = c::TextLook {
            rotation: None,
            ..look.clone()
        };
        if plain == c::TextLook::default() {
            return;
        }
        let read = |text: &mut ChartText| {
            if let Some(font) = &look.font {
                text.font.clone_from(font);
            }
            if let Some(size) = look.size {
                let size = f64::from(size) * 10.0 / times;
                text.size = size.round().clamp(1000.0, 1_000_000.0) as u32;
            }
            if let Some(color) = look.color {
                text.color = Rgba::rgb(color.0, color.1, color.2);
            }
            if let Some(bold) = look.bold {
                text.set_face(if bold { 700 } else { 400 });
            }
            text.italic = look.italic.unwrap_or(text.italic);
            text.underline = look.underline.unwrap_or(text.underline);
            text.strikethrough = look.strike.unwrap_or(text.strikethrough);
        };
        let mut text = self.chart.text_of(part).clone();
        read(&mut text);
        // The title is bold unless it says another face.
        if part == ChartPart::Title || text != *self.chart.text_of(part) {
            read(self.chart.text_of_mut(part));
        }
    }

    fn number(&self, code: Option<&str>) -> NumberStyle {
        NumberStyle {
            format: code.and_then(|code| formats::read(code, self.forms, self.locale)),
            ..NumberStyle::default()
        }
    }

    /// What is around the series.
    fn whole(&mut self, source: &c::Chart) {
        self.text(ChartPart::Chart, &source.text, 1.0);
        let title = source.title.as_ref();
        let words = title.map_or("", |title| &title.words);
        self.chart.set_title(ChartTitle::Chart, words);
        if let Some(title) = title {
            self.text(ChartPart::Title, &title.text, TITLE);
            if let Some(fill) = self.behind(&title.look) {
                self.chart.text_of_mut(ChartPart::Title).background = Some(fill);
            }
        }
        self.chart.legend = source.legend.is_some();
        if let Some(legend) = &source.legend {
            self.text(ChartPart::Legend, &legend.text, 1.0);
            let fill = self.behind(&legend.look);
            let look = &mut self.chart.legend_look;
            look.place = legend.place.map(|place| place.map(Num));
            look.fill = fill;
            look.stroke = line(&legend.look, None);
            look.shadow = shadow(legend.look.shadow);
        }
        match source.view.filter(|_| self.chart.kind.has_3d()) {
            Some(view) => {
                self.chart.three_d = true;
                self.chart.scene.pitch = view.pitch.clamp(0, 45) as i8;
                let yaw = view.yaw.rem_euclid(360);
                if self.chart.kind.is_round() {
                    self.chart.pie.rotation = yaw as u16;
                } else {
                    let yaw = if yaw > 180 { yaw - 360 } else { yaw };
                    self.chart.scene.yaw = yaw.clamp(-45, 45) as i8;
                }
            }
            None => {
                self.chart.background = self.behind(&source.plot);
                self.chart.border = line(&source.plot, None);
            }
        }
    }

    /// What the first group says of all the series.
    fn group(&mut self, group: &c::Group) {
        let chart = &mut *self.chart;
        if chart.kind.has_bars() {
            // The room that Office leaves when a file says none.
            chart.set_gap = group.gap.unwrap_or(150);
            if !chart.kind.is_stacked() && !chart.three_d {
                chart.bar_gap = (-i16::from(group.overlap.unwrap_or(0))).clamp(0, 100) as u16;
            }
            if group.cylinders {
                chart.scene.bar_shape = BarShape::Cylinder;
            }
        }
        if chart.kind.is_round() && !chart.three_d {
            chart.pie.rotation = group.first_angle % 360;
        }
        if let c::Drawn::Ring(hole) = group.drawn {
            chart.inner_radius = hole.min(99);
        }
        if group.grouping == c::Grouping::Percent && chart.kind.is_stacked() {
            chart.value_axis.scale = Scale::Percent;
        }
        if group.drawn == c::Drawn::Radar {
            chart.radar.style = RadarStyle::Line;
        }
        if group.drawn != c::Drawn::Bubbles {
            return;
        }
        let scale = f64::from(group.bubble_scale.unwrap_or(100)) / BUBBLES;
        chart.bubble.scale = scale.round().clamp(10.0, 300.0) as u16;
        chart.bubble.by_diameter = group.by_width;
        chart.bubble.negative = group.negative_bubbles;
    }

    fn axes(&mut self, source: &c::Chart, group: &c::Group) {
        let find = |id: Option<&u32>| {
            let id = id?;
            source.axes.iter().find(|axis| axis.id == *id)
        };
        let of = |group: &c::Group, first: bool| {
            let axes = group.axes.iter().filter_map(|id| find(Some(id)));
            let mut axes = axes.filter(|axis| axis.kind != c::AxisKind::Series);
            let values = |axis: &&c::Axis| axis.kind == c::AxisKind::Values;
            match (has_x(group.drawn), first) {
                (true, true) => axes.next(),
                (true, false) => axes.nth(1),
                (false, true) => axes.find(|axis| !values(axis)),
                (false, false) => axes.find(values),
            }
        };
        if let Some(axis) = of(group, true) {
            if has_x(group.drawn) {
                self.value_axis(axis, AxisId::X);
            } else {
                self.category_axis(axis);
            }
            self.title(
                axis,
                ChartTitle::CategoryAxis,
                match has_x(group.drawn) {
                    true => AxisId::X,
                    false => AxisId::Category,
                },
            );
        }
        if let Some(axis) = of(group, false) {
            self.value_axis(axis, AxisId::Value);
            self.title(axis, ChartTitle::ValueAxis, AxisId::Value);
        }
        let second = source.groups.iter().find(|group| is_second(source, group));
        if self.chart.kind == ChartKind::TwoAxis
            && let Some(axis) = second.and_then(|group| of(group, false))
        {
            self.value_axis(axis, AxisId::Second);
            self.title(axis, ChartTitle::SecondAxis, AxisId::Second);
        }
    }

    fn title(&mut self, axis: &c::Axis, title: ChartTitle, id: AxisId) {
        let own = axis.title.as_ref().filter(|_| !axis.hidden);
        let words = own.map_or("", |own| &own.words);
        self.chart.set_title(title, words);
        if let Some(own) = own {
            self.text(ChartPart::AxisName(id), &own.text, 1.0);
        }
    }

    fn value_axis(&mut self, source: &c::Axis, id: AxisId) {
        self.text(ChartPart::Axis(id), &source.text, 1.0);
        let number = self.number(source.code.as_deref());
        let Some(axis) = self.chart.values_on_mut(id) else {
            return;
        };
        let shown = !source.hidden;
        axis.labels = shown && source.labels;
        axis.label_angle = angle(&source.text);
        axis.line = shown && line(&source.look, Some(Border::solid(750, AXIS))).is_some();
        // Office draws the marks of an axis with its line.
        let marks = |marks| place_of(marks).filter(|_| axis.line);
        let (ticks, minor) = (marks(source.marks), marks(source.minor_marks));
        axis.ticks = ticks.is_some();
        axis.minor_ticks = minor.is_some();
        axis.tick_place = ticks.or(minor).unwrap_or_default();
        axis.number = number;
        let grid = |look: &Option<c::Look>, usual: ChartLine| {
            let look = look.as_ref()?;
            let line = line(look, Some(usual.line))?;
            let shadow = shadow(look.shadow);
            Some(ChartLine { line, shadow })
        };
        let major = grid(&source.grid, ChartLine::GRID);
        let minor = grid(&source.minor_grid, ChartLine::MINOR_GRID);
        axis.gridlines = major.is_some();
        axis.minor_gridlines = minor.is_some();
        axis.grid = major.unwrap_or(axis.grid);
        axis.minor_grid = minor.unwrap_or(axis.minor_grid);
        if source.log.is_some() {
            axis.scale = Scale::Logarithmic;
        }
        [axis.min, axis.max] = [source.min, source.max].map(|end| end.map(Num));
        if let (Some(min), Some(max), Some(step)) = (source.min, source.max, source.major)
            && max > min
        {
            let steps = ((max - min) / step).round();
            axis.steps = Some(steps.clamp(1.0, 100.0) as u8);
        }
        if let (Some(step), Some(minor)) = (source.major, source.minor) {
            axis.minor_steps = (step / minor - 1.0).round().clamp(1.0, 9.0) as u8;
        }
    }

    fn category_axis(&mut self, source: &c::Axis) {
        self.text(ChartPart::Axis(AxisId::Category), &source.text, 1.0);
        let shown = !source.hidden;
        let radar = self.chart.kind == ChartKind::Radar;
        let axis = &mut self.chart.category_axis;
        let lined = shown && line(&source.look, Some(Border::solid(750, AXIS))).is_some();
        let grid = source.grid.as_ref().and_then(|look| {
            let line = line(look, Some(ChartLine::GRID.line))?;
            let shadow = shadow(look.shadow);
            Some(ChartLine { line, shadow })
        });
        axis.labels = shown && source.labels;
        axis.label_angle = angle(&source.text);
        axis.fit = source.every.is_none();
        axis.every = source
            .every
            .map_or(1, |every| every.clamp(1, 65_535) as u16);
        let ticks = place_of(source.marks).filter(|_| lined);
        axis.ticks = ticks.is_some();
        axis.tick_place = ticks.unwrap_or_default();
        if radar {
            axis.line = grid.is_some();
            axis.radial = grid.unwrap_or(axis.radial);
        } else {
            axis.line = lined;
            axis.gridlines = grid.is_some();
            axis.grid = grid.unwrap_or(axis.grid);
        }
    }

    /// Gives a series or a slice the color that Office does, which `look` may
    /// change: the ones of the theme in turn, darker each second time.
    fn colored(&mut self, s: usize) {
        if let Some(color) = self.accents.get(s % self.accents.len().max(1)) {
            let color = Rgba::rgb(color.0, color.1, color.2);
            let dark = s / self.accents.len() % 2 == 1;
            let color = if dark { darker(color) } else { color };
            self.chart.series[s].fill = SeriesFill::Color(color);
        }
    }

    /// A series of a chart that is not round.
    fn series(&mut self, group: &c::Group, source: &c::Series, s: usize, second: bool) {
        while self.chart.series.len() <= s {
            let next = SeriesStyle::nth(self.chart.series.len());
            self.chart.series.push(next);
        }
        self.colored(s);
        let kind = self.chart.kind;
        let drawn = match group.drawn {
            c::Drawn::Lines => SeriesKind::Line,
            c::Drawn::Areas => SeriesKind::Area,
            _ => SeriesKind::Column,
        };
        if matches!(kind, ChartKind::Mixed | ChartKind::TwoAxis) {
            self.chart.series[s].kind = drawn;
        }
        if kind == ChartKind::TwoAxis && self.chart.on_second_axis(s) != second {
            self.chart.series[s].second_axis = Some(second);
        }
        let lines = matches!(
            group.drawn,
            c::Drawn::Lines | c::Drawn::Points | c::Drawn::Radar
        );
        match lines {
            true => self.line_series(source, s),
            false => self.filled_series(source, s),
        }
        let cast = shadow(source.look.shadow);
        let style = &mut self.chart.series[s];
        style.shadow = cast.is_some();
        style.shadow_look = cast.unwrap_or(style.shadow_look);
        if let Some(labels) = &source.labels {
            self.labels(labels, s, lines);
        }
        if self.chart.three_d {
            return;
        }
        let style = &mut self.chart.series[s];
        if kind.has_trendlines() {
            let color = style.color();
            style.trend = source.trend.as_ref().map(|trend| trendline(trend, color));
        }
        if kind.has_error_bars() {
            for errors in &source.errors {
                match errors.along_x && kind.has_x_values() {
                    true => style.x_errors = error_bars(errors),
                    false => style.errors = error_bars(errors),
                }
            }
        }
    }

    fn line_series(&mut self, source: &c::Series, s: usize) {
        let marker = source.marker.clone().unwrap_or_default();
        let filled = marker.look.fill.as_ref().map(|fill| self.fill(fill));
        let scatter = self.chart.kind == ChartKind::Scatter;
        let style = &mut self.chart.series[s];
        let usual = Border {
            width: 2_250,
            color: style.color(),
            style: LineStyle::Solid,
        };
        let line = line(&source.look, Some(usual));
        (style.no_line, style.connect) = (!scatter && line.is_none(), scatter && line.is_some());
        let mark = filled.as_ref().and_then(CellFill::one_color);
        if let Some(color) = line.map(|line| line.color).or(mark) {
            style.fill = SeriesFill::Color(color);
        }
        if let Some(line) = line {
            (style.line_width, style.line_style) = (line.width, line.style);
        }
        style.symbol_fill = filled
            .filter(|fill| *fill != CellFill::Color(style.color()))
            .map(|fill| SeriesFill::from(Some(fill)));
        style.curved = source.smooth;
        style.symbol = match marker.symbol {
            None => Symbol::None,
            Some(c::Symbol::Square) => Symbol::Square,
            Some(c::Symbol::Diamond) => Symbol::Diamond,
            Some(c::Symbol::Triangle) => Symbol::Triangle,
            Some(c::Symbol::Circle | c::Symbol::Automatic) => Symbol::Circle,
        };
        style.symbol_size = marker.size.unwrap_or(5);
        style.symbol_stroke = marker.look.line.flatten().map(border);
    }

    fn filled_series(&mut self, source: &c::Series, s: usize) {
        let radar = self.chart.kind == ChartKind::Radar;
        let fill = source.look.fill.as_ref().map(|fill| self.fill(fill));
        if let Some(fill) = fill {
            // Desk fills a radar with this part of the opacity it shows.
            let part = if radar { f64::from(RADAR_OPACITY) } else { 1.0 };
            let whole = |color: Rgba| Rgba {
                a: (f64::from(color.a) / part).ceil().min(255.0) as u8,
                ..color
            };
            let (mut fill, opacity) = apart(fill, &source.look);
            let opacity = (opacity / part).min(100.0);
            match &mut fill {
                SeriesFill::Fill(CellFill::Gradient { from, to, .. }) => {
                    (*from, *to) = (whole(*from), whole(*to));
                }
                SeriesFill::Fill(CellFill::Advanced(gradient)) => {
                    let stops = gradient.stops.iter_mut();
                    stops.for_each(|stop| stop.color = whole(stop.color));
                }
                _ => {}
            }
            if fill == SeriesFill::Fill(CellFill::NOTHING) {
                fill = SeriesFill::from(None);
            }
            let style = &mut self.chart.series[s];
            style.fill = fill;
            style.opacity = opacity.round() as u8;
        }
        if radar {
            self.chart.series[s].symbol = Symbol::None;
            let line = line(&source.look, None);
            if source.look.line.is_some() && self.chart.line(&self.chart.series[s]) != line {
                self.chart.set_line(s, line);
            }
        } else if let Some(line) = source.look.line {
            self.outline(s, line);
        }
    }

    /// Gives a series or a slice the line around it, when it is not what it has.
    fn outline(&mut self, s: usize, line: Option<c::Stroke>) {
        let line = line.map(border);
        if self.chart.outline(&self.chart.series[s]) != line {
            self.chart.set_outline(s, line);
        }
    }

    /// The labels of the values of a series.
    fn labels(&mut self, source: &c::Labels, s: usize, lines: bool) {
        let bubble = self.chart.kind == ChartKind::Bubble;
        let points = self.chart.kind.has_x_values();
        let number = self.number(source.code.as_deref());
        let labels = &mut self.chart.series[s].labels;
        labels.show = source.value || source.size || (points && source.category);
        labels.series_name = source.series;
        labels.number = number;
        labels.value = match () {
            _ if !points => None,
            _ if source.value => bubble.then_some(PointValue::Y),
            _ if source.size => None,
            _ => source.category.then_some(PointValue::X),
        };
        if lines || bubble {
            labels.place = match source.place {
                // The middle is where Desk has those of the bubbles.
                None | Some(c::Place::Center) if bubble => None,
                place => Some(match place {
                    Some(c::Place::Above | c::Place::OutsideEnd) => PointPlace::Top,
                    Some(c::Place::Below) => PointPlace::Bottom,
                    Some(c::Place::Left) => PointPlace::Left,
                    Some(c::Place::Center | c::Place::InsideEnd | c::Place::InsideBase) => {
                        PointPlace::Middle
                    }
                    Some(c::Place::Right) | None => PointPlace::Right,
                }),
            };
        } else {
            labels.position = match source.place {
                Some(c::Place::InsideEnd) => LabelPosition::InsideEnd,
                Some(c::Place::InsideBase) => LabelPosition::InsideBase,
                Some(c::Place::OutsideEnd) => LabelPosition::Outside,
                Some(c::Place::Center) => LabelPosition::Middle,
                _ if self.chart.kind.is_stacked() => LabelPosition::Middle,
                _ => LabelPosition::Outside,
            };
        }
        self.text(ChartPart::Series(s), &source.text, LABELS);
    }

    /// The slices of a pie or a donut.
    fn slices(&mut self, source: &c::Series) {
        let count = self.chart.series_count();
        for s in 0..count {
            self.chart.series.push(SeriesStyle::nth(s));
            self.colored(s);
        }
        (self.chart.pie.series_names, self.chart.pie.percentages) = (false, false);
        self.chart.pie.group_shadow = false;
        let points: std::collections::HashMap<u32, &c::Point> = (source.points.iter())
            .map(|point| (point.index, point))
            .collect();
        let mut distance = None;
        let nothing = c::Point::default();
        for s in 0..count {
            let point = *points.get(&(s as u32)).unwrap_or(&&nothing);
            let fill = point.look.fill.as_ref().or(source.look.fill.as_ref());
            let fill = fill.map(|fill| apart(self.fill(fill), &point.look));
            let lined = point.look.line.or(source.look.line);
            let cast = shadow(point.look.shadow.or(source.look.shadow));
            let labels = point.labels.as_ref().or(source.labels.as_ref());
            let number = labels.map(|labels| {
                let mut number = self.number(labels.code.as_deref());
                if labels.percent && !matches!(number.format, Some(Format::Percent { .. })) {
                    number.format = Some(Format::Percent {
                        decimals: Some(0),
                        thousands: true,
                        negative: desk_table::Negative::Minus,
                    });
                }
                number
            });
            let slice = &mut self.chart.series[s];
            if let Some((fill, opacity)) = fill {
                (slice.fill, slice.opacity) = (fill, opacity.round() as u8);
            }
            let explode = point.explosion.unwrap_or(source.explosion);
            slice.explode = explode.min(100) as u8;
            slice.shadow = cast.is_some();
            slice.shadow_look = cast.unwrap_or(slice.shadow_look);
            if let Some(labels) = labels {
                slice.labels.show = labels.value || labels.percent;
                slice.labels.series_name = labels.category;
                slice.labels.number = number.unwrap_or_default();
                distance = distance.or(match labels.place {
                    Some(c::Place::Center) => Some(50),
                    Some(c::Place::InsideEnd) => Some(70),
                    Some(c::Place::OutsideEnd) => Some(120),
                    _ => None,
                });
            }
            if let Some(line) = lined {
                self.outline(s, line);
            }
            if let Some(labels) = labels {
                self.text(ChartPart::Series(s), &labels.text, 1.0);
            }
        }
        // Office finds a place for each label when the file says none, inside
        // where there is room.
        self.chart.pie.label_distance = distance.unwrap_or(70);
    }
}

/// The fill of a series and its opacity in percent: that of a color is apart from
/// it in Desk.
fn apart(fill: CellFill, look: &c::Look) -> (SeriesFill, f64) {
    let whole = match (&fill, &look.fill) {
        (CellFill::Color(color), _) => {
            let opacity = f64::from(color.a) / 2.55;
            return (SeriesFill::Color(Rgba { a: 255, ..*color }), opacity);
        }
        (CellFill::Image { .. }, Some(c::Fill::Picture { opacity, .. })) => {
            f64::from(*opacity) / 1000.0
        }
        _ => 100.0,
    };
    (SeriesFill::Fill(fill), whole)
}

fn place_of(marks: c::Marks) -> Option<TickPlace> {
    match marks {
        c::Marks::None => None,
        c::Marks::In => Some(TickPlace::Inside),
        c::Marks::Out => Some(TickPlace::Outside),
        c::Marks::Cross => Some(TickPlace::Centered),
    }
}

/// The trendline of a series of a color.
fn trendline(source: &c::Trend, series: Rgba) -> Trendline {
    let usual = Border {
        width: 1_500,
        color: series,
        style: LineStyle::Dotted,
    };
    let line = line(&source.look, Some(usual)).unwrap_or(Border { width: 0, ..usual });
    let kind = match source.kind {
        c::TrendKind::Linear => TrendKind::Linear,
        c::TrendKind::Logarithmic => TrendKind::Logarithmic,
        c::TrendKind::Polynomial(degree) => TrendKind::Polynomial(degree.clamp(2, 6)),
        c::TrendKind::Power => TrendKind::Power,
        c::TrendKind::Exponential => TrendKind::Exponential,
        c::TrendKind::MovingAverage(points) => TrendKind::MovingAverage(points.clamp(2, 255) as u8),
    };
    let name = source.name.as_deref().unwrap_or_default();
    Trendline {
        show_equation: source.equation,
        show_r_squared: source.r_squared,
        label: name.chars().take(MAX_LABEL).collect(),
        color: Some(line.color).filter(|color| *color != darker(series)),
        width: line.width,
        style: line.style,
        shadow: shadow(source.look.shadow),
        ..Trendline::new(kind)
    }
}

fn error_bars(source: &c::Errors) -> Option<ErrorBars> {
    let line = line(&source.look, Some(ChartLine::ERROR_BAR.line))?;
    let amount = match &source.amount {
        c::ErrorAmount::Fixed(amount) => ErrorAmount::Fixed(Num(*amount)),
        c::ErrorAmount::Percent(amount) => ErrorAmount::Percent(Num(*amount)),
        c::ErrorAmount::Deviations(times) => ErrorAmount::StandardDeviation(Num(*times)),
        c::ErrorAmount::StandardError => ErrorAmount::StandardError,
        c::ErrorAmount::Each(over, under) => {
            let at =
                |side: &[Option<f64>], i: usize| Num(side.get(i).copied().flatten().unwrap_or(0.0));
            let points = 0..over.len().max(under.len());
            ErrorAmount::Custom(points.map(|i| (at(over, i), at(under, i))).collect())
        }
    };
    Some(ErrorBars {
        direction: match (source.over, source.under) {
            (true, false) => ErrorDirection::Positive,
            (false, true) => ErrorDirection::Negative,
            _ => ErrorDirection::Both,
        },
        line: ChartLine {
            line,
            shadow: shadow(source.look.shadow),
        },
        ends: if source.ends {
            LineEnd::Bar
        } else {
            LineEnd::None
        },
        ..ErrorBars::new(amount)
    })
}

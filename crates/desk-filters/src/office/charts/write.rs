// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! A chart of the model as one of Office.

use desk_chart::{
    AxisId, AxisSide, CategoryAxis, Chart, ChartKind, ChartLine, ChartPart, ErrorAmount, ErrorBars,
    ErrorDirection, LabelPosition, NumberStyle, PointPlace, PointValue, RADAR_OPACITY, RadarStyle,
    Scale, SeriesFill, SeriesKind, SeriesStyle, Symbol, TickPlace, TrendKind, Trendline, ValueAxis,
    darker,
};
use desk_model::{ImageFill, Picture, Rgba, Shadow};
use desk_ooxml::chart as c;
use desk_table::{Border, CellFill, Format, LineEnd, LineStyle, Locale};

use super::super::formats;
use super::super::units::{emu, rgb};
use super::{BUBBLES, DEGREE, LABELS, TITLE};
use crate::charts::AXIS;

/// The numbers of the axes: those of the categories or of x, of the values, the
/// second ones, and that of the series of a chart in 3D.
const FIRST: u32 = 111;
const VALUES: u32 = 112;
const HIDDEN: u32 = 113;
const SECOND: u32 = 114;
const DEPTH: u32 = 115;

/// A chart of the model, of a size in points. `media` puts a picture in the file
/// and gives its place; none for one that Office does not show.
pub(crate) fn write(
    chart: &Chart,
    size: (f64, f64),
    locale: &Locale,
    media: &mut dyn FnMut(&Picture) -> Option<usize>,
) -> c::Chart {
    let mut writing = Writing {
        chart: &chart.formatted(),
        locale,
        media,
    };
    writing.whole(size)
}

struct Writing<'a> {
    chart: &'a Chart,
    locale: &'a Locale,
    media: &'a mut dyn FnMut(&Picture) -> Option<usize>,
}

/// A color, of an opacity in percent.
fn paint(color: Rgba, opacity: f64) -> c::Paint {
    let opacity = f64::from(color.a) / 255.0 * opacity / 100.0;
    let opacity = opacity.clamp(0.0, 1.0) * f64::from(c::OPAQUE);
    (rgb(color), opacity.round() as u32)
}

fn stroke(line: Option<Border>) -> Option<c::Stroke> {
    let line = line.filter(|line| line.width > 0 && line.color.a > 0)?;
    Some(c::Stroke {
        color: paint(line.color, 100.0),
        width: (f64::from(line.width) * 12.7).round() as i64,
        dash: match line.style {
            LineStyle::Solid => c::Dash::Solid,
            LineStyle::Dashed => c::Dash::Dash,
            LineStyle::Dotted => c::Dash::Dot,
        },
    })
}

fn shadow(shadow: Option<Shadow>) -> Option<c::Shadow> {
    let shadow = shadow?;
    Some(c::Shadow {
        color: paint(shadow.color, f64::from(shadow.opacity)),
        blur: emu(shadow.blur),
        distance: emu(shadow.offset),
        direction: -i64::from(shadow.angle) * DEGREE,
    })
}

/// The look of a line alone.
fn ruled(line: &ChartLine) -> c::Look {
    c::Look {
        fill: None,
        line: Some(stroke(Some(line.line))),
        shadow: shadow(line.shadow),
    }
}

impl Writing<'_> {
    /// A fill, of an opacity in percent.
    fn fill(&mut self, fill: &CellFill, opacity: f64) -> c::Fill {
        // Angles go clockwise in Office, and counterclockwise in Desk.
        let line = |angle: i32| c::GradientWay::Line((36_000 - i64::from(angle)) * DEGREE / 100);
        match fill {
            fill if *fill == CellFill::NOTHING => c::Fill::None,
            CellFill::Color(color) => c::Fill::Solid(paint(*color, opacity)),
            CellFill::Gradient { from, to, angle } => c::Fill::Gradient {
                stops: vec![(0, paint(*from, opacity)), (c::OPAQUE, paint(*to, opacity))],
                way: line(*angle),
            },
            CellFill::Advanced(gradient) => {
                let stop = |stop: &desk_table::GradientStop| {
                    (u32::from(stop.at) * 100, paint(stop.color, opacity))
                };
                c::Fill::Gradient {
                    stops: gradient.stops.iter().map(stop).collect(),
                    way: match gradient.center {
                        Some((x, y)) => {
                            c::GradientWay::Point(u32::from(x) * 100, u32::from(y) * 100)
                        }
                        None => line(gradient.angle),
                    },
                }
            }
            CellFill::Image { picture, mode, .. } => match (self.media)(picture) {
                Some(media) => c::Fill::Picture {
                    media,
                    fit: match mode {
                        ImageFill::Tile(percent) => c::PictureFit::Tile(u32::from(*percent) * 1000),
                        _ => c::PictureFit::Stretch,
                    },
                    opacity: (opacity * 1000.0).round() as u32,
                },
                None => c::Fill::Solid(paint(AXIS, opacity)),
            },
        }
    }

    fn series_fill(&mut self, fill: &SeriesFill, opacity: f64) -> c::Fill {
        match fill.as_fill() {
            Some(fill) => self.fill(&fill, opacity),
            None => c::Fill::None,
        }
    }

    fn behind(&mut self, fill: Option<&CellFill>) -> c::Fill {
        fill.map_or(c::Fill::None, |fill| self.fill(fill, 100.0))
    }

    /// The text of a part, so many times as big as it says, turned
    /// counterclockwise by some degrees.
    fn text(&self, part: ChartPart, times: f64, angle: i16) -> c::TextLook {
        let text = self.chart.text_of(part);
        let bold = match part {
            ChartPart::Title => self.chart.title_face() >= 600,
            _ => text.bold,
        };
        c::TextLook {
            font: (!text.font.is_empty()).then(|| text.font.clone()),
            size: Some((f64::from(text.size) / 10.0 * times).round() as u32),
            bold: Some(bold),
            italic: Some(text.italic),
            underline: Some(text.underline),
            strike: Some(text.strikethrough),
            color: Some(rgb(text.color)),
            rotation: (angle != 0).then_some(-i64::from(angle) * DEGREE),
        }
    }

    /// The code of a style of numbers; none for those as they are in the data.
    fn code(&self, style: &NumberStyle, like: f64) -> Option<String> {
        if *style == NumberStyle::default() {
            return None;
        }
        let plain = Format::Number {
            decimals: None,
            thousands: true,
            negative: desk_table::Negative::Minus,
        };
        let format = style.format.as_ref().unwrap_or(&plain);
        let around = (style.prefix.as_str(), style.suffix.as_str());
        formats::code(format, like, around, self.locale)
    }

    fn whole(&mut self, size: (f64, f64)) -> c::Chart {
        let chart = self.chart;
        let title = chart.title.as_deref().filter(|title| !title.is_empty());
        let title = title.map(|words| {
            let fill = chart.text_of(ChartPart::Title).background.as_ref();
            c::Title {
                words: words.to_owned(),
                text: self.text(ChartPart::Title, TITLE, 0),
                look: c::Look {
                    fill: fill.map(|fill| self.fill(fill, 100.0)),
                    ..c::Look::default()
                },
            }
        });
        let legend = chart.legend.then(|| {
            let look = &chart.legend_look;
            let (width, height) = size;
            let placed = look.placed(width, height);
            c::Legend {
                place: placed.map(|[x, y, wide]| [x / width, y / height, wide / width]),
                look: c::Look {
                    fill: Some(self.behind(look.fill.as_ref())),
                    line: Some(stroke(look.stroke)),
                    shadow: shadow(look.shadow),
                },
                text: self.text(ChartPart::Legend, 1.0, 0),
            }
        });
        let flat = !chart.three_d;
        c::Chart {
            title,
            view: chart.three_d.then(|| c::View {
                pitch: i32::from(chart.scene.pitch),
                // A pie in 3D is turned as it is in 2D.
                yaw: match chart.kind.is_round() {
                    true => i32::from(chart.pie.rotation),
                    false => i32::from(chart.scene.yaw),
                },
            }),
            groups: self.groups(),
            axes: self.axes(),
            plot: c::Look {
                fill: Some(self.behind(chart.background.as_ref().filter(|_| flat))),
                line: Some(stroke(chart.border.filter(|_| flat))),
                shadow: None,
            },
            legend,
            accents: Vec::new(),
            look: c::Look {
                fill: Some(c::Fill::None),
                line: Some(None),
                shadow: None,
            },
            text: self.text(ChartPart::Chart, 1.0, 0),
        }
    }

    fn groups(&mut self) -> Vec<c::Group> {
        let chart = self.chart;
        let count = chart.series_count();
        let grouping = match chart.value_axis.scale {
            _ if !chart.kind.is_stacked() => c::Grouping::Apart,
            Scale::Percent => c::Grouping::Percent,
            _ => c::Grouping::Stacked,
        };
        let plain = |drawn, series| c::Group {
            drawn,
            grouping,
            series,
            axes: vec![FIRST, VALUES],
            ..c::Group::default()
        };
        if chart.kind.is_round() {
            let drawn = match chart.kind {
                ChartKind::Donut => c::Drawn::Ring(chart.inner_radius),
                _ => c::Drawn::Pie,
            };
            return vec![c::Group {
                first_angle: chart.pie.rotation % 360,
                axes: Vec::new(),
                ..plain(drawn, vec![self.slices()])
            }];
        }
        if chart.kind.has_x_values() {
            let bubbles = chart.kind == ChartKind::Bubble;
            let points = chart.point_series();
            let series = (0..).zip(&points).map(|(order, points)| {
                let mut series = self.series(points.y, order, Some(points.x));
                series.x = Some(self.values(points.x));
                series.sizes = points.size.map(|size| self.values(size));
                series
            });
            let series = series.collect();
            let options = &chart.bubble;
            let scale = f64::from(options.scale) * BUBBLES;
            return vec![c::Group {
                bubble_scale: bubbles.then_some(scale.round() as u16),
                by_width: options.by_diameter,
                negative_bubbles: options.negative,
                ..plain(
                    match bubbles {
                        true => c::Drawn::Bubbles,
                        false => c::Drawn::Points,
                    },
                    series,
                )
            }];
        }
        if chart.kind == ChartKind::Radar {
            let series = (0..count).map(|s| self.series(s, s as u32, None));
            let series = series.collect();
            return vec![match chart.radar.style {
                RadarStyle::Line => plain(c::Drawn::Radar, series),
                _ => plain(c::Drawn::FilledRadar, series),
            }];
        }
        // The areas are behind the columns, and the lines before them.
        let mut groups = Vec::new();
        for second in [false, true] {
            for kind in [SeriesKind::Area, SeriesKind::Column, SeriesKind::Line] {
                let own =
                    |s: &usize| chart.drawn_as(*s) == kind && chart.on_second_axis(*s) == second;
                let series = (0..count).filter(own);
                let series = series.map(|s| self.series(s, s as u32, None));
                let series: Vec<_> = series.collect();
                if series.is_empty() {
                    continue;
                }
                let drawn = match kind {
                    SeriesKind::Area => c::Drawn::Areas,
                    SeriesKind::Line => c::Drawn::Lines,
                    SeriesKind::Column if chart.kind.is_horizontal() => c::Drawn::Bars,
                    SeriesKind::Column => c::Drawn::Columns,
                };
                let mut group = plain(drawn, series);
                if second {
                    group.axes = vec![HIDDEN, SECOND];
                } else if self.is_deep() {
                    group.axes.push(DEPTH);
                }
                if kind == SeriesKind::Column {
                    group.gap = Some(chart.set_gap);
                    group.overlap = Some(match chart.kind.is_stacked() {
                        true => 100,
                        false => -(chart.bar_gap.min(100) as i8),
                    });
                    group.cylinders = chart.scene.bar_shape == desk_chart::BarShape::Cylinder;
                }
                groups.push(group);
            }
        }
        groups
    }

    /// Whether the series of a chart in 3D are one behind the other.
    fn is_deep(&self) -> bool {
        self.chart.three_d && matches!(self.chart.kind, ChartKind::Line | ChartKind::Area)
    }

    fn values(&self, s: usize) -> c::Values {
        let categories = 0..self.chart.category_count();
        categories.map(|c| self.chart.value(s, c)).collect()
    }

    fn categories(&self) -> Vec<String> {
        let categories = 0..self.chart.category_count();
        let name = |c| self.chart.category_name(c).to_owned();
        categories.map(name).collect()
    }

    /// A series of a chart that is not round, and the one with its values along
    /// x.
    fn series(&mut self, s: usize, order: u32, x: Option<usize>) -> c::Series {
        let chart = self.chart;
        let style = chart.style(s);
        let kind = match chart.kind {
            ChartKind::Scatter => SeriesKind::Line,
            ChartKind::Radar if chart.radar.style == RadarStyle::Line => SeriesKind::Line,
            _ => chart.drawn_as(s),
        };
        let color = style.color();
        let mut marker = None;
        let mut look = c::Look {
            shadow: shadow(style.cast()),
            ..c::Look::default()
        };
        if kind == SeriesKind::Line {
            look.line = Some(stroke(chart.line(&style)));
            marker = Some(self.marker(&style, color));
        } else {
            let faint = chart.kind == ChartKind::Radar;
            let part = if faint { f64::from(RADAR_OPACITY) } else { 1.0 };
            look.fill = Some(self.series_fill(&style.fill, f64::from(style.opacity) * part));
            look.line = Some(stroke(match chart.kind {
                ChartKind::Radar if chart.radar.style == RadarStyle::Area => None,
                ChartKind::Radar => chart.line(&style),
                _ => chart.outline(&style),
            }));
        }
        let values = self.values(s);
        c::Series {
            order,
            name: Some(chart.series_name(s).to_owned()),
            categories: match x {
                Some(_) => Vec::new(),
                None => self.categories(),
            },
            labels: self.labels(&style, s, kind, &values),
            values,
            look,
            marker,
            trend: (style.trend.as_ref())
                .filter(|_| chart.kind.has_trendlines())
                .map(|trend| trendline(trend, color)),
            errors: [(false, &style.errors), (true, &style.x_errors)]
                .into_iter()
                .filter(|(along_x, _)| chart.kind.has_error_bars() && (!along_x || x.is_some()))
                .filter_map(|(along_x, errors)| Some(error_bars(errors.as_ref()?, along_x)))
                .collect(),
            smooth: style.curved,
            ..c::Series::default()
        }
    }

    fn marker(&mut self, style: &SeriesStyle, color: Rgba) -> c::Marker {
        let symbol = match style.symbol {
            Symbol::None => None,
            Symbol::Circle => Some(c::Symbol::Circle),
            Symbol::Square => Some(c::Symbol::Square),
            Symbol::Diamond => Some(c::Symbol::Diamond),
            // Office has no triangle that points down.
            Symbol::Triangle | Symbol::InvertedTriangle => Some(c::Symbol::Triangle),
        };
        if symbol.is_none() {
            return c::Marker::default();
        }
        let fill = match &style.symbol_fill {
            Some(fill) => self.series_fill(fill, 100.0),
            None => c::Fill::Solid(paint(color, 100.0)),
        };
        c::Marker {
            symbol,
            size: Some(style.mark_size()),
            look: c::Look {
                fill: Some(fill),
                line: Some(stroke(style.symbol_stroke)),
                shadow: None,
            },
        }
    }

    fn labels(
        &self,
        style: &SeriesStyle,
        s: usize,
        kind: SeriesKind,
        values: &[Option<f64>],
    ) -> Option<c::Labels> {
        let labels = &style.labels;
        let named = labels.series_name && self.chart.kind.has_x_values();
        if !labels.show && !named {
            return None;
        }
        let bubble = self.chart.kind == ChartKind::Bubble;
        let size = labels.show && bubble && matches!(labels.value, None | Some(PointValue::Size));
        let along_x = labels.show && labels.value == Some(PointValue::X);
        let place = match (kind, labels.position) {
            (SeriesKind::Column, position) if !bubble => match position {
                LabelPosition::Outside if self.chart.kind.is_stacked() => c::Place::InsideEnd,
                LabelPosition::Outside => c::Place::OutsideEnd,
                LabelPosition::InsideEnd => c::Place::InsideEnd,
                LabelPosition::Middle => c::Place::Center,
                LabelPosition::InsideBase => c::Place::InsideBase,
            },
            _ => match labels.place {
                Some(PointPlace::TopLeft | PointPlace::Top | PointPlace::TopRight) => {
                    c::Place::Above
                }
                Some(PointPlace::Left) => c::Place::Left,
                Some(PointPlace::Middle) => c::Place::Center,
                Some(PointPlace::Right) => c::Place::Right,
                Some(PointPlace::BottomLeft | PointPlace::Bottom | PointPlace::BottomRight) => {
                    c::Place::Below
                }
                None if bubble => c::Place::Center,
                None => c::Place::Above,
            },
        };
        let like = values.iter().copied().flatten().next().unwrap_or(0.0);
        Some(c::Labels {
            // That of the category of a point is its value along x.
            value: labels.show && !size && !along_x,
            category: along_x,
            series: named,
            percent: false,
            size,
            place: Some(place),
            code: self.code(&labels.number, like),
            text: self.text(ChartPart::Series(s), LABELS, 0),
        })
    }

    /// The one series of a pie or a donut, with a point for each slice.
    fn slices(&mut self) -> c::Series {
        let chart = self.chart;
        let count = chart.series_count();
        let shown = (0..count).any(|s| chart.style(s).labels.show || chart.names_slice(s));
        let points = (0..count).map(|s| {
            let style = chart.style(s);
            let number = chart.slice_number(s);
            let percent = matches!(number.format, Some(Format::Percent { .. }));
            let show = style.labels.show;
            let labels = c::Labels {
                value: show && !percent,
                category: chart.names_slice(s),
                percent: show && percent,
                place: Some(match chart.pie.label_distance {
                    0..=60 => c::Place::Center,
                    61..=100 => c::Place::InsideEnd,
                    _ => c::Place::OutsideEnd,
                }),
                code: self.code(&number, chart.value(s, 0).unwrap_or(0.0)),
                text: self.text(ChartPart::Series(s), 1.0, 0),
                ..c::Labels::default()
            };
            c::Point {
                index: s as u32,
                look: c::Look {
                    fill: Some(self.series_fill(&style.fill, f64::from(style.opacity))),
                    line: Some(stroke(chart.outline(&style))),
                    // One shadow of the whole pie is that of all its slices.
                    shadow: shadow(style.cast()),
                },
                explosion: (style.explode > 0).then_some(u16::from(style.explode)),
                labels: shown.then_some(labels),
            }
        });
        let points = points.collect();
        c::Series {
            name: Some(chart.category_name(0).to_owned()),
            categories: (0..count)
                .map(|s| chart.series_name(s).to_owned())
                .collect(),
            values: (0..count).map(|s| chart.value(s, 0)).collect(),
            points,
            ..c::Series::default()
        }
    }

    fn axes(&mut self) -> Vec<c::Axis> {
        let chart = self.chart;
        if chart.kind.is_round() {
            return Vec::new();
        }
        let across = chart.kind.is_horizontal();
        let first = match chart.kind.has_x_values() {
            true => self.value_axis(&chart.x_axis, AxisId::X),
            false => self.category_axis(&chart.category_axis),
        };
        let mut axes = vec![
            c::Axis {
                id: FIRST,
                cross: VALUES,
                side: if across {
                    c::Side::Left
                } else {
                    c::Side::Bottom
                },
                // The first bar of Desk is at the top, and the values at the
                // foot.
                reversed: across,
                ..first
            },
            c::Axis {
                id: VALUES,
                cross: FIRST,
                at_end: across || (chart.three_d && chart.value_axis.side == AxisSide::Right),
                side: if across {
                    c::Side::Bottom
                } else {
                    c::Side::Left
                },
                ..self.value_axis(&chart.value_axis, AxisId::Value)
            },
        ];
        if chart.kind == ChartKind::TwoAxis {
            let second = self.value_axis(&chart.value_axis2, AxisId::Second);
            axes.push(c::Axis {
                id: HIDDEN,
                cross: SECOND,
                hidden: true,
                side: c::Side::Bottom,
                ..c::Axis::default()
            });
            axes.push(c::Axis {
                id: SECOND,
                cross: HIDDEN,
                at_end: true,
                side: c::Side::Right,
                ..second
            });
        }
        if self.is_deep() {
            axes.push(c::Axis {
                id: DEPTH,
                cross: FIRST,
                kind: c::AxisKind::Series,
                hidden: true,
                side: c::Side::Bottom,
                ..c::Axis::default()
            });
        }
        axes
    }

    /// The title of an axis.
    fn axis_title(&self, words: Option<&String>, id: AxisId, angle: i16) -> Option<c::Title> {
        let words = words.filter(|words| !words.is_empty())?;
        Some(c::Title {
            words: words.clone(),
            text: self.text(ChartPart::AxisName(id), 1.0, angle),
            look: c::Look::default(),
        })
    }

    fn value_axis(&self, axis: &ValueAxis, id: AxisId) -> c::Axis {
        let marks = marks(axis.tick_place);
        let percent = axis.scale == Scale::Percent;
        let ends = [axis.min, axis.max].map(|end| end.map(|end| end.0).filter(|_| !percent));
        let step = match (ends, axis.steps) {
            ([Some(min), Some(max)], Some(steps)) if max > min && steps > 0 => {
                let linear = axis.scale == Scale::Linear;
                linear.then(|| (max - min) / f64::from(steps))
            }
            _ => None,
        };
        let parts = f64::from(axis.minor_steps) + 1.0;
        // A title beside the plot goes up along it.
        let along = id == AxisId::X || self.chart.kind.is_horizontal();
        let code = self.code(&axis.number, axis.max.map_or(1.0, |max| max.0));
        c::Axis {
            kind: c::AxisKind::Values,
            log: (axis.scale == Scale::Logarithmic).then_some(10.0),
            min: ends[0],
            max: ends[1],
            major: step,
            minor: step.map(|step| step / parts),
            grid: axis.gridlines.then(|| ruled(&axis.grid)),
            minor_grid: axis.minor_gridlines.then(|| ruled(&axis.minor_grid)),
            title: self.axis_title(axis.title.as_ref(), id, if along { 0 } else { 90 }),
            code: code.or(percent.then(|| "0%".to_owned())),
            marks: if axis.ticks { marks } else { c::Marks::None },
            minor_marks: if axis.minor_ticks {
                marks
            } else {
                c::Marks::None
            },
            labels: axis.labels,
            look: axis_line(axis.line || axis.ticks || axis.minor_ticks),
            text: self.text(ChartPart::Axis(id), 1.0, axis.label_angle),
            ..c::Axis::default()
        }
    }

    fn category_axis(&self, axis: &CategoryAxis) -> c::Axis {
        let radar = self.chart.kind == ChartKind::Radar;
        let grid = match radar {
            // The radial lines show with the line of the axis.
            true => (axis.line || axis.gridlines).then_some(&axis.radial),
            false => axis.gridlines.then_some(&axis.grid),
        };
        let along = !self.chart.kind.is_horizontal();
        let angle = if along { 0 } else { 90 };
        c::Axis {
            kind: c::AxisKind::Categories,
            grid: grid.map(ruled),
            title: self.axis_title(axis.title.as_ref(), AxisId::Category, angle),
            marks: if axis.ticks {
                marks(axis.tick_place)
            } else {
                c::Marks::None
            },
            labels: axis.labels,
            look: axis_line(axis.line || axis.ticks),
            text: self.text(ChartPart::Axis(AxisId::Category), 1.0, axis.label_angle),
            every: (!axis.fit).then_some(u32::from(axis.every.max(1))),
            ..c::Axis::default()
        }
    }
}

fn marks(place: TickPlace) -> c::Marks {
    match place {
        TickPlace::Inside => c::Marks::In,
        TickPlace::Centered => c::Marks::Cross,
        TickPlace::Outside => c::Marks::Out,
    }
}

/// The line of an axis. Its marks go with it in Office.
fn axis_line(shows: bool) -> c::Look {
    let line = shows.then_some(Border::solid(750, AXIS));
    c::Look {
        line: Some(stroke(line)),
        ..c::Look::default()
    }
}

/// The trendline of a series of a color.
fn trendline(trend: &Trendline, color: Rgba) -> c::Trend {
    let line = Border {
        width: trend.width,
        color: trend.color.unwrap_or_else(|| darker(color)),
        style: trend.style,
    };
    c::Trend {
        kind: match trend.kind {
            TrendKind::Linear => c::TrendKind::Linear,
            TrendKind::Logarithmic => c::TrendKind::Logarithmic,
            TrendKind::Polynomial(degree) => c::TrendKind::Polynomial(degree),
            TrendKind::Power => c::TrendKind::Power,
            TrendKind::Exponential => c::TrendKind::Exponential,
            TrendKind::MovingAverage(points) => c::TrendKind::MovingAverage(u16::from(points)),
        },
        name: (!trend.label.is_empty()).then(|| trend.label.clone()),
        look: c::Look {
            fill: None,
            line: Some(stroke(Some(line))),
            shadow: shadow(trend.shadow),
        },
        equation: trend.show_equation,
        r_squared: trend.show_r_squared,
    }
}

fn error_bars(errors: &ErrorBars, along_x: bool) -> c::Errors {
    c::Errors {
        along_x,
        over: errors.direction != ErrorDirection::Negative,
        under: errors.direction != ErrorDirection::Positive,
        amount: match &errors.amount {
            ErrorAmount::Fixed(amount) => c::ErrorAmount::Fixed(amount.0),
            ErrorAmount::Percent(amount) => c::ErrorAmount::Percent(amount.0),
            ErrorAmount::StandardDeviation(times) => c::ErrorAmount::Deviations(times.0),
            ErrorAmount::StandardError => c::ErrorAmount::StandardError,
            ErrorAmount::Custom(own) => c::ErrorAmount::Each(
                own.iter().map(|(over, _)| Some(over.0)).collect(),
                own.iter().map(|(_, under)| Some(under.0)).collect(),
            ),
        },
        ends: errors.ends != LineEnd::None,
        look: ruled(&errors.line),
    }
}

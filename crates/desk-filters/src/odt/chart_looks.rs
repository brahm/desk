// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The look of a chart in its ODF object, for other programs (B-352). Desk
//! itself reads it from `desk:chart`.

use std::sync::Arc;

use desk_chart::{
    AxisId, AxisSide, CategoryAxis, Chart, ChartKind, ChartLine, ChartPart, ErrorAmount, ErrorBars,
    ErrorDirection, LabelPosition, NumberStyle, PointPlace, RADAR_OPACITY, RadarStyle, Scale,
    SeriesFill, SeriesKind, SeriesStyle, Symbol, TickPlace, TrendKind, Trendline, ValueAxis,
    darker, error_lengths,
};
use desk_model::{Picture, Rgba};
use desk_odf as odf;
use desk_table::{Border, CellFill, Format, LineStyle, Locale, Negative};

use super::data_styles;
use super::formats::odf_color;
use super::objects::{fill_with_image, odf_advanced_gradient, odf_gradient};

/// The color of the lines of the axes.
const AXIS: Rgba = Rgba::rgb(0x77, 0x76, 0x7b);

type Attributes = Vec<(&'static str, String)>;

fn flag(on: bool) -> String {
    if on { "true" } else { "false" }.to_owned()
}

/// The looks of a chart while they are made.
struct Looks<'a> {
    chart: &'a Chart,
    /// Its width and its height in points.
    size: (f64, f64),
    locale: &'a Locale,
    /// The path of each picture of the chart in its folder.
    pictures: &'a [String],
    out: odf::ChartLooks,
}

/// The look of a chart, and that of each of its series: those that
/// [`super::tables::export_chart`] writes, by the place of their values in the
/// chart, and of their values along x.
pub(super) fn export(
    chart: &Chart,
    size: (f64, f64),
    locale: &Locale,
    pictures: &[String],
    series: &[(usize, Option<usize>)],
) -> (odf::ChartLooks, Vec<odf::SeriesLook>) {
    let mut looks = Looks {
        chart,
        size,
        locale,
        pictures,
        out: odf::ChartLooks::default(),
    };
    looks.whole();
    let series = match chart.kind.is_round() {
        true => vec![looks.slices()],
        false => series.iter().map(|&(s, x)| looks.series(s, x)).collect(),
    };
    (looks.out, series)
}

impl Looks<'_> {
    /// The text of a part, so many times as big as it says.
    fn text(&self, part: ChartPart, times: f64) -> odf::TextProperties {
        let text = self.chart.text_of(part);
        odf::TextProperties {
            font_family: (!text.font.is_empty()).then(|| text.font.clone()),
            font_size: Some(odf::Length(f64::from(text.size) / 1000.0 * times)),
            font_weight: Some(text.face()),
            italic: Some(text.italic),
            color: Some(odf_color(text.color)),
            underline: text.underline.then_some(odf::Line::Single),
            line_through: text.strikethrough.then_some(odf::Line::Single),
            shadow: text.shadow.map(|own| super::formats::odf_shadow(Some(own))),
            ..odf::TextProperties::default()
        }
    }

    /// Gives a graphic a line, or none.
    fn line(&mut self, g: &mut odf::GraphicProperties, line: Option<Border>) {
        let Some(line) = line.filter(|line| line.width > 0 && line.color.a > 0) else {
            g.stroke = Some("none".into());
            return;
        };
        let dashes = line.style.dashes(1.0);
        g.stroke = Some(if dashes.is_empty() { "solid" } else { "dash" }.into());
        g.stroke_width = Some(odf::Length(f64::from(line.width) / 1000.0));
        g.stroke_color = Some(odf_color(line.color));
        let (Some(dash), Some(gap)) = (dashes.first(), dashes.get(1)) else {
            return;
        };
        let name = match line.style {
            LineStyle::Dotted => "Dots",
            _ => "Dashes",
        };
        if !self.out.dashes.iter().any(|own| own.name == name) {
            self.out.dashes.push(odf::StrokeDash {
                name: name.into(),
                round: false,
                length: Some(odf::DashLength::Widths(f64::from(*dash))),
                distance: Some(odf::DashLength::Widths(f64::from(*gap))),
            });
        }
        g.stroke_dash = Some(name.into());
    }

    /// The look of a line alone.
    fn ruled(&mut self, look: &ChartLine) -> odf::ChartLook {
        let mut out = odf::ChartLook::default();
        self.line(&mut out.properties.graphic, Some(look.line));
        out
    }

    /// The name of a picture of the chart among those of its fills.
    fn image(&mut self, picture: &Picture) -> Option<String> {
        let at = self.chart.pictures().position(|own| own == picture)?;
        let href = self.pictures.get(at)?;
        let images = &mut self.out.fill_images;
        if let Some(known) = images.iter().find(|image| image.href == *href) {
            return Some(known.name.clone());
        }
        let name = format!("Image_{}", images.len() + 1);
        images.push(odf::FillImage {
            name: name.clone(),
            href: href.clone(),
        });
        Some(name)
    }

    /// Gives a graphic a fill, of an opacity in percent. A texture goes as one
    /// color.
    fn fill(&mut self, g: &mut odf::GraphicProperties, fill: &SeriesFill, one: Rgba, opacity: f64) {
        if fill.as_fill().is_none() {
            g.fill = Some("none".into());
            return;
        }
        let gradient = match fill {
            SeriesFill::Gradient(from, to) => Some(odf_gradient(*from, *to, 27_000)),
            SeriesFill::Fill(CellFill::Gradient { from, to, angle }) => {
                Some(odf_gradient(*from, *to, *angle))
            }
            SeriesFill::Fill(CellFill::Advanced(gradient)) => Some(odf_advanced_gradient(gradient)),
            _ => None,
        };
        g.fill_color = Some(odf_color(one));
        let mut opaque = opacity;
        if let Some(mut gradient) = gradient {
            gradient.name = format!("Gradient_{}", self.out.gradients.len() + 1);
            g.fill = Some("gradient".into());
            g.fill_gradient_name = Some(gradient.name.clone());
            self.out.gradients.push(gradient);
        } else if let SeriesFill::Fill(CellFill::Image { picture, mode, .. }) = fill
            && let Some(name) = self.image(picture)
        {
            fill_with_image(g, name, picture, *mode);
        } else {
            g.fill = Some("solid".into());
            opaque *= f64::from(one.a) / 255.0;
        }
        g.opacity = (opaque < 100.0).then_some(opaque);
    }

    /// The name of the data style that writes numbers as a style of Desk
    /// does; none for those as they are in the data.
    fn number(&mut self, style: &NumberStyle) -> Option<String> {
        if *style == NumberStyle::default() {
            return None;
        }
        let plain = Format::Number {
            decimals: None,
            thousands: true,
            negative: Negative::Minus,
        };
        let format = style.format.as_ref().unwrap_or(&plain);
        let written = data_styles::export(format, &format.value_of(1.0), self.locale)?;
        let mut add = |mut own: odf::DataStyle| {
            let text = |text: &String| Some(odf::DataPart::Text(text.clone()));
            if !style.prefix.is_empty() {
                own.parts.splice(..0, text(&style.prefix));
            }
            if !style.suffix.is_empty() {
                own.parts.extend(text(&style.suffix));
            }
            own.name = format!("N{}", self.out.numbers.len() + 1);
            self.out.numbers.push(own);
            format!("N{}", self.out.numbers.len())
        };
        let mut last = written.style;
        for (condition, own) in written.maps {
            let style = add(own);
            last.maps.push(odf::DataMap { condition, style });
        }
        Some(add(last))
    }

    /// The fill behind a part of the chart.
    fn behind(&mut self, out: &mut odf::GraphicProperties, fill: &CellFill) {
        let fill = SeriesFill::Fill(fill.clone());
        let one = one_color(&fill);
        self.fill(out, &fill, one, 100.0);
    }

    /// What is around the series.
    fn whole(&mut self) {
        let chart = self.chart;
        let nothing = odf::GraphicProperties {
            fill: Some("none".into()),
            stroke: Some("none".into()),
            ..odf::GraphicProperties::default()
        };
        self.out.chart.properties.graphic = nothing.clone();
        self.out.chart.properties.text = self.text(ChartPart::Chart, 1.0);
        self.out.title.properties.text = odf::TextProperties {
            font_weight: Some(chart.title_face()),
            ..self.text(ChartPart::Title, 1.4)
        };
        let mut title = self.out.title.properties.graphic.clone();
        if let Some(fill) = &chart.text_of(ChartPart::Title).background {
            self.behind(&mut title, fill);
        }
        self.out.title.properties.graphic = title;
        let look = &chart.legend_look;
        let mut legend = nothing.clone();
        if let Some(fill) = &look.fill {
            self.behind(&mut legend, fill);
        }
        self.line(&mut legend, look.stroke);
        self.out.legend.properties.graphic = legend;
        self.out.legend.properties.text = self.text(ChartPart::Legend, 1.0);
        let (width, height) = self.size;
        self.out.legend_at =
            (look.placed(width, height)).map(|[x, y, _]| (odf::Length(x), odf::Length(y)));
        let mut wall = nothing;
        if !chart.three_d {
            if let Some(fill) = &chart.background {
                self.behind(&mut wall, fill);
            }
            self.line(&mut wall, chart.border);
        }
        self.out.wall.properties.graphic = wall;
        self.out.plot = self.plot();
        self.out.x = match chart.kind.has_x_values() {
            true => self.values(&chart.x_axis, AxisId::X),
            false => self.categories(&chart.category_axis),
        };
        self.out.y = self.values(&chart.value_axis, AxisId::Value);
        if chart.kind.has_bars() {
            // The bars of a set are apart in Desk by a part of their width,
            // and lie over each other in ODF by one.
            let between = if chart.kind.is_stacked() {
                100
            } else {
                -i32::from(chart.bar_gap)
            };
            self.out.y.axis.chart.extend([
                ("chart:gap-width", chart.set_gap.to_string()),
                ("chart:overlap", between.to_string()),
            ]);
        }
        if chart.three_d && chart.value_axis.side == AxisSide::Right {
            let side = "outside-end".to_owned();
            (self.out.y.axis.chart).push(("chart:axis-label-position", side));
        }
        if matches!(chart.kind, ChartKind::Bar | ChartKind::StackedBar) {
            // The first bar of Desk is at the top, and the values at the foot.
            (self.out.x.axis.chart).push(("chart:reverse-direction", flag(true)));
            (self.out.y.axis.chart).push(("chart:axis-position", "end".to_owned()));
        }
        if chart.kind == ChartKind::Radar {
            (self.out.x.axis.chart).push(("chart:reverse-direction", flag(true)));
        }
        if chart.kind.is_round() {
            // The slices of Desk go clockwise.
            (self.out.y.axis.chart).push(("chart:reverse-direction", flag(true)));
        }
        if chart.kind == ChartKind::TwoAxis {
            let axis = self.values(&chart.value_axis2, AxisId::Second);
            let title = chart.value_axis2.title.clone();
            self.out.y2 = Some((
                odf::AxisLook {
                    major: None,
                    minor: None,
                    ..axis
                },
                title,
            ));
        }
    }

    /// The properties of the plot.
    fn plot(&self) -> Attributes {
        let chart = self.chart;
        let mut out = vec![("chart:treat-empty-cells", "leave-gap".to_owned())];
        if chart.three_d {
            out.push(("chart:right-angled-axes", flag(true)));
            let deep = matches!(chart.kind, ChartKind::Line | ChartKind::Area);
            out.push(("chart:deep", flag(deep)));
        }
        if chart.kind.is_round() {
            let start = (450 - i32::from(chart.pie.rotation)).rem_euclid(360);
            out.push(("chart:angle-offset", start.to_string()));
        }
        if chart.kind == ChartKind::Donut {
            out.push(("chart:hole-size", format!("{}%", chart.inner_radius)));
        }
        let lines: Vec<_> = (0..chart.series_count())
            .filter(|s| self.kind_of(*s) == SeriesKind::Line)
            .collect();
        if !lines.is_empty() && lines.iter().all(|s| chart.style(*s).curved) {
            out.push(("chart:interpolation", "cubic-spline".to_owned()));
        }
        out
    }

    /// What a series draws: a line for the points of a scatter chart too.
    fn kind_of(&self, s: usize) -> SeriesKind {
        match self.chart.kind {
            ChartKind::Mixed | ChartKind::TwoAxis => self.chart.style(s).kind,
            ChartKind::Line | ChartKind::Scatter => SeriesKind::Line,
            ChartKind::Radar if self.chart.radar.style == RadarStyle::Line => SeriesKind::Line,
            ChartKind::Radar | ChartKind::Area | ChartKind::StackedArea | ChartKind::Bubble => {
                SeriesKind::Area
            }
            _ => SeriesKind::Column,
        }
    }

    /// The look that the two kinds of axis share.
    fn axis(
        &mut self,
        id: AxisId,
        (labels, line): (bool, bool),
        [ticks, minor]: [Option<TickPlace>; 2],
        angle: i16,
    ) -> odf::AxisLook {
        let inside = |ticks| matches!(ticks, Some(TickPlace::Inside | TickPlace::Centered));
        let outside = |ticks| matches!(ticks, Some(TickPlace::Outside | TickPlace::Centered));
        let mut axis = odf::ChartLook {
            chart: vec![
                ("chart:display-label", flag(labels)),
                ("chart:tick-marks-major-inner", flag(inside(ticks))),
                ("chart:tick-marks-major-outer", flag(outside(ticks))),
            ],
            ..odf::ChartLook::default()
        };
        if minor.is_some() {
            axis.chart.extend([
                ("chart:tick-marks-minor-inner", flag(inside(minor))),
                ("chart:tick-marks-minor-outer", flag(outside(minor))),
            ]);
        }
        if angle != 0 {
            let angle = i32::from(angle).rem_euclid(360);
            (axis.chart).push(("style:rotation-angle", angle.to_string()));
        }
        // The marks go with the line in other programs.
        let width = if line || ticks.is_some() || minor.is_some() {
            750
        } else {
            0
        };
        let g = &mut axis.properties.graphic;
        self.line(g, Some(Border::solid(width, AXIS)));
        axis.properties.text = self.text(ChartPart::Axis(id), 1.0);
        let mut title = odf::ChartLook::default();
        title.properties.text = self.text(ChartPart::AxisName(id), 1.0);
        odf::AxisLook {
            axis,
            title,
            major: None,
            minor: None,
        }
    }

    /// An axis of values.
    fn values(&mut self, axis: &ValueAxis, id: AxisId) -> odf::AxisLook {
        let ticks = [axis.ticks, axis.minor_ticks].map(|on| on.then_some(axis.tick_place));
        let shown = (axis.labels, axis.line);
        let mut out = self.axis(id, shown, ticks, axis.label_angle);
        let own = &mut out.axis.chart;
        if axis.scale == Scale::Logarithmic {
            own.push(("chart:logarithmic", flag(true)));
        }
        if axis.scale != Scale::Percent {
            let ends = [("chart:minimum", axis.min), ("chart:maximum", axis.max)];
            own.extend(
                ends.into_iter()
                    .filter_map(|(name, v)| Some((name, v?.0.to_string()))),
            );
            if let (Some(min), Some(max), Some(steps)) = (axis.min, axis.max, axis.steps)
                && axis.scale == Scale::Linear
                && max.0 > min.0
                && steps > 0
            {
                let step = (max.0 - min.0) / f64::from(steps);
                own.push(("chart:interval-major", step.to_string()));
            }
        }
        if axis.minor_gridlines || axis.minor_ticks {
            let parts = u32::from(axis.minor_steps) + 1;
            own.push(("chart:interval-minor-divisor", parts.to_string()));
        }
        out.axis.number = self.number(&axis.number);
        if out.axis.number.is_some() {
            let own = &mut out.axis.chart;
            own.push(("chart:link-data-style-to-source", flag(false)));
        }
        out.major = axis.gridlines.then(|| self.ruled(&axis.grid));
        out.minor = axis.minor_gridlines.then(|| self.ruled(&axis.minor_grid));
        out
    }

    /// The axis of the categories.
    fn categories(&mut self, axis: &CategoryAxis) -> odf::AxisLook {
        let ticks = [axis.ticks.then_some(axis.tick_place), None];
        let shown = (axis.labels, axis.line);
        let id = AxisId::Category;
        let mut out = self.axis(id, shown, ticks, axis.label_angle);
        let all = !axis.fit && axis.every <= 1;
        (out.axis.chart).push(("chart:text-overlap", flag(all)));
        out.major = match self.chart.kind {
            ChartKind::Radar => (axis.line || axis.gridlines).then(|| self.ruled(&axis.radial)),
            _ => axis.gridlines.then(|| self.ruled(&axis.grid)),
        };
        out
    }

    /// A series of a chart with axes or of a radar, and the one with its
    /// values along x.
    fn series(&mut self, s: usize, x: Option<usize>) -> odf::SeriesLook {
        let chart = self.chart;
        let style = chart.style(s);
        let kind = self.kind_of(s);
        let mut out = odf::SeriesLook {
            second_axis: chart.on_second_axis(s),
            ..odf::SeriesLook::default()
        };
        let mut look = odf::ChartLook::default();
        let color = style.color();
        let mut g = odf::GraphicProperties::default();
        let own = &mut look.chart;
        if kind == SeriesKind::Line {
            let line = chart.line(&style);
            let joined = line.is_some();
            self.line(&mut g, line);
            let mark = style.symbol_fill.as_ref().and_then(SeriesFill::as_fill);
            let mark = mark.and_then(|fill| fill.one_color());
            g.fill_color = Some(odf_color(mark.unwrap_or(color)));
            if g.stroke.as_deref() == Some("none") {
                // The mark of a point takes the color of the line.
                g.stroke_color = g.fill_color;
            }
            own.extend(symbol(&style));
            own.push(("chart:lines", flag(joined)));
        } else {
            let faint = chart.kind == ChartKind::Radar;
            let opacity = if faint { f64::from(RADAR_OPACITY) } else { 1.0 };
            let opacity = f64::from(style.opacity) * opacity;
            self.fill(&mut g, &style.fill, color, opacity);
            let line = match chart.kind {
                ChartKind::Radar if chart.radar.style == RadarStyle::Area => None,
                ChartKind::Radar => chart.line(&style),
                _ => chart.outline(&style),
            };
            self.line(&mut g, line);
        }
        look.properties.graphic = g;
        self.labels(&mut look, &style, s, kind);
        out.series = look.into();
        if !chart.three_d {
            if chart.kind.has_trendlines() {
                out.trend = style.trend.as_ref().map(|t| self.trend(t, &style, s));
            }
            if chart.kind.has_error_bars() {
                let along_x = style
                    .x_errors
                    .as_ref()
                    .filter(|_| chart.kind.has_x_values());
                let both = [
                    (true, along_x, x.unwrap_or(s)),
                    (false, style.errors.as_ref(), s),
                ];
                for (along_x, errors, values) in both {
                    let look = errors.map(|errors| self.errors(errors, values, along_x));
                    out.errors.extend(look);
                }
            }
        }
        out
    }

    /// The one series of a pie or a donut, with a point for each slice.
    fn slices(&mut self) -> odf::SeriesLook {
        let chart = self.chart;
        let points = (0..chart.series_count()).map(|s| {
            let style = chart.style(s);
            let mut look = odf::ChartLook {
                chart: vec![("chart:pie-offset", style.explode.to_string())],
                ..odf::ChartLook::default()
            };
            let g = &mut look.properties.graphic;
            self.fill(g, &style.fill, style.color(), f64::from(style.opacity));
            self.line(g, chart.outline(&style));
            let number = chart.slice_number(s);
            let what = match number.format {
                _ if !style.labels.show => "none",
                Some(Format::Percent { .. }) => "percentage",
                _ => "value",
            };
            let place = match chart.pie.label_distance {
                0..=60 => "center",
                61..=100 => "inside",
                _ => "outside",
            };
            look.chart.extend([
                ("chart:data-label-number", what.to_owned()),
                ("chart:data-label-text", flag(chart.names_slice(s))),
                ("chart:label-position", place.to_owned()),
            ]);
            let of_whole = matches!(number.format, Some(Format::Percent { .. }));
            let written = self.number(&number);
            match of_whole {
                true => look.percentage = written,
                false => look.number = written,
            }
            look.properties.text = self.text(ChartPart::Series(s), 1.0);
            look.into()
        });
        let points = points.collect();
        odf::SeriesLook {
            points,
            ..odf::SeriesLook::default()
        }
    }

    /// The value labels of a series.
    fn labels(
        &mut self,
        look: &mut odf::ChartLook,
        style: &SeriesStyle,
        s: usize,
        kind: SeriesKind,
    ) {
        let labels = &style.labels;
        if !labels.show && !labels.series_name {
            return;
        }
        let what = if labels.show { "value" } else { "none" };
        look.chart
            .push(("chart:data-label-number", what.to_owned()));
        if labels.series_name {
            look.chart.push(("chart:data-label-series", flag(true)));
        }
        let stacked = self.chart.kind.is_stacked();
        let place = match (kind, labels.position) {
            (SeriesKind::Column, LabelPosition::Outside) if !stacked => "outside",
            (SeriesKind::Column, LabelPosition::Outside | LabelPosition::InsideEnd) => "inside",
            (SeriesKind::Column, LabelPosition::Middle) => "center",
            (SeriesKind::Column, LabelPosition::InsideBase) => "near-origin",
            _ => match labels.place {
                _ if self.chart.kind == ChartKind::Radar => "outside",
                Some(PointPlace::TopLeft) => "top-left",
                Some(PointPlace::TopRight) => "top-right",
                Some(PointPlace::Left) => "left",
                Some(PointPlace::Middle) => "center",
                Some(PointPlace::Right) => "right",
                Some(PointPlace::BottomLeft) => "bottom-left",
                Some(PointPlace::Bottom) => "bottom",
                Some(PointPlace::BottomRight) => "bottom-right",
                None if self.chart.kind == ChartKind::StackedArea => "center",
                Some(PointPlace::Top) | None => "top",
            },
        };
        look.chart.push(("chart:label-position", place.to_owned()));
        look.number = self.number(&labels.number);
        if look.number.is_some() {
            (look.chart).push(("chart:link-data-style-to-source", flag(false)));
        }
        look.properties.text = self.text(ChartPart::Series(s), 0.9);
    }

    fn trend(
        &mut self,
        trend: &Trendline,
        style: &SeriesStyle,
        s: usize,
    ) -> (Arc<odf::ChartLook>, Option<odf::TrendCaption>) {
        let mut look = odf::ChartLook::default();
        let color = trend.color.unwrap_or_else(|| darker(style.color()));
        let g = &mut look.properties.graphic;
        let line = Border {
            width: trend.width,
            color,
            style: trend.style,
        };
        self.line(g, Some(line));
        let kind = match trend.kind {
            TrendKind::Linear => "linear",
            TrendKind::Logarithmic => "logarithmic",
            TrendKind::Polynomial(_) => "polynomial",
            TrendKind::Power => "power",
            TrendKind::Exponential => "exponential",
            TrendKind::MovingAverage(_) => "moving-average",
        };
        look.chart.push(("chart:regression-type", kind.to_owned()));
        match trend.kind {
            TrendKind::Polynomial(degree) => {
                let degree = degree.max(1).to_string();
                look.chart.push(("chart:regression-max-degree", degree));
            }
            TrendKind::MovingAverage(period) => {
                let period = period.max(2).to_string();
                look.chart.push(("chart:regression-period", period));
            }
            _ => {}
        }
        if !trend.label.is_empty() {
            (look.chart).push(("chart:regression-name", trend.label.clone()));
        }
        let averages = matches!(trend.kind, TrendKind::MovingAverage(_));
        if averages || !(trend.show_equation || trend.show_r_squared) {
            return (look.into(), None);
        }
        // With the decimal places that Desk writes.
        let decimals = NumberStyle {
            format: Some(Format::Number {
                decimals: Some(4),
                thousands: false,
                negative: Negative::Minus,
            }),
            ..NumberStyle::default()
        };
        let mut own = odf::ChartLook {
            number: self.number(&decimals),
            ..odf::ChartLook::default()
        };
        own.properties.text = self.text(ChartPart::Series(s), 0.85);
        let caption = odf::TrendCaption {
            equation: trend.show_equation,
            r_squared: trend.show_r_squared,
            look: own.into(),
        };
        (look.into(), Some(caption))
    }

    /// Error bars of the values of a series.
    fn errors(&mut self, errors: &ErrorBars, s: usize, along_x: bool) -> odf::ErrorLook {
        let mut amounts = None;
        let mut look = self.ruled(&errors.line);
        let own = &mut look.chart;
        let mut constant = |amount: f64| {
            own.push(("chart:error-upper-limit", amount.to_string()));
            own.push(("chart:error-lower-limit", amount.to_string()));
            "constant"
        };
        let kind = match &errors.amount {
            ErrorAmount::Fixed(amount) => constant(amount.0),
            // ODF has one deviation, and not two or a half.
            ErrorAmount::StandardDeviation(times) if times.0 != 1.0 => {
                let values: Vec<_> = (0..self.chart.category_count())
                    .map(|c| self.chart.value(s, c))
                    .collect();
                let lengths = error_lengths(&errors.amount, &values);
                constant(lengths.first().map_or(0.0, |(up, _)| *up))
            }
            ErrorAmount::Percent(amount) => {
                own.push(("chart:error-percentage", amount.0.to_string()));
                "percentage"
            }
            ErrorAmount::StandardDeviation(_) => "standard-deviation",
            ErrorAmount::StandardError => "standard-error",
            ErrorAmount::Custom(own) => {
                let up = own.iter().map(|(up, _)| Some(up.0)).collect();
                amounts = Some([up, own.iter().map(|(_, down)| Some(down.0)).collect()]);
                "cell-range"
            }
        };
        own.push(("chart:error-category", kind.to_owned()));
        let up = errors.direction != ErrorDirection::Negative;
        let down = errors.direction != ErrorDirection::Positive;
        own.push(("chart:error-upper-indicator", flag(up)));
        own.push(("chart:error-lower-indicator", flag(down)));
        odf::ErrorLook {
            along_x,
            look: look.into(),
            amounts,
        }
    }
}

/// The color that a fill has where one color is all there is.
fn one_color(fill: &SeriesFill) -> Rgba {
    match fill {
        SeriesFill::Fill(fill) => fill.one_color().unwrap_or(AXIS),
        _ => AXIS,
    }
}

/// The mark of the points of a line or of a scatter chart.
fn symbol(style: &SeriesStyle) -> Attributes {
    let name = match style.symbol {
        Symbol::None => return vec![("chart:symbol-type", "none".to_owned())],
        Symbol::Circle => "circle",
        Symbol::Triangle => "arrow-up",
        Symbol::Square => "square",
        Symbol::Diamond => "diamond",
        Symbol::InvertedTriangle => "arrow-down",
    };
    let size = format!("{}pt", style.mark_size());
    vec![
        ("chart:symbol-type", "named-symbol".to_owned()),
        ("chart:symbol-name", name.to_owned()),
        ("chart:symbol-width", size.clone()),
        ("chart:symbol-height", size),
    ]
}

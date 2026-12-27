// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The charts of Pages '09 documents (B-365, B-123 AC-28). The documents are
//! those that the project made with Pages, and each has what Pages prints of
//! it beside it.

use desk_model::chart::{
    AxisId, Chart, ChartKind, ChartPart, ErrorAmount, ErrorDirection, LabelPosition, Scale,
    SeriesFill, SeriesKind, Symbol, TickPlace, TrendKind,
};
use desk_model::table::{Format, Num};
use desk_model::{Frame, Object, ObjectKind, Rgba};

/// The charts of a document of the corpus, each with its object.
fn charts(name: &str) -> Vec<(Object, Chart)> {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../corpus/fixtures/pages")
        .join(name);
    let (document, log) = desk_filters::read_pages_at_logged(&path).unwrap();
    assert!(log.entries().is_empty(), "{name} loses nothing");
    let chart = |object: &Object| match &object.kind {
        ObjectKind::Chart(chart) => Some((object.clone(), Chart::clone(chart))),
        _ => None,
    };
    document.objects().iter().filter_map(chart).collect()
}

/// The one chart of a document.
fn chart(name: &str) -> (Object, Chart) {
    let mut all = charts(name);
    assert_eq!(all.len(), 1, "{name}");
    all.remove(0)
}

const VIOLET: Rgba = Rgba::rgb(60, 10, 74);
const BLUE: Rgba = Rgba::rgb(54, 125, 162);

#[test]
fn grf_01_grf_02_each_type_of_a_pages_document_opens_with_its_data() {
    // B-123 AC-28: GRF-01, GRF-02, GRF-17 and GRF-18.
    let all = charts("grf-01-02-03-2d-types.pages");
    let kinds: Vec<ChartKind> = all.iter().map(|(_, chart)| chart.kind).collect();
    assert_eq!(
        kinds,
        [
            ChartKind::Column,
            ChartKind::StackedColumn,
            ChartKind::Bar,
            ChartKind::StackedBar,
            ChartKind::Line,
            ChartKind::Area,
            ChartKind::StackedArea,
            ChartKind::Scatter,
        ]
    );
    for (object, chart) in &all {
        assert_eq!(chart.data.rows, ["North", "South"], "{:?}", chart.kind);
        let numbers = |row: [f64; 3]| row.map(|number| Some(Num(number)));
        assert_eq!(
            chart.data.values,
            [numbers([12.0, 25.0, 18.0]), numbers([30.0, 14.0, 22.0])]
        );
        // Pages saves every chart as one upside down, and prints none so.
        assert!(!object.flip_horizontal && !object.flip_vertical);
        assert!(!chart.three_d);
    }
    let (first, column) = &all[0];
    assert_eq!(first.frame, Frame::from_pt(50.0, 90.0, 220.0, 150.0));
    assert!(column.series_in_rows);
    assert_eq!(column.data.cols, ["Q1", "Q2", "Q3"]);
    let colors: Vec<Rgba> = column.series.iter().map(|series| series.color()).collect();
    assert_eq!(colors, [VIOLET, BLUE]);
    // A series of points is two columns of the table, and has the name of
    // the first.
    let (_, scatter) = &all[7];
    assert!(!scatter.series_in_rows);
    assert_eq!(scatter.data.cols, ["Q1 X", "Q1", "Q3"]);
    assert_eq!(scatter.series[1].color(), VIOLET);
    assert_eq!(scatter.series[1].symbol, Symbol::Circle);
    assert!(scatter.line(&scatter.series[1]).is_none());
}

#[test]
fn grf_07_grf_08_the_title_and_the_text_of_a_chart_of_pages() {
    // B-123 AC-28: GRF-07 and GRF-08.
    let (_, titled) = chart("grf-07-title-legend.pages");
    assert_eq!(titled.title.as_deref(), Some("Title"));
    assert!(titled.legend);
    let size = |chart: &Chart, part| chart.text_of(part).size;
    // The sizes that Pages prints of a chart whose text says none. A title is
    // drawn 1.4 times as large as its text.
    assert_eq!(size(&titled, ChartPart::Axis(AxisId::Value)), 10_000);
    assert_eq!(size(&titled, ChartPart::Axis(AxisId::Category)), 10_000);
    assert_eq!(size(&titled, ChartPart::Legend), 12_000);
    assert_eq!(size(&titled, ChartPart::Title), 8_571);
    assert_eq!(titled.text.font, "Helvetica");

    let (_, larger) = chart("grf-08-chart-text.pages");
    assert_eq!(larger.title, None);
    assert_eq!(size(&larger, ChartPart::Axis(AxisId::Value)), 14_000);
    assert_eq!(size(&larger, ChartPart::Axis(AxisId::Category)), 14_000);
    assert_eq!(size(&larger, ChartPart::Legend), 12_000);
}

#[test]
fn grf_09_a_chart_of_pages_turned_by_twenty_degrees() {
    // B-123 AC-28: GRF-09.
    let (turned, _) = chart("grf-09-rotated.pages");
    assert_eq!(turned.rotation, 2000);
    assert_eq!(turned.frame, Frame::from_pt(80.0, 120.0, 380.0, 260.0));
}

#[test]
fn grf_10_the_axes_of_a_chart_of_pages() {
    // B-123 AC-28: GRF-10.
    let (_, chart) = chart("grf-10-axes.pages");
    let axis = &chart.value_axis;
    assert_eq!(axis.scale, Scale::Logarithmic);
    assert_eq!((axis.min, axis.max, axis.steps), (None, None, Some(4)));
    assert!(axis.gridlines && axis.minor_gridlines && axis.ticks);
    assert!(!axis.line, "the line on the left is off");
    assert_eq!(axis.tick_place, TickPlace::Outside);
    assert_eq!(axis.grid.line.color, Rgba::rgb(184, 184, 184));
    // The numbers have no mark of thousands: Pages prints 100, and a
    // thousand as 1000.
    let format = axis.number.format.as_ref();
    assert!(matches!(
        format,
        Some(Format::Number {
            decimals: None,
            thousands: false,
            ..
        })
    ));
    let axis = &chart.category_axis;
    assert!(axis.labels && axis.gridlines && axis.ticks && axis.line);
    assert_eq!(axis.title.as_deref(), Some("Category Title"));
}

#[test]
fn grf_11_grf_12_the_fills_and_the_labels_of_a_chart_of_pages() {
    // B-123 AC-28: GRF-11 and GRF-12.
    let (_, filled) = chart("grf-11-series-fill.pages");
    let SeriesFill::Color(first) = &filled.series[0].fill else {
        panic!("{:?}", filled.series[0].fill);
    };
    assert_ne!(*first, VIOLET);
    assert!(filled.series.iter().all(|series| !series.labels.show));

    let (_, labelled) = chart("grf-12-value-labels.pages");
    for (s, series) in labelled.series.iter().enumerate() {
        assert!(series.labels.show);
        assert_eq!(series.labels.position, LabelPosition::InsideEnd);
        let text = labelled.text_of(ChartPart::Series(s));
        assert_eq!(text.color, Rgba::rgb(255, 255, 255));
        // 14 points: a value label is drawn 0.9 times as large as its text.
        assert_eq!(text.size, 15_556);
        assert!(text.shadow.is_some());
    }
}

#[test]
fn grf_13_grf_14_the_error_bars_and_the_trendlines_of_a_chart_of_pages() {
    // B-123 AC-28: GRF-13 and GRF-14.
    let (_, with_bars) = chart("grf-13-error-bars.pages");
    for series in &with_bars.series {
        let bars = series.errors.as_ref().unwrap();
        assert_eq!(bars.amount, ErrorAmount::Fixed(Num(10.0)));
        assert_eq!(bars.direction, ErrorDirection::Both);
        assert!(series.trend.is_none());
    }
    let (_, with_lines) = chart("grf-14-trendline.pages");
    assert_eq!(with_lines.kind, ChartKind::Line);
    for series in &with_lines.series {
        let trend = series.trend.as_ref().unwrap();
        assert_eq!((trend.kind, trend.width), (TrendKind::Linear, 2000));
        assert!(series.errors.is_none());
        // A line of 4 points, with a white middle in its marks.
        let line = with_lines.line(series).unwrap();
        assert_eq!((line.width, line.color), (4000, series.color()));
        let white = SeriesFill::Color(Rgba::rgb(255, 255, 255));
        assert_eq!(series.symbol_fill, Some(white));
    }
}

#[test]
fn grf_15_grf_19_the_pie_and_the_mixed_charts_of_pages() {
    // B-123 AC-28: GRF-15 and GRF-19.
    let (_, pie) = chart("grf-15-pie.pages");
    assert_eq!(pie.kind, ChartKind::Pie);
    assert!(pie.pie.percentages);
    assert_eq!(pie.pie.label_distance, 67);
    assert_eq!(pie.series.len(), 3, "each slice has a look");

    let drawn = |chart: &Chart| -> Vec<SeriesKind> {
        chart.series.iter().map(|series| series.kind).collect()
    };
    let (_, mixed) = chart("grf-19-mixed.pages");
    assert_eq!(mixed.kind, ChartKind::Mixed);
    assert_eq!(drawn(&mixed), [SeriesKind::Line, SeriesKind::Column]);
    let (_, two) = chart("grf-19-two-axis.pages");
    assert_eq!(two.kind, ChartKind::TwoAxis);
    assert_eq!(drawn(&two), [SeriesKind::Line, SeriesKind::Column]);
    let second: Vec<Option<bool>> = two.series.iter().map(|series| series.second_axis).collect();
    assert_eq!(second, [Some(false), Some(true)]);
}

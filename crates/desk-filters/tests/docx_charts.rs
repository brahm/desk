// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! B-366, B-123 AC-27: charts written in Word documents as charts of Word, and read
//! back.

use std::io::{Cursor, Read, Write};

use desk_filters::log::{Content, Warning};
use desk_filters::{DocxExtras, read_docx, read_docx_logged, write_docx};
use desk_model::chart::{
    Chart, ChartKind, ChartLine, ChartPart, ChartTitle, ErrorAmount, ErrorBars, ErrorDirection,
    LabelPosition, PointPlace, SeriesFill, SeriesKind, SeriesStyle, Symbol, TickPlace, TrendKind,
    Trendline, ValueAxis,
};
use desk_model::table::{Border, CellFill, Format, LineEnd, LineStyle, Negative, Num};
use desk_model::{
    Anchor, Document, Frame, Gradient, GradientStop, ImageFill, Length, Object, ObjectKind,
    Picture, Rgba, Shadow,
};

/// A PNG of red and yellow stripes.
fn stripes() -> Vec<u8> {
    let mut bytes = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut bytes, 1, 4);
        encoder.set_color(png::ColorType::Rgb);
        let mut writer = encoder.write_header().unwrap();
        writer
            .write_image_data(&[200, 0, 0, 250, 220, 0, 200, 0, 0, 250, 220, 0])
            .unwrap();
    }
    bytes
}

/// A document with a chart in a page of its own.
fn document_of(chart: Chart) -> Document {
    let mut document = Document::new_word_processing();
    document
        .transact("Insert Chart", |edit| {
            let frame = Frame::from_pt(60.0, 80.0, 360.0, 240.0);
            let kind = ObjectKind::Chart(chart.into());
            let mut object = Object::new(edit.new_id(), kind, frame);
            object.anchor = Anchor::Page(0);
            edit.add_object(object)
        })
        .unwrap();
    document
}

fn chart_of(document: &Document) -> Chart {
    let object = document.objects().iter().next().expect("the object");
    let ObjectKind::Chart(chart) = &object.kind else {
        panic!("not a chart: {:?}", object.kind);
    };
    Chart::clone(chart)
}

fn written(chart: &Chart, name: &str) -> Vec<u8> {
    let bytes = write_docx(&document_of(chart.clone()), &DocxExtras::default()).unwrap();
    if let Some(folder) = std::env::var_os("DESK_DOCX_OUT") {
        let name = format!("chart-{name}.docx");
        std::fs::write(std::path::Path::new(&folder).join(name), &bytes).unwrap();
    }
    bytes
}

fn part(bytes: &[u8], name: &str) -> String {
    let mut zip = zip::ZipArchive::new(Cursor::new(bytes)).unwrap();
    let mut out = String::new();
    zip.by_name(name).unwrap().read_to_string(&mut out).unwrap();
    out
}

/// A Word document with the XML of a chart, and with other parts in the place of
/// its own.
fn with_chart(xml: &str, others: &[(&str, &str)]) -> Vec<u8> {
    let bytes = written(&Chart::new(ChartKind::Column), "plain");
    let mut zip = zip::ZipArchive::new(Cursor::new(&bytes)).unwrap();
    let mut out = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let options = zip::write::SimpleFileOptions::default();
    let own = [("word/charts/chart1.xml", xml)];
    let others = own.iter().chain(others);
    for (name, data) in others.clone() {
        out.start_file(*name, options).unwrap();
        out.write_all(data.as_bytes()).unwrap();
    }
    for i in 0..zip.len() {
        let mut file = zip.by_index(i).unwrap();
        let name = file.name().unwrap().to_string();
        if others.clone().all(|(other, _)| *other != name) {
            out.start_file(name, options).unwrap();
            std::io::copy(&mut file, &mut out).unwrap();
        }
    }
    out.finish().unwrap().into_inner()
}

/// The XML of a chart with this plot and what comes after it.
fn space(plot: &str, after: &str) -> String {
    format!(
        r#"<?xml version="1.0"?><c:chartSpace xmlns:c="http://schemas.openxmlformats.org/drawingml/2006/chart" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><c:chart><c:autoTitleDeleted val="1"/><c:plotArea><c:layout/>{plot}</c:plotArea>{after}</c:chart></c:chartSpace>"#
    )
}

/// A series with a name, categories and values in the forms of Word.
fn series(n: usize, name: &str, look: &str, categories: &str, values: &[f64]) -> String {
    let points = values.iter().enumerate();
    let points: String = points
        .map(|(i, v)| format!(r#"<c:pt idx="{i}"><c:v>{v}</c:v></c:pt>"#))
        .collect();
    let count = values.len();
    format!(
        r#"<c:ser><c:idx val="{n}"/><c:order val="{n}"/><c:tx><c:strRef><c:f>Sheet1!$B$1</c:f><c:strCache><c:ptCount val="1"/><c:pt idx="0"><c:v>{name}</c:v></c:pt></c:strCache></c:strRef></c:tx>{look}<c:cat>{categories}</c:cat><c:val><c:numRef><c:f>Sheet1!$B$2</c:f><c:numCache><c:formatCode>0.0</c:formatCode><c:ptCount val="{count}"/>{points}</c:numCache></c:numRef></c:val></c:ser>"#
    )
}

const AXES: &str = r#"<c:axId val="1"/><c:axId val="2"/>"#;

/// The two axes of a chart, that of the values with `values` in it.
fn axes(values: &str) -> String {
    format!(
        r#"<c:catAx><c:axId val="1"/><c:scaling><c:orientation val="minMax"/></c:scaling><c:delete val="0"/><c:axPos val="b"/><c:crossAx val="2"/></c:catAx><c:valAx><c:axId val="2"/><c:scaling><c:orientation val="minMax"/></c:scaling><c:delete val="0"/><c:axPos val="l"/>{values}<c:crossAx val="1"/></c:valAx>"#
    )
}

/// What two charts have different, by the path of each value.
fn differences(before: &Chart, after: &Chart) -> Vec<String> {
    fn go(path: &str, a: &serde_json::Value, b: &serde_json::Value, out: &mut Vec<String>) {
        use serde_json::Value::{Array, Null, Object};
        match (a, b) {
            (Object(a), Object(b)) => {
                let keys: std::collections::BTreeSet<_> = a.keys().chain(b.keys()).collect();
                for key in keys {
                    let of = |map: &serde_json::Map<_, _>| map.get(key).cloned().unwrap_or(Null);
                    go(&format!("{path}.{key}"), &of(a), &of(b), out);
                }
            }
            (Array(a), Array(b)) if a.len() == b.len() => {
                for (i, (a, b)) in a.iter().zip(b).enumerate() {
                    go(&format!("{path}[{i}]"), a, b, out);
                }
            }
            _ if a != b => out.push(format!("{path}: {a} → {b}")),
            _ => {}
        }
    }
    let json = |chart| serde_json::to_value(chart).unwrap();
    let mut out = Vec::new();
    go("", &json(before), &json(after), &mut out);
    out
}

/// Checks that a chart came back from Word as it was, but for what Word has in
/// another way.
fn same(before: &Chart, after: &Chart) {
    let kind = before.kind;
    let names = |chart: &Chart| -> Vec<_> {
        let shown: Vec<usize> = match kind.has_x_values() {
            true => chart.point_series().iter().map(|own| own.y).collect(),
            false => (0..chart.series_count()).collect(),
        };
        let name = |s: &usize| chart.series_name(*s).to_owned();
        shown.iter().map(name).collect()
    };
    assert_eq!(names(after), names(before), "{kind:?}");
    let mut after = after.clone();
    for s in after.series.len()..before.series.len() {
        after.series.push(SeriesStyle::nth(s));
    }
    let left: Vec<_> = differences(before, &after)
        .into_iter()
        .filter(|difference| {
            // The series are the columns, and only what a pie shows is in the file.
            let mut other = vec![".data.", ".series_in_rows"];
            if kind.is_round() {
                // Each slice says that it has them, and its number is a percentage.
                other.extend([".pie.percentages", ".pie.group_shadow"]);
                if difference.contains("null → {\"Percent\"") {
                    return false;
                }
            }
            if kind == ChartKind::Radar {
                // Those filled have no symbols in Word.
                other.extend([".series[0].symbol:", ".series[1].symbol:"]);
            }
            !other.iter().any(|path| difference.starts_with(path))
        })
        .collect();
    assert!(left.is_empty(), "{kind:?} {}: {left:#?}", before.three_d);
}

#[test]
fn b_366_every_type_of_chart_goes_to_word_and_comes_back() {
    for kind in ChartKind::ALL {
        for three_d in [false, true] {
            if three_d && !kind.has_3d() {
                continue;
            }
            let mut chart = Chart::new(kind);
            chart.three_d = three_d;
            let bytes = written(&chart, &format!("{kind:?}{three_d}"));
            let read = read_docx(&bytes).unwrap();
            let read = chart_of(&read);
            same(&chart, &read);
        }
    }
}

/// Gives an axis of values a look of its own, with gridlines like `grid`.
fn dress_axis(axis: &mut ValueAxis, grid: Border) {
    (axis.min, axis.max, axis.steps) = (Some(Num(0.0)), Some(Num(120.0)), Some(6));
    axis.minor_gridlines = true;
    axis.minor_steps = 2;
    axis.grid.line = grid;
    (axis.line, axis.ticks, axis.tick_place) = (true, true, TickPlace::Outside);
    axis.number.format = Some(Format::Currency {
        symbol: "€".into(),
        decimals: Some(1),
        thousands: true,
        negative: Negative::Red,
        accounting: false,
    });
    axis.label_angle = 30;
}

/// A chart with a look of its own in every part that Word has.
fn dressed(kind: ChartKind, three_d: bool) -> Chart {
    let mut chart = Chart::new(kind);
    chart.three_d = three_d;
    let color = |n: u32| Rgba::rgb((n * 40) as u8, 90, (200 - n * 30) as u8);
    let line = |width, n, style| Border {
        width,
        color: color(n),
        style,
    };
    let shadow = Shadow {
        angle: 315,
        offset: Length::from_pt(4.0),
        blur: Length::from_pt(6.0),
        opacity: 40,
        color: Rgba::BLACK,
    };
    chart.set_title(ChartTitle::Chart, "Sales & costs <2027>");
    chart.text.font = "Liberation Serif".into();
    chart.text.size = 11_000;
    let title = chart.text_of_mut(ChartPart::Title);
    title.color = color(1);
    title.italic = true;
    title.size = 14_000;
    chart.legend_look.place = Some([Num(0.1), Num(0.9), Num(0.8)]);
    chart.legend_look.fill = Some(CellFill::Color(Rgba::rgb(240, 240, 250)));
    chart.legend_look.stroke = Some(line(1_000, 2, LineStyle::Dashed));
    if !three_d {
        chart.background = Some(CellFill::Gradient {
            from: Rgba::rgb(255, 255, 230),
            to: Rgba::WHITE,
            angle: 27_000,
        });
        chart.border = Some(line(1_000, 3, LineStyle::Solid));
    }
    if !kind.is_round() {
        chart.set_title(ChartTitle::ValueAxis, "Thousands");
        dress_axis(&mut chart.value_axis, line(1_500, 4, LineStyle::Dotted));
    }
    if !kind.is_round() && !kind.has_x_values() && kind != ChartKind::Radar {
        chart.set_title(ChartTitle::CategoryAxis, "Years");
        chart.category_axis.label_angle = 45;
    }
    let fills = [
        SeriesFill::Color(color(3)),
        SeriesFill::Fill(CellFill::Advanced(Gradient {
            stops: vec![
                GradientStop::new(0, color(0)),
                GradientStop::new(400, Rgba::WHITE),
                GradientStop::new(1000, color(4)),
            ],
            angle: 4_500,
            center: None,
        })),
        SeriesFill::Fill(CellFill::Image {
            picture: Picture::from_png(stripes()).unwrap(),
            mode: ImageFill::Stretch,
            tint: None,
        }),
    ];
    // Only the points of a scatter and of a bubble chart have a look.
    let shown: Vec<usize> = match kind.has_x_values() {
        true => chart.point_series().iter().map(|own| own.y).collect(),
        false => (0..chart.series_count()).collect(),
    };
    chart.series = (0..chart.series_count()).map(SeriesStyle::nth).collect();
    for (fill, s) in fills.iter().cycle().zip(shown) {
        let lines = matches!(kind, ChartKind::Line | ChartKind::Scatter)
            || chart.drawn_as(s) == SeriesKind::Line;
        let drawn = chart.drawn_as(s);
        let style = &mut chart.series[s];
        style.labels.show = true;
        style.labels.series_name = s == 1 && (kind.is_round() || kind.has_x_values());
        if s == 1 {
            (style.shadow, style.shadow_look) = (true, shadow);
        }
        if lines {
            style.fill = SeriesFill::Color(color(s as u32));
            (style.line_width, style.line_style) = (3_000, LineStyle::Dashed);
            (style.symbol, style.symbol_size) = (Symbol::Diamond, 9);
            style.symbol_fill = Some(SeriesFill::Color(Rgba::WHITE));
            style.symbol_stroke = Some(line(1_000, 2, LineStyle::Solid));
            style.labels.place = Some(match three_d {
                true => PointPlace::Right,
                false => PointPlace::Top,
            });
            style.connect = kind == ChartKind::Scatter;
        } else {
            style.fill = fill.clone();
            style.stroke = Some((1_500, color(1)));
            style.labels.position = match (drawn, three_d) {
                _ if kind.has_x_values() || kind.is_round() => LabelPosition::Outside,
                (SeriesKind::Column, false) if kind != ChartKind::Radar => LabelPosition::InsideEnd,
                _ if kind.is_stacked() => LabelPosition::Middle,
                _ => LabelPosition::Outside,
            };
        }
        if kind.has_trendlines() && !three_d {
            style.trend = Some(Trendline {
                show_equation: true,
                label: "Trend".into(),
                width: 2_000,
                ..Trendline::new(TrendKind::Polynomial(3))
            });
        }
        if kind.has_error_bars() && !three_d {
            style.errors = Some(ErrorBars {
                direction: ErrorDirection::Positive,
                line: ChartLine {
                    line: line(1_000, 0, LineStyle::Solid),
                    shadow: None,
                },
                ends: LineEnd::Bar,
                ..ErrorBars::new(ErrorAmount::Percent(Num(10.0)))
            });
        }
    }
    chart
}

#[test]
fn b_366_the_look_of_a_chart_goes_to_word_and_comes_back() {
    for kind in ChartKind::ALL {
        for three_d in [false, true] {
            if three_d && !kind.has_3d() {
                continue;
            }
            let chart = dressed(kind, three_d);
            let bytes = written(&chart, &format!("dressed-{kind:?}{three_d}"));
            let read = read_docx(&bytes).unwrap();
            let read = chart_of(&read);
            same(&chart, &read);
        }
    }
}

#[test]
fn b_366_the_chart_takes_its_data_along() {
    let bytes = written(&Chart::new(ChartKind::Column), "data");
    assert!(part(&bytes, "[Content_Types].xml").contains("drawingml.chart+xml"));
    let rels = part(&bytes, "word/charts/_rels/chart1.xml.rels");
    assert!(rels.contains("../embeddings/Microsoft_Excel_Worksheet1.xlsx"));
    let mut book = Vec::new();
    let mut zip = zip::ZipArchive::new(Cursor::new(&bytes)).unwrap();
    zip.by_name("word/embeddings/Microsoft_Excel_Worksheet1.xlsx")
        .unwrap()
        .read_to_end(&mut book)
        .unwrap();
    // The cells that the series name have what they show.
    let chart = part(&bytes, "word/charts/chart1.xml");
    assert!(chart.contains("<c:f>Sheet1!$B$2:$B$5</c:f>"), "{chart}");
    // The legend has the series alone, and not the trendlines.
    let trends = part(
        &written(&dressed(ChartKind::Line, false), "trends"),
        "word/charts/chart1.xml",
    );
    let hidden = |n: usize| format!(r#"<c:legendEntry><c:idx val="{n}"/><c:delete val="1"/>"#);
    assert_eq!(
        [1, 2, 3, 4].map(|n| trends.contains(&hidden(n))),
        [false, true, true, false]
    );
    let sheet = part(&book, "xl/worksheets/sheet1.xml");
    assert!(sheet.contains("<c r=\"B2\"><v>17</v></c>"), "{sheet}");
    assert!(sheet.contains("<t>2010</t>"), "{sheet}");
}

#[test]
fn b_366_a_turned_chart_and_one_seen_through_go_as_pictures() {
    let turns: [fn(&mut Object); 3] = [
        |object| object.rotation = 1_500,
        |object| object.flip_horizontal = true,
        |object| object.style.opacity = 50,
    ];
    let drawn = |_| Some(stripes());
    let extras = DocxExtras {
        picture: &drawn,
        ..DocxExtras::default()
    };
    for turn in turns {
        let mut document = document_of(Chart::new(ChartKind::Pie));
        let id = document.objects().iter().next().unwrap().id;
        let mut object = document.objects().get(id).unwrap().clone();
        turn(&mut object);
        document
            .transact("Turn", |edit| edit.replace_object(object))
            .unwrap();
        let read = read_docx(&write_docx(&document, &extras).unwrap()).unwrap();
        let object = read.objects().iter().next().unwrap();
        assert!(matches!(object.kind, ObjectKind::Image(_)));
    }
}

#[test]
fn b_366_a_chart_that_word_made_is_read() {
    // The dates of the categories are numbers with a format, the series have no
    // color of their own, and the lines go by an axis on the right.
    let dates = r#"<c:numRef><c:f>Sheet1!$A$2</c:f><c:numCache><c:formatCode>dd/mm/yyyy</c:formatCode><c:ptCount val="2"/><c:pt idx="0"><c:v>40000</c:v></c:pt><c:pt idx="1"><c:v>40031</c:v></c:pt></c:numCache></c:numRef>"#;
    let columns = format!(
        r#"<c:barChart><c:barDir val="col"/><c:grouping val="clustered"/>{}{}<c:gapWidth val="80"/><c:overlap val="-20"/>{AXES}</c:barChart>"#,
        series(0, "North", "", dates, &[3.0, 5.0]),
        series(1, "South", "", dates, &[4.0, 1.0]),
    );
    let lines = format!(
        r#"<c:lineChart><c:grouping val="standard"/>{}<c:marker val="1"/><c:axId val="3"/><c:axId val="4"/></c:lineChart>"#,
        series(2, "Share", "", dates, &[0.4, 0.9]),
    );
    let right = r#"<c:valAx><c:axId val="4"/><c:scaling><c:orientation val="minMax"/><c:max val="1"/></c:scaling><c:delete val="0"/><c:axPos val="r"/><c:numFmt formatCode="0%" sourceLinked="0"/><c:crossAx val="3"/><c:crosses val="max"/></c:valAx><c:catAx><c:axId val="3"/><c:scaling/><c:delete val="1"/><c:axPos val="b"/><c:crossAx val="4"/></c:catAx>"#;
    let first = axes(
        r##"<c:majorGridlines/><c:numFmt formatCode="#,##0.00" sourceLinked="0"/><c:majorTickMark val="none"/>"##,
    );
    let xml = space(
        &format!("{columns}{lines}{first}{right}"),
        r#"<c:legend><c:legendPos val="r"/></c:legend>"#,
    );
    let chart = chart_of(&read_docx(&with_chart(&xml, &[])).unwrap());
    assert_eq!(chart.kind, ChartKind::TwoAxis);
    assert_eq!(chart.data.rows, ["06/07/2009", "06/08/2009"]);
    let names: Vec<_> = (0..3).map(|s| chart.series_name(s)).collect();
    assert_eq!(names, ["North", "South", "Share"]);
    let kinds: Vec<_> = (0..3).map(|s| chart.drawn_as(s)).collect();
    assert_eq!(
        kinds,
        [SeriesKind::Column, SeriesKind::Column, SeriesKind::Line]
    );
    let second: Vec<_> = (0..3).map(|s| chart.on_second_axis(s)).collect();
    assert_eq!(second, [false, false, true]);
    // The accents of the theme of Desk, which are those of Office.
    let colors: Vec<_> = chart.series.iter().map(|style| style.color()).collect();
    assert_eq!(
        colors,
        [
            Rgba::rgb(0x44, 0x72, 0xC4),
            Rgba::rgb(0xED, 0x7D, 0x31),
            Rgba::rgb(0xA5, 0xA5, 0xA5)
        ]
    );
    assert_eq!((chart.set_gap, chart.bar_gap), (80, 20));
    assert!(chart.legend && chart.value_axis.gridlines);
    assert!(!chart.value_axis.minor_gridlines && !chart.value_axis.ticks);
    let two = Format::Number {
        decimals: Some(2),
        thousands: true,
        negative: Negative::Minus,
    };
    assert_eq!(chart.value_axis.number.format, Some(two));
    assert_eq!(chart.value_axis2.max, Some(Num(1.0)));
    assert!(matches!(
        chart.value_axis2.number.format,
        Some(Format::Percent { .. })
    ));
}

#[test]
fn b_366_the_numbers_have_the_format_of_their_cells() {
    let one = series(0, "North", "", "<c:strLit/>", &[3.0]);
    let labels = r#"<c:dLbls><c:showVal val="1"/></c:dLbls>"#;
    let xml = space(
        &format!(
            "<c:barChart>{one}{labels}{AXES}</c:barChart>{}",
            axes(r#"<c:numFmt formatCode="General" sourceLinked="1"/>"#)
        ),
        "",
    );
    let chart = chart_of(&read_docx(&with_chart(&xml, &[])).unwrap());
    let one = Some(Format::Number {
        decimals: Some(1),
        thousands: false,
        negative: Negative::Minus,
    });
    assert_eq!(chart.value_axis.number.format, one);
    assert!(chart.series[0].labels.show);
    assert_eq!(chart.series[0].labels.number.format, one);
}

#[test]
fn b_366_slices_take_the_colors_of_the_theme_or_their_own() {
    let names = r#"<c:strRef><c:f>Sheet1!$A$2</c:f><c:strCache><c:ptCount val="3"/><c:pt idx="0"><c:v>Ana</c:v></c:pt><c:pt idx="1"><c:v>Bia</c:v></c:pt><c:pt idx="2"><c:v>Caio</c:v></c:pt></c:strCache></c:strRef>"#;
    let look = r#"<c:dPt><c:idx val="1"/><c:bubble3D val="0"/><c:explosion val="12"/><c:spPr><a:solidFill><a:srgbClr val="102030"/></a:solidFill></c:spPr></c:dPt><c:dLbls><c:showLegendKey val="0"/><c:showVal val="0"/><c:showCatName val="1"/><c:showSerName val="0"/><c:showPercent val="1"/><c:showBubbleSize val="0"/></c:dLbls>"#;
    let pie = format!(
        r#"<c:pieChart><c:varyColors val="1"/>{}<c:firstSliceAng val="90"/></c:pieChart>"#,
        series(0, "Votes", look, names, &[5.0, 3.0, 2.0]),
    );
    let chart = chart_of(&read_docx(&with_chart(&space(&pie, ""), &[])).unwrap());
    assert_eq!(chart.kind, ChartKind::Pie);
    assert_eq!((chart.pie.rotation, chart.legend), (90, false));
    let names: Vec<_> = (0..3).map(|s| chart.series_name(s)).collect();
    assert_eq!(names, ["Ana", "Bia", "Caio"]);
    assert_eq!(chart.series[0].color(), Rgba::rgb(0x44, 0x72, 0xC4));
    assert_eq!(chart.series[1].color(), Rgba::rgb(0x10, 0x20, 0x30));
    assert_eq!((chart.series[0].explode, chart.series[1].explode), (0, 12));
    assert!((0..3).all(|s| chart.names_slice(s) && chart.series[s].labels.show));
}

/// A chart in a header is read once for each section: many sections of a small
/// file must not make copies without end of a large one.
#[test]
fn b_366_a_chart_in_the_header_of_many_sections_has_a_limit() {
    let names = r#"<c:strLit/>"#;
    let values = vec![1.0; 6_000];
    let pie = format!(
        "<c:pieChart>{}</c:pieChart>",
        series(0, "Large", "", names, &values)
    );
    let count = left_out_of_400_sections(&pie);
    assert!((350..400).contains(&count), "{count}");

    // A chart of one value whose error bars have an amount for each point, of
    // which the last alone is written.
    let amounts = r#"<c:errBars><c:errBarType val="both"/><c:errValType val="cust"/><c:plus><c:numLit><c:ptCount val="200000"/><c:pt idx="199999"><c:v>1</c:v></c:pt></c:numLit></c:plus><c:minus><c:numLit/></c:minus></c:errBars>"#;
    let bars = format!(
        r#"<c:barChart><c:barDir val="col"/><c:grouping val="clustered"/>{}{AXES}</c:barChart>{}"#,
        series(0, "One", amounts, names, &[1.0]),
        axes("")
    );
    let count = left_out_of_400_sections(&bars);
    assert!((350..400).contains(&count), "{count}");
}

/// How many charts are left out of a document of 400 sections that have the
/// same header with one.
fn left_out_of_400_sections(plot: &str) -> usize {
    let mut document = part(&with_chart(&space(plot, ""), &[]), "word/document.xml");
    let (start, end) = (
        document.find("<w:drawing>").unwrap(),
        document.find("</w:drawing>").unwrap() + "</w:drawing>".len(),
    );
    let drawing: String = document.drain(start..end).collect();
    let section = document.find("<w:sectPr>").unwrap();
    let own = document[section..].split_inclusive("</w:sectPr>").next();
    let paragraph = format!("<w:p><w:pPr>{}</w:pPr></w:p>", own.unwrap());
    document.insert_str(section, &paragraph.repeat(400));
    let header = format!(
        r#"<w:hdr xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:wp="http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main"><w:p><w:r>{drawing}</w:r></w:p></w:hdr>"#
    );
    let bytes = with_chart(
        &space(plot, ""),
        &[
            ("word/document.xml", &document),
            ("word/header1.xml", &header),
            (
                "word/_rels/header1.xml.rels",
                r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/chart" Target="charts/chart1.xml"/></Relationships>"#,
            ),
        ],
    );
    let (_, log) = read_docx_logged(&bytes).unwrap();
    let left_out: Vec<_> = (log.entries().iter())
        .map(|entry| (entry.warning.clone(), entry.count))
        .collect();
    let [(Warning::Content(Content::UnreadObjects), count)] = left_out[..] else {
        panic!("{left_out:?}");
    };
    count
}

/// Charts that say nonsense are read, or left out, and drawn.
#[test]
fn b_366_a_chart_of_nonsense_does_no_harm() {
    let values = |place: &str, value: &str| {
        format!(
            r#"<c:val><c:numLit><c:formatCode>[</c:formatCode><c:pt idx="{place}"><c:v>{value}</c:v></c:pt></c:numLit></c:val>"#
        )
    };
    let axis = r#"<c:valAx><c:axId val="2"/><c:scaling><c:logBase val="0"/><c:max val="-1"/><c:min val="1e300"/></c:scaling><c:numFmt formatCode="[é"/><c:txPr><a:bodyPr rot="-99999999999999999999"/><a:p><a:pPr><a:defRPr/></a:pPr></a:p></c:txPr><c:majorUnit val="0"/><c:minorUnit val="-3"/></c:valAx>"#;
    let mut read = 0;
    for value in ["-1e308", "1e308", "0", "x"] {
        for kind in [
            "barChart",
            "lineChart",
            "areaChart",
            "pieChart",
            "doughnutChart",
            "scatterChart",
            "bubbleChart",
            "radarChart",
            "pie3DChart",
        ] {
            let values = values("3", value);
            let xml = space(
                &format!(
                    r#"<c:{kind}><c:grouping val="percentStacked"/><c:ser><c:explosion val="4000000000"/>{values}<c:trendline><c:trendlineType val="movingAvg"/><c:period val="0"/></c:trendline><c:errBars><c:errValType val="percentage"/><c:val val="-1e300"/></c:errBars></c:ser><c:gapWidth val="99999"/><c:holeSize val="0"/><c:bubbleScale val="0"/>{AXES}</c:{kind}>{axis}"#
                ),
                "",
            );
            let document = read_docx(&with_chart(&xml, &[])).unwrap();
            if document.objects().iter().next().is_some() {
                let chart = chart_of(&document);
                let wide = |text: &str, size: f32| text.len() as f32 * size / 2.0;
                let _ = desk_model::chart::draw(&chart, 300.0, 200.0, &wide, &document.locale());
                read += 1;
            }
        }
    }
    assert_eq!(read, 36);
}

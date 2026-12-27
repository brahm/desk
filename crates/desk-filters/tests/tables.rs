// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Tables and charts saved as ODT and read back (TAB-01, GRF-01,
//! IOP-01, IOP-15).

use std::sync::Arc;

use desk_chart::{
    AxisSide, Chart, ChartKind, ErrorAmount, ErrorBars, RadarStyle, Scale, SeriesFill, SeriesStyle,
    Symbol, TickPlace, TrendKind, Trendline,
};
use desk_filters::{read_odt, write_odt};
use desk_model::{Anchor, Document, Editor, Frame, Object, ObjectKind};
use desk_odf as odf;
use desk_table::{Area, CellFill, Content, Format, Negative, Num, Rgba};

fn document() -> Document {
    document_with(|_| {})
}

/// The same, with a change to the table.
fn document_with(change: impl FnOnce(&mut desk_model::Table)) -> Document {
    let mut editor = Editor::new(Document::new_word_processing());
    let mut table = desk_model::Table::new(4, 3);
    table.name = "Vendas".into();
    for (r, row) in [
        ["", "Jan", "Fev"],
        ["Norte", "10", "12,5"],
        ["Sul", "7", "9"],
    ]
    .iter()
    .enumerate()
    {
        for (c, text) in row.iter().enumerate() {
            table.type_text(r as u32, c as u32, text, &desk_table::Locale::pt_br());
        }
    }
    table.set_content(3, 1, Content::Formula("=SUM(B2:B3)".into()));
    table.set_content(3, 2, Content::Formula("=SUM(C2:C3)".into()));
    table.cell_mut(1, 1).format = Format::Number {
        decimals: Some(2),
        thousands: true,
        negative: Negative::Minus,
    };
    table.cell_mut(1, 0).style.fill = Some(CellFill::Color(Rgba::rgb(200, 30, 30)));
    table.cell_mut(1, 0).style.text.change_letters(|letters| {
        letters.weight = Some(desk_model::FontWeight::BOLD);
    });
    // A cell whose text does not wrap, kept as fo:wrap-option (B-092).
    table.cell_mut(2, 0).style.wrap = false;
    table
        .merge(
            Area {
                row: 0,
                col: 1,
                rows: 1,
                cols: 2,
            },
            &desk_table::Locale::en_us(),
        )
        .unwrap();
    change(&mut table);
    let mut chart = Chart::new(ChartKind::StackedBar);
    chart.title = Some("Vendas por região".into());
    chart.three_d = true;
    chart.scene.bar_shape = desk_chart::BarShape::Cylinder;
    editor
        .edit("Insert", |edit| {
            let mut o = Object::new(
                edit.new_id(),
                ObjectKind::Table(Arc::new(table)),
                Frame::from_pt(72.0, 72.0, 216.0, 80.0),
            );
            o.anchor = Anchor::Page(0);
            let table = o.id;
            edit.add_object(o)?;
            edit.add_cell_comment(
                table,
                2,
                2,
                desk_model::Comment {
                    id: table,
                    author: "Ana".into(),
                    date: Some("2026-11-23T10:00:00".into()),
                    text: "Conferir".into(),
                    replies: Arc::new([desk_model::Reply {
                        author: "Rui".into(),
                        date: None,
                        text: "Conferido".into(),
                    }]),
                    surface: None,
                },
            )?;
            let mut o = Object::new(
                edit.new_id(),
                ObjectKind::Chart(Arc::new(chart)),
                Frame::from_pt(72.0, 200.0, 300.0, 200.0),
            );
            o.anchor = Anchor::Page(0);
            edit.add_object(o)
        })
        .unwrap();
    editor.document().clone()
}

/// The comment of a cell of the table, with its replies.
fn cell_comment(document: &Document, row: u32, col: u32) -> Option<desk_model::Comment> {
    let place = document
        .cell_comments()
        .into_iter()
        .find(|c| (c.row, c.col) == (row, col))?;
    document.comments().get(place.id).cloned()
}

/// The table without the identifiers of the comments of its cells, which
/// are those of its document.
fn without_comments(mut table: desk_model::Table) -> desk_model::Table {
    for ((r, c), _) in table.comments() {
        table.cell_mut(r, c).comment = None;
    }
    table
}

fn table_of(document: &Document) -> desk_model::Table {
    document
        .objects()
        .iter()
        .find_map(|o| match &o.kind {
            ObjectKind::Table(t) => Some((**t).clone()),
            _ => None,
        })
        .expect("a table")
}

fn chart_of(document: &Document) -> Chart {
    document
        .objects()
        .iter()
        .find_map(|o| match &o.kind {
            ObjectKind::Chart(c) => Some((**c).clone()),
            _ => None,
        })
        .expect("a chart")
}

#[test]
fn tab_01_grf_01_tables_and_charts_survive_odt() {
    let before = document();
    let bytes = write_odt(&before).unwrap();
    let after = read_odt(&bytes).unwrap();
    assert_eq!(
        without_comments(table_of(&after)),
        without_comments(table_of(&before))
    );
    let comment = cell_comment(&after, 2, 2).unwrap();
    let first = cell_comment(&before, 2, 2).unwrap();
    assert_eq!(
        (
            &comment.author,
            &comment.date,
            &comment.text,
            &comment.replies
        ),
        (&first.author, &first.date, &first.text, &first.replies)
    );
    assert_eq!(chart_of(&after), chart_of(&before));
}

/// The objects of a document of ODF, those in groups among them.
fn objects(document: &mut odf::TextDocument) -> Vec<&mut odf::DrawObject> {
    let mut out: Vec<&mut odf::DrawObject> = document.page_objects.iter_mut().collect();
    for p in &mut document.body {
        out.extend(p.frames.iter_mut());
    }
    out
}

#[test]
fn iop_01_other_programs_read_the_cells_and_the_chart() {
    let bytes = write_odt(&document()).unwrap();
    let mut plain = odf::read_odt(&bytes).unwrap();
    // As another program keeps it: without what only Desk reads.
    for o in objects(&mut plain) {
        match &mut o.kind {
            odf::DrawKind::Table(t) => t.desk = None,
            odf::DrawKind::Object { desk, .. } => *desk = None,
            _ => {}
        }
    }
    assert_eq!(plain.charts.len(), 1);
    let chart = &plain.charts[0].1;
    assert_eq!(chart.class, "bar");
    assert!(chart.horizontal && chart.stacked && chart.three_d);
    // The cylinders of B-086 are the solid type of ODF.
    assert!(chart.cylinder);
    assert_eq!(chart.series.len(), 2);
    assert_eq!(chart.categories, ["2007", "2008", "2009", "2010"]);
    let after = read_odt(&odf::write_odt(&plain).unwrap()).unwrap();
    let table = table_of(&after);
    assert_eq!(table.name, "Vendas");
    assert_eq!(table.cell(1, 0).content, Content::Text("Norte".into()));
    assert_eq!(table.cell(1, 2).content, Content::Number(Num(12.5)));
    assert_eq!(
        table.cell(3, 1).content,
        Content::Formula("=SUM(B2:B3)".into())
    );
    assert_eq!(
        table.span(0, 1),
        Area {
            row: 0,
            col: 1,
            rows: 1,
            cols: 2
        }
    );
    assert_eq!(
        table.cell(1, 0).style.text.letters().weight,
        Some(desk_model::FontWeight::BOLD)
    );
    assert_eq!(
        table.cell(1, 0).style.fill,
        Some(CellFill::Color(Rgba::rgb(200, 30, 30)))
    );
    // The comment of the cell is its annotation, and the reply is in it.
    let comment = cell_comment(&after, 2, 2).unwrap();
    assert_eq!(&*comment.text, "Conferir");
    assert_eq!(&*comment.replies[0].text, "Conferido");
    assert_eq!(table.header_rows(), 1);
    let chart = chart_of(&after);
    assert_eq!(chart.kind, ChartKind::StackedBar);
    assert_eq!(chart.title.as_deref(), Some("Vendas por região"));
    assert_eq!(chart.series_count(), 2);
    assert_eq!(chart.value(1, 3), Some(58.0));
    assert_eq!(chart.scene.bar_shape, desk_chart::BarShape::Cylinder);
}

/// The table of [`document`] with a footer that sums its columns by the
/// names of their headers.
fn by_header_names() -> Document {
    let document = document();
    let mut object = document
        .objects()
        .iter()
        .find(|o| matches!(o.kind, ObjectKind::Table(_)))
        .cloned()
        .expect("a table");
    let mut table = table_of(&document);
    // The headers of their own, not merged as in the other tests.
    table.unmerge(0, 1);
    let pt = desk_table::Locale::pt_br();
    table.type_text(0, 1, "Jan", &pt);
    table.type_text(0, 2, "Fev", &pt);
    table.set_footer_rows(1).unwrap();
    table.set_content(3, 1, Content::Formula("=SUM(Jan)".into()));
    table.set_content(3, 2, Content::Formula("=SUM('fev')".into()));
    object.kind = ObjectKind::Table(Arc::new(table));
    let mut editor = Editor::new(document);
    editor
        .edit("Formulas", |edit| edit.replace_object(object))
        .unwrap();
    editor.document().clone()
}

#[test]
fn iop_15_formulas_that_name_headers_keep_the_names_and_compute() {
    let before = by_header_names();
    let after = read_odt(&write_odt(&before).unwrap()).unwrap();
    let table = table_of(&after);
    // The names are kept as they were typed, not turned into ranges,
    // and are found whatever their case.
    assert_eq!(
        table.cell(3, 1).content,
        Content::Formula("=SUM(Jan)".into())
    );
    assert_eq!(
        table.cell(3, 2).content,
        Content::Formula("=SUM('fev')".into())
    );
    let values = table.values(0.0, &desk_table::Locale::en_us());
    assert_eq!(values.get(3, 1), &desk_table::Value::Number(17.0));
    assert_eq!(values.get(3, 2), &desk_table::Value::Number(21.5));
}

/// A document of one chart.
fn chart_document(chart: Chart) -> Document {
    let mut editor = Editor::new(Document::new_word_processing());
    editor
        .edit("Insert", |edit| {
            let mut o = Object::new(
                edit.new_id(),
                ObjectKind::Chart(Arc::new(chart)),
                Frame::from_pt(72.0, 72.0, 300.0, 200.0),
            );
            o.anchor = Anchor::Page(0);
            edit.add_object(o)
        })
        .unwrap();
    editor.document().clone()
}

/// The chart of a document as another program reads it: from the chart
/// of ODF alone, without what only Desk reads.
fn as_others_read(document: &Document) -> (odf::ChartDocument, Chart) {
    let bytes = write_odt(document).unwrap();
    let mut plain = odf::read_odt(&bytes).unwrap();
    for o in objects(&mut plain) {
        if let odf::DrawKind::Object { desk, .. } = &mut o.kind {
            *desk = None;
        }
    }
    let chart = plain.charts[0].1.clone();
    let after = read_odt(&odf::write_odt(&plain).unwrap()).unwrap();
    (chart, chart_of(&after))
}

#[test]
fn w141_w142_w145_donut_radar_and_bubble_charts_survive_odt() {
    let mut donut = Chart::new(ChartKind::Donut);
    donut.inner_radius = 65;
    let mut bubble = Chart::new(ChartKind::Bubble);
    bubble.share_x = true;
    bubble.bubble.by_diameter = true;
    let mut radar = Chart::new(ChartKind::Radar);
    radar.radar_circular = true;
    let mut column = Chart::new(ChartKind::StackedColumn);
    column.corner_radius = 25;
    column.outside_corners_only = true;
    for chart in [donut, bubble, radar, column] {
        let before = chart_document(chart);
        let after = read_odt(&write_odt(&before).unwrap()).unwrap();
        assert_eq!(chart_of(&after), chart_of(&before));
    }
}

#[test]
fn w141_other_programs_read_donuts_radars_and_bubbles() {
    let (odf_chart, chart) = as_others_read(&chart_document(Chart::new(ChartKind::Donut)));
    assert_eq!(odf_chart.class, "ring");
    assert_eq!(chart.kind, ChartKind::Donut);
    let (odf_chart, chart) = as_others_read(&chart_document(Chart::new(ChartKind::Radar)));
    assert_eq!(odf_chart.class, "filled-radar");
    assert_eq!(chart.kind, ChartKind::Radar);
    // Its lines go along with the areas (B-355), which show as they did.
    assert_eq!(chart.radar.style, RadarStyle::AreaAndLine);
    assert_eq!(chart.style(0).opacity, 100);
    let mut areas = Chart::new(ChartKind::Radar);
    areas.radar.style = RadarStyle::Area;
    let (_, areas) = as_others_read(&chart_document(areas));
    assert_eq!(areas.radar.style, RadarStyle::Area);
    assert_eq!(chart.value(1, 3), Some(58.0));
    let mut lines = Chart::new(ChartKind::Radar);
    lines.radar.style = RadarStyle::Line;
    let (odf_chart, chart) = as_others_read(&chart_document(lines));
    assert_eq!(odf_chart.class, "radar");
    assert_eq!(chart.radar.style, RadarStyle::Line);
    // A bubble has its x and its y values, and its sizes (B-354).
    let bubble = Chart::new(ChartKind::Bubble);
    let (odf_chart, chart) = as_others_read(&chart_document(bubble.clone()));
    assert_eq!(odf_chart.class, "bubble");
    assert_eq!(odf_chart.series.len(), 1);
    assert_eq!(odf_chart.series[0].name, "Region 2");
    assert_eq!(chart.kind, ChartKind::Bubble);
    let values = |chart: &Chart, s| (0..4).map(|c| chart.value(s, c)).collect::<Vec<_>>();
    let [all, read] = [&bubble, &chart].map(|chart| [0, 1, 2].map(|s| values(chart, s)));
    assert_eq!(read, all);
    // Shared x values go to each series.
    let mut shared = Chart::new(ChartKind::Scatter);
    shared.data.insert_row(2, "Region 3".into());
    shared.share_x = true;
    let (odf_chart, _) = as_others_read(&chart_document(shared));
    assert_eq!(odf_chart.series.len(), 2);
    assert_eq!(odf_chart.series[0].x_values, odf_chart.series[1].x_values);
}

/// The chart object of a document of one chart, as it is in its file. The
/// file goes to the validation of the CI under a name.
fn chart_object(name: &str, chart: Chart) -> String {
    let bytes = write_odt(&chart_document(chart)).unwrap();
    if let Some(dir) = std::env::var_os("DESK_ODF_OUT") {
        let file = std::path::Path::new(&dir).join(format!("chart-{name}.odt"));
        std::fs::write(file, &bytes).unwrap();
    }
    let folder = &odf::read_odt(&bytes).unwrap().charts[0].0;
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(&bytes)).unwrap();
    let folder = folder.trim_start_matches("./");
    let content = zip.by_name(&format!("{folder}/content.xml")).unwrap();
    std::io::read_to_string(content).unwrap()
}

/// The attributes of the first element that starts as this does.
fn attributes<'a>(xml: &'a str, element: &str) -> &'a str {
    let from = xml.find(element).unwrap_or_else(|| panic!("no {element}"));
    let rest = &xml[from..];
    &rest[..rest.find('>').unwrap()]
}

/// What the style of a name holds.
fn style_named<'a>(xml: &'a str, name: &str) -> &'a str {
    let start = format!("<style:style style:name=\"{name}\"");
    let from = xml
        .find(&start)
        .unwrap_or_else(|| panic!("no style {name}"));
    let rest = &xml[from..];
    &rest[..rest.find("</style:style>").unwrap()]
}

#[track_caller]
fn has(xml: &str, parts: &[&str]) {
    for part in parts {
        assert!(xml.contains(part), "no {part} in {xml}");
    }
}

/// B-352, T121 AC-24: the axes, the gridlines and the plot.
#[test]
fn b_352_other_programs_draw_the_axes_of_a_chart() {
    let mut chart = Chart::new(ChartKind::Column);
    chart.value_axis.title = Some("Milhares".into());
    chart.value_axis.min = Some(Num(0.0));
    chart.value_axis.max = Some(Num(120.0));
    chart.value_axis.steps = Some(4);
    chart.value_axis.minor_gridlines = true;
    chart.value_axis.minor_steps = 1;
    chart.value_axis.minor_ticks = true;
    chart.value_axis.number.prefix = "R$ ".into();
    chart.category_axis.ticks = true;
    chart.category_axis.tick_place = TickPlace::Inside;
    chart.background = Some(CellFill::Color(Rgba::rgb(255, 250, 220)));
    let xml = chart_object("axes", chart.clone());
    let y = style_named(&xml, "y");
    has(
        y,
        &[
            "chart:minimum=\"0\"",
            "chart:maximum=\"120\"",
            "chart:interval-major=\"30\"",
            "chart:interval-minor-divisor=\"2\"",
            "chart:tick-marks-minor-inner=\"false\"",
            "chart:tick-marks-minor-outer=\"true\"",
            "style:data-style-name=\"N1\"",
            &format!("chart:gap-width=\"{}\"", chart.set_gap),
        ],
    );
    has(
        &xml,
        &["<number:text>R$ </number:text>", ">Milhares</text:p>"],
    );
    let x = style_named(&xml, "x");
    has(
        x,
        &[
            "chart:tick-marks-major-inner=\"true\"",
            "chart:tick-marks-major-outer=\"false\"",
        ],
    );
    has(style_named(&xml, "wall"), &["draw:fill-color=\"#fffadc\""]);

    // The text of a part (T121, C5-chart-panes AC-54).
    let mut worded = Chart::new(ChartKind::Column);
    worded.title = Some("Vendas".into());
    worded.change_text(desk_model::chart::ChartPart::Title, |text| {
        (text.underline, text.strikethrough) = (true, true);
        text.background = Some(CellFill::Color(Rgba::rgb(255, 250, 220)));
        text.set_face(300);
    });
    // The name of an axis is in a text of its own (C5-chart-panes AC-61).
    worded.value_axis.title = Some("Money".into());
    let name = desk_model::chart::ChartPart::AxisName(desk_model::chart::AxisId::Value);
    worded.change_text(name, |text| text.italic = true);
    // The frame of the chart is 300 by 200 points (C5-chart-panes AC-58).
    worded.legend_look.place = Some([0.5, 0.25, 0.4].map(desk_model::table::Num));
    let words = chart_object("words", worded);
    has(
        attributes(&words, "<chart:legend"),
        &["svg:x=\"150pt\"", "svg:y=\"50pt\""],
    );
    let italic = "fo:font-style=\"italic\"";
    has(style_named(&words, "y-title"), &[italic]);
    assert!(!style_named(&words, "y").contains(italic));
    has(
        style_named(&words, "title"),
        &[
            "style:text-underline-style=\"solid\"",
            "style:text-line-through-style=\"solid\"",
            "fo:font-weight=\"300\"",
            "draw:fill-color=\"#fffadc\"",
        ],
    );
    has(style_named(&xml, "y-minor"), &["svg:stroke-color="]);
    has(
        attributes(&xml, "<chart:legend"),
        &["chart:legend-position=\"top\""],
    );

    // The first bar of Desk is at the top.
    let xml = chart_object("bars", Chart::new(ChartKind::Bar));
    has(
        style_named(&xml, "x"),
        &["chart:reverse-direction=\"true\""],
    );
    has(style_named(&xml, "y"), &["chart:axis-position=\"end\""]);

    let mut deep = Chart::new(ChartKind::Column);
    deep.three_d = true;
    deep.value_axis.side = AxisSide::Right;
    let xml = chart_object("right-3d", deep);
    let right = "chart:axis-label-position=\"outside-end\"";
    has(style_named(&xml, "y"), &[right]);

    let mut percent = Chart::new(ChartKind::StackedColumn);
    percent.value_axis.scale = Scale::Percent;
    let xml = chart_object("percent", percent);
    has(style_named(&xml, "pa"), &["chart:percentage=\"true\""]);

    let xml = chart_object("two-axis", Chart::new(ChartKind::TwoAxis));
    has(&xml, &["chart:name=\"secondary-y\""]);
    has(&xml, &["chart:attached-axis=\"secondary-y\""]);
}

/// B-352, T122 AC-24, T124 AC-24, T126 AC-24: the series with their labels,
/// error bars and trendlines.
#[test]
fn b_352_other_programs_draw_the_series_of_a_chart() {
    let mut chart = Chart::new(ChartKind::Column);
    let mut first = SeriesStyle::nth(0);
    first.fill = SeriesFill::Gradient(Rgba::rgb(255, 0, 0), Rgba::rgb(255, 255, 0));
    first.labels.show = true;
    first.labels.number.format = Some(Format::Number {
        decimals: Some(1),
        thousands: true,
        negative: Negative::Minus,
    });
    first.trend = Some(Trendline {
        show_equation: true,
        ..Trendline::new(TrendKind::Polynomial(3))
    });
    let mut second = SeriesStyle::nth(1);
    second.stroke = Some((2000, Rgba::rgb(0, 0, 120)));
    second.stroke_style = desk_table::LineStyle::Dashed;
    second.errors = Some(ErrorBars::new(ErrorAmount::Percent(Num(20.0))));
    chart.series = vec![first, second.clone()];
    let part = desk_chart::ChartPart::Series(0);
    chart.text_of_mut(part).font = "Noto Serif".into();
    let xml = chart_object("series", chart.clone());
    has(
        style_named(&xml, "s1-equation"),
        &["style:font-name=\"Noto Serif\""],
    );
    has(&xml, &["<style:font-face style:name=\"Noto Serif\""]);
    has(
        style_named(&xml, "s1"),
        &[
            "draw:fill=\"gradient\"",
            "chart:data-label-number=\"value\"",
            "chart:label-position=\"outside\"",
        ],
    );
    has(
        style_named(&xml, "s1-trend"),
        &[
            "chart:regression-type=\"polynomial\"",
            "chart:regression-max-degree=\"3\"",
        ],
    );
    has(&xml, &["chart:display-equation=\"true\""]);
    has(
        style_named(&xml, "s2"),
        &["draw:stroke=\"dash\"", "svg:stroke-width=\"2pt\""],
    );
    has(
        style_named(&xml, "s2-errors-y"),
        &[
            "chart:error-category=\"percentage\"",
            "chart:error-percentage=\"20\"",
        ],
    );

    // ODF has one deviation, so that half of one goes as its length.
    second.errors = Some(ErrorBars::new(ErrorAmount::StandardDeviation(Num(0.5))));
    chart.series[1] = second;
    let xml = chart_object("deviations", chart.clone());
    let errors = style_named(&xml, "s2-errors-y");
    has(errors, &["chart:error-category=\"constant\""]);
    let length = desk_chart::error_lengths(
        &ErrorAmount::StandardDeviation(Num(0.5)),
        &(0..4).map(|c| chart.value(1, c)).collect::<Vec<_>>(),
    )[0]
    .0;
    has(errors, &[&format!("chart:error-upper-limit=\"{length}\"")]);

    let mut line = Chart::new(ChartKind::Line);
    let mut style = SeriesStyle::nth(0);
    style.symbol = Symbol::Diamond;
    style.symbol_size = 9;
    line.series = vec![style];
    let xml = chart_object("line", line);
    has(
        style_named(&xml, "s1"),
        &[
            "chart:symbol-name=\"diamond\"",
            "chart:symbol-width=\"9pt\"",
        ],
    );

    let mut points = Chart::new(ChartKind::Scatter);
    points.series[1].symbol = Symbol::None;
    let xml = chart_object("no-symbols", points);
    has(style_named(&xml, "s1"), &["chart:symbol-type=\"none\""]);

    // Every kind goes to the validation, in 2D and in 3D.
    for kind in ChartKind::ALL {
        chart_object(&format!("{kind:?}"), Chart::new(kind));
        if kind.has_3d() {
            let mut chart = Chart::new(kind);
            chart.three_d = true;
            chart_object(&format!("{kind:?}-3d"), chart);
        }
    }
}

/// B-352, T128 AC-24: a pie of Desk has a slice for each series, and one of
/// ODF for each category.
#[test]
fn b_352_a_pie_keeps_its_slices_in_other_programs() {
    for kind in [ChartKind::Pie, ChartKind::Donut] {
        let mut chart = Chart::new(kind);
        let mut second = SeriesStyle::nth(1);
        second.fill = SeriesFill::Color(Rgba::rgb(200, 30, 30));
        second.explode = 20;
        chart.series = vec![SeriesStyle::nth(0), second];
        chart.pie.rotation = 90;
        let xml = chart_object(&format!("round-{kind:?}"), chart.clone());
        has(style_named(&xml, "pa"), &["chart:angle-offset=\"0\""]);
        has(style_named(&xml, "s1-2"), &["chart:pie-offset=\"20\""]);

        let (odf_chart, read) = as_others_read(&chart_document(chart.clone()));
        assert_eq!(odf_chart.categories, ["Region 1", "Region 2"]);
        assert_eq!(odf_chart.series.len(), 1);
        assert_eq!(
            odf_chart.series[0].values,
            [chart.value(0, 0), chart.value(1, 0)]
        );
        assert_eq!(read.kind, kind);
        assert_eq!(read.series_count(), 2);
        assert_eq!(read.series_name(1), "Region 2");
        assert_eq!(read.value(1, 0), chart.value(1, 0));
        assert_eq!(read.style(1).color(), Rgba::rgb(200, 30, 30));
    }
}

/// B-355, T121 AC-25, T125: the axes, the texts and what is behind a chart that
/// another program kept.
#[test]
fn b_355_the_axes_of_a_chart_of_another_program_are_read() {
    let mut chart = Chart::new(ChartKind::Column);
    chart.title = Some("Vendas".into());
    chart.value_axis.title = Some("Milhares".into());
    chart.category_axis.title = Some("Anos".into());
    (chart.value_axis.min, chart.value_axis.max) = (Some(Num(-10.0)), Some(Num(120.0)));
    chart.value_axis.steps = Some(5);
    (
        chart.value_axis.minor_gridlines,
        chart.value_axis.minor_steps,
    ) = (true, 3);
    chart.value_axis.minor_grid.line = desk_table::Border {
        width: 2_000,
        color: Rgba::rgb(9, 8, 7),
        style: desk_table::LineStyle::Dotted,
    };
    chart.value_axis.number.format = Some(Format::Number {
        decimals: Some(2),
        thousands: true,
        negative: Negative::Minus,
    });
    chart.value_axis.label_angle = -45;
    (chart.category_axis.ticks, chart.category_axis.tick_place) = (true, TickPlace::Inside);
    chart.category_axis.line = true;
    chart.background = Some(CellFill::Color(Rgba::rgb(255, 250, 220)));
    chart.border = Some(desk_table::Border::solid(3_000, Rgba::rgb(1, 2, 3)));
    (chart.set_gap, chart.bar_gap) = (80, 20);
    chart.change_text(desk_model::chart::ChartPart::Title, |text| {
        (text.size, text.italic, text.color) = (20_000, true, Rgba::rgb(200, 0, 0));
    });
    let (_, read) = as_others_read(&chart_document(chart.clone()));
    assert_eq!(read.title, chart.title);
    let title = desk_model::chart::ChartPart::Title;
    assert_eq!(read.text_of(title), chart.text_of(title));
    assert_eq!(read.value_axis, chart.value_axis);
    assert_eq!(read.category_axis, chart.category_axis);
    assert_eq!(
        (&read.background, read.border),
        (&chart.background, chart.border)
    );
    assert_eq!((read.set_gap, read.bar_gap), (80, 20));

    // No axis shows, and the values go by a scale of their own. Tick marks
    // would bring the line back, as others draw both or none.
    let mut plain = Chart::new(ChartKind::StackedColumn);
    plain.value_axis.scale = Scale::Percent;
    plain.value_axis.labels = false;
    (plain.value_axis.gridlines, plain.category_axis.line) = (false, false);
    (plain.value_axis.ticks, plain.category_axis.ticks) = (false, false);
    let (_, read) = as_others_read(&chart_document(plain));
    assert_eq!(read.value_axis.scale, Scale::Percent);
    assert!(!read.value_axis.labels && !read.value_axis.gridlines);
    assert!(!read.category_axis.line);
    let mut logarithmic = Chart::new(ChartKind::Line);
    logarithmic.value_axis.scale = Scale::Logarithmic;
    let (_, read) = as_others_read(&chart_document(logarithmic));
    assert_eq!(read.value_axis.scale, Scale::Logarithmic);
}

/// B-354, T116, T124 AC-26, T126 AC-26: the amounts of error bars and the
/// pictures of the fills go in the object of the chart, where other programs
/// look for them.
#[test]
fn b_354_amounts_and_pictures_are_in_the_object_of_the_chart() {
    use desk_model::{ImageFill, Picture};
    let svg = |side: u16| {
        let svg = format!(
            r##"<svg xmlns="http://www.w3.org/2000/svg" width="{side}" height="{side}"><circle cx="8" cy="8" r="7" fill="#00aa{side}"/></svg>"##
        );
        Picture::from_svg(svg.into_bytes(), side.into(), side.into()).unwrap()
    };
    let (dots, waves) = (svg(16), svg(40));
    let fill = |picture: &Picture, mode| CellFill::Image {
        picture: picture.clone(),
        mode,
        tint: None,
    };
    let mut chart = Chart::new(ChartKind::Column);
    let amounts = [(1.0, 2.0), (3.0, 0.5), (0.0, 4.0), (5.0, 6.0)];
    let amounts = amounts.map(|(up, down)| (Num(up), Num(down)));
    let mut first = SeriesStyle::nth(0);
    first.fill = SeriesFill::Fill(fill(&dots, ImageFill::Stretch));
    first.errors = Some(ErrorBars::new(ErrorAmount::Custom(amounts.into())));
    let mut second = SeriesStyle::nth(1);
    second.fill = SeriesFill::Fill(fill(&waves, ImageFill::Tile(50)));
    chart.series = vec![first, second];
    chart.background = Some(fill(&dots, ImageFill::ScaleToFill));
    let bytes = write_odt(&chart_document(chart.clone())).unwrap();
    let zip = zip::ZipArchive::new(std::io::Cursor::new(&bytes)).unwrap();
    let names = zip.file_names().map(|name| name.unwrap().into_owned());
    let files: Vec<_> = names.filter(|name| name.contains("Pictures/")).collect();
    assert_eq!(files.len(), 2, "each picture once: {files:?}");
    assert!(files.iter().all(|name| name.starts_with("Object ")));
    let xml = chart_object("amounts-and-pictures", chart.clone());
    has(
        style_named(&xml, "s1-errors-y"),
        &[
            "chart:error-category=\"cell-range\"",
            "chart:error-upper-range=\"local-table.$C$2:.$C$5\"",
            "chart:error-lower-range=\"local-table.$D$2:.$D$5\"",
        ],
    );
    // Desk reads its own file, and the object alone as others do.
    let own = chart_of(&read_odt(&bytes).unwrap());
    let (_, read) = as_others_read(&chart_document(chart.clone()));
    for read in [own, read] {
        assert_eq!(read.background, chart.background);
        for s in 0..2 {
            assert_eq!(read.style(s).fill, chart.style(s).fill);
        }
        let errors = read
            .style(0)
            .errors
            .as_ref()
            .map(|errors| errors.amount.clone());
        assert_eq!(errors, Some(ErrorAmount::Custom(amounts.into())));
    }

    // Those along x have cells too.
    let mut points = Chart::new(ChartKind::Scatter);
    let y = points.point_series()[0].y;
    points.series = (0..=y).map(SeriesStyle::nth).collect();
    points.series[y].x_errors = Some(ErrorBars::new(ErrorAmount::Custom(amounts.into())));
    chart_object("amounts-along-x", points.clone());
    let (_, read) = as_others_read(&chart_document(points));
    let y = read.point_series()[0].y;
    let errors = read.style(y).x_errors.clone();
    let errors = errors.map(|errors| errors.amount);
    assert_eq!(errors, Some(ErrorAmount::Custom(amounts.into())));
}

/// B-355, T122 AC-25, T124 AC-25, T126 AC-25: the series of a chart that another program kept.
#[test]
fn b_355_the_series_of_a_chart_of_another_program_are_read() {
    let mut chart = Chart::new(ChartKind::Column);
    let mut first = SeriesStyle::nth(0);
    first.fill = SeriesFill::Gradient(Rgba::rgb(255, 0, 0), Rgba::rgb(255, 255, 0));
    first.opacity = 60;
    first.labels.show = true;
    first.labels.position = desk_chart::LabelPosition::InsideEnd;
    first.trend = Some(Trendline {
        show_equation: true,
        label: "Curva".into(),
        color: Some(Rgba::rgb(4, 5, 6)),
        ..Trendline::new(TrendKind::Polynomial(3))
    });
    let mut second = SeriesStyle::nth(1);
    second.stroke = Some((2000, Rgba::rgb(0, 0, 120)));
    second.stroke_style = desk_table::LineStyle::Dashed;
    second.errors = Some(ErrorBars {
        direction: desk_chart::ErrorDirection::Positive,
        ..ErrorBars::new(ErrorAmount::Percent(Num(20.0)))
    });
    chart.series = vec![first, second];
    let (_, read) = as_others_read(&chart_document(chart.clone()));
    let (now, was) = (read.style(0), chart.style(0));
    assert_eq!(now.fill.as_fill(), was.fill.as_fill());
    assert_eq!((now.opacity, &now.trend), (60, &was.trend));
    assert!(now.labels.show);
    assert_eq!(now.labels.position, was.labels.position);
    assert_eq!(now.errors, None);
    let (now, was) = (read.style(1), chart.style(1));
    assert_eq!(
        (now.stroke, now.stroke_style),
        (was.stroke, was.stroke_style)
    );
    assert_eq!((&now.errors, now.labels.show), (&was.errors, false));

    // The lines, with their marks.
    let mut line = Chart::new(ChartKind::Line);
    let mut style = SeriesStyle::nth(0);
    (style.symbol, style.symbol_size, style.curved) = (Symbol::Diamond, 9, true);
    style.symbol_fill = Some(SeriesFill::Color(Rgba::rgb(7, 7, 7)));
    (style.line_width, style.line_style) = (4_000, desk_table::LineStyle::Dotted);
    // ODF has the curves of the whole chart.
    line.series = vec![style.clone(), SeriesStyle::nth(1)];
    line.series[1].curved = true;
    line.set_line(1, None);
    line.series[1].symbol = Symbol::Square;
    let (_, read) = as_others_read(&chart_document(line));
    let now = read.style(0);
    assert_eq!(
        (now.symbol, now.symbol_size, now.curved),
        (Symbol::Diamond, 9, true)
    );
    assert_eq!(
        (&now.symbol_fill, now.color()),
        (&style.symbol_fill, style.color())
    );
    assert_eq!((now.line_width, now.line_style), (4_000, style.line_style));
    assert!(read.style(1).no_line && read.style(1).symbol == Symbol::Square);

    // A series of lines beside one of columns, and one by the second axis.
    for kind in [ChartKind::Mixed, ChartKind::TwoAxis] {
        let chart = Chart::new(kind);
        let (_, read) = as_others_read(&chart_document(chart.clone()));
        assert_eq!(read.kind, kind);
        for s in 0..2 {
            assert_eq!(read.style(s).kind, chart.style(s).kind);
            assert_eq!(read.on_second_axis(s), chart.on_second_axis(s));
        }
    }

    // The points of a scatter chart, joined or not.
    let mut points = Chart::new(ChartKind::Scatter);
    let (_, read) = as_others_read(&chart_document(points.clone()));
    assert!(!read.style(1).connect);
    points.series[1].connect = true;
    let (_, read) = as_others_read(&chart_document(points));
    assert!(read.style(1).connect);
}

/// B-355, T128 AC-25: the slices of a pie that another program kept.
#[test]
fn b_355_the_slices_of_a_pie_of_another_program_are_read() {
    let mut chart = Chart::new(ChartKind::Pie);
    (chart.pie.series_names, chart.pie.percentages) = (true, true);
    chart.pie.rotation = 120;
    for style in chart.styles_mut() {
        style.labels.show = true;
    }
    chart.split_slice_labels();
    chart.set_outline(0, Some(desk_table::Border::solid(2_000, Rgba::BLACK)));
    let second = &mut chart.styles_mut()[1];
    (second.explode, second.labels.show) = (25, false);
    let (_, read) = as_others_read(&chart_document(chart.clone()));
    assert_eq!(read.pie.rotation, 120);
    assert_eq!(read.style(0).stroke, Some((2_000, Rgba::BLACK)));
    let labels = read.style(0).labels;
    assert!(labels.show && labels.series_name);
    let percent = |format: &Option<Format>| matches!(format, Some(Format::Percent { .. }));
    assert!(percent(&labels.number.format), "{labels:?}");
    assert_eq!(read.style(1).explode, 25);
    assert!(!read.style(1).labels.show);
}

/// T122, T128 (C5-chart-panes AC-32, AC-33): the label of a slice says what
/// it says in Desk.
#[test]
fn t128_the_labels_of_slices_go_to_other_programs() {
    let mut chart = Chart::new(ChartKind::Pie);
    (chart.pie.series_names, chart.pie.percentages) = (true, true);
    for style in chart.styles_mut() {
        style.labels.show = true;
    }
    chart.split_slice_labels();
    let own = &mut chart.styles_mut()[1].labels;
    own.series_name = false;
    own.number.format = Some(Format::Number {
        decimals: Some(2),
        thousands: false,
        negative: desk_table::Negative::Minus,
    });
    let xml = chart_object("slice-labels", chart);
    let first = style_named(&xml, "s1-1");
    let percent = &[
        "chart:data-label-number=\"percentage\"",
        "chart:data-label-text=\"true\"",
        "style:percentage-data-style-name=",
    ];
    has(first, percent);
    assert!(!first.contains("style:data-style-name="), "{first}");
    let second = style_named(&xml, "s1-2");
    let value = &[
        "chart:data-label-number=\"value\"",
        "chart:data-label-text=\"false\"",
        "style:data-style-name=",
    ];
    has(second, value);
    assert!(!second.contains("style:percentage"), "{second}");
}

#[test]
fn t126_the_look_of_one_series_goes_to_other_programs() {
    // C5-chart-panes AC-38 to AC-41. T126.
    let red = desk_table::Border::solid(2_000, Rgba::rgb(200, 0, 0));
    let mut chart = Chart::new(ChartKind::Column);
    chart.styles_mut()[0].fill = SeriesFill::from(None);
    chart.set_outline(0, Some(red));
    let xml = chart_object("series-outline", chart);
    let own = style_named(&xml, "s1");
    has(own, &["draw:fill=\"none\"", "svg:stroke-color=\"#c80000\""]);
    has(style_named(&xml, "s2"), &["draw:stroke=\"none\""]);

    // The points of a line alone, in a color of theirs.
    let mut chart = Chart::new(ChartKind::Line);
    chart.set_line(0, None);
    chart.styles_mut()[0].symbol_fill = Some(SeriesFill::Color(red.color));
    chart.set_line(1, Some(red));
    let xml = chart_object("series-points", chart);
    let points = &["chart:lines=\"false\"", "draw:fill-color=\"#c80000\""];
    has(style_named(&xml, "s1"), points);
    let line = &["chart:lines=\"true\"", "svg:stroke-color=\"#c80000\""];
    has(style_named(&xml, "s2"), line);

    let mut chart = Chart::new(ChartKind::Pie);
    chart.set_outline(0, None);
    let xml = chart_object("slice-outline", chart);
    has(style_named(&xml, "s1-1"), &["draw:stroke=\"none\""]);
    has(style_named(&xml, "s1-2"), &["svg:stroke-color=\"#ffffff\""]);
}

#[test]
fn w141_an_interactive_chart_survives_odt_and_others_read_all_its_data_sets() {
    let mut chart = Chart::new(ChartKind::Bar);
    chart.interactive = Some(desk_model::chart::Interactive {
        buttons_only: true,
        name: desk_model::chart::DataSetName::Above,
        shown: 2,
    });
    let before = chart_document(chart);
    let after = read_odt(&write_odt(&before).unwrap()).unwrap();
    assert_eq!(chart_of(&after), chart_of(&before));
    // Other programs draw a static chart with every data set.
    let (odf_chart, chart) = as_others_read(&before);
    assert_eq!(odf_chart.class, "bar");
    assert_eq!(chart.interactive, None);
    assert_eq!(chart.category_count(), 4);
}

#[test]
fn w139_a_table_from_right_to_left_survives_odt_and_word() {
    let document = document_with(|t| {
        t.options.right_to_left = true;
        t.cell_mut(0, 1).style.h_align = desk_table::HAlign::Left;
    });
    // Other programs read the direction from the style of the table.
    let mut plain = odf::read_odt(&write_odt(&document).unwrap()).unwrap();
    for o in objects(&mut plain) {
        if let odf::DrawKind::Table(t) = &mut o.kind {
            t.desk = None;
        }
    }
    let after = read_odt(&odf::write_odt(&plain).unwrap()).unwrap();
    assert!(table_of(&after).options.right_to_left);
    // Word has it as bidiVisual.
    let bytes = desk_filters::write_docx(&document, &desk_filters::DocxExtras::default()).unwrap();
    let mut body = String::new();
    std::io::Read::read_to_string(
        &mut zip::ZipArchive::new(std::io::Cursor::new(&bytes))
            .unwrap()
            .by_name("word/document.xml")
            .unwrap(),
        &mut body,
    )
    .unwrap();
    assert!(body.contains("<w:tblPr><w:bidiVisual/>"), "{body}");
    // Its cells read from right to left too, so that their text starts on
    // the right, as Word showed on the Mac; a cell on the left of Desk is
    // at the end of Word's paragraph from right to left (step 12).
    let cells = &body[body.find("<w:tbl>").unwrap()..];
    assert!(!cells.contains(r#""Normal"/><w:spacing"#), "{cells}");
    assert!(cells.contains(r#""Normal"/><w:bidi/>"#), "{cells}");
    // The first two cells: text by itself, and text on the left.
    for (cell, side) in cells.split("<w:tc>").skip(1).zip(["left", "right"]) {
        assert!(
            cell.contains(&format!(r#"<w:jc w:val="{side}"/>"#)),
            "{cell}"
        );
    }
    let after = desk_filters::read_docx(&bytes).unwrap();
    assert!(table_of(&after).options.right_to_left);
}

/// B-122, T061 (AC-15): rows that keep their height keep it in other
/// programs and in Word, and come back so.
#[test]
fn b122_ac15_rows_that_keep_their_height_come_back() {
    for fixed in [true, false] {
        let document = document_with(|t| {
            t.options.fixed_rows = fixed;
            t.set_height(1, 40_000);
        });
        let mut plain = odf::read_odt(&write_odt(&document).unwrap()).unwrap();
        for o in objects(&mut plain) {
            if let odf::DrawKind::Table(t) = &mut o.kind {
                t.desk = None;
            }
        }
        let odt = read_odt(&odf::write_odt(&plain).unwrap()).unwrap();
        let bytes =
            desk_filters::write_docx(&document, &desk_filters::DocxExtras::default()).unwrap();
        let word = desk_filters::read_docx(&bytes).unwrap();
        for (program, after) in [("ODF", odt), ("Word", word)] {
            let table = table_of(&after);
            assert_eq!(table.options.fixed_rows, fixed, "{program}");
            assert!(table.height(1).abs_diff(40_000) < 60, "{program}");
        }
    }
}

/// B-317, T140, NS-0427: the room between the borders of a cell and its text
/// in the files of Desk, of other programs and of Word, and in a book.
#[test]
fn b317_t140_the_inside_margin_of_a_cell_comes_back() {
    let document = document_with(|t| t.cell_mut(1, 0).style.inset = Some(9_000));
    let insets = |document: &Document| {
        let table = table_of(document);
        [(1, 0), (0, 0)].map(|(row, col)| table.cell(row, col).style.inset)
    };
    let bytes = write_odt(&document).unwrap();
    assert_eq!(insets(&read_odt(&bytes).unwrap()), [Some(9_000), None]);
    let mut plain = odf::read_odt(&bytes).unwrap();
    for o in objects(&mut plain) {
        if let odf::DrawKind::Table(t) = &mut o.kind {
            t.desk = None;
        }
    }
    let after = read_odt(&odf::write_odt(&plain).unwrap()).unwrap();
    assert_eq!(insets(&after), [Some(9_000), None]);
    let word = desk_filters::write_docx(&document, &desk_filters::DocxExtras::default()).unwrap();
    let after = desk_filters::read_docx(&word).unwrap();
    assert_eq!(insets(&after), [Some(9_000), None]);
    let options = desk_filters::EpubOptions::default();
    let extras = desk_filters::EpubExtras::default();
    let book = desk_filters::write_epub(&document, &options, &extras).unwrap();
    let mut chapter = String::new();
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(&book)).unwrap();
    let mut part = zip.by_name("OEBPS/text/chapter1.xhtml").unwrap();
    std::io::Read::read_to_string(&mut part, &mut chapter).unwrap();
    assert_eq!(chapter.matches("padding:9").count(), 1, "{chapter}");
}

/// T093 (B-169 AC-18): the link of a cell in the files of Desk, of other
/// programs and of Word, and in a book.
#[test]
fn t093_the_link_of_a_cell_comes_back() {
    let link = "https://a.org/?a=1&b=2";
    let document = document_with(|t| {
        t.cell_mut(1, 0).link = Some(link.into());
        t.cell_mut(1, 0).style.text.change_letters(|letters| {
            letters.weight = Some(desk_model::FontWeight::BOLD);
        });
        t.cell_mut(2, 0).link = Some("#Notes".into());
    });
    let linked = |document: &Document| {
        let table = table_of(document);
        let cells = table.linked_cells();
        let to = |&(row, col): &(u32, u32)| table.cell(row, col).link.clone().unwrap();
        (cells.clone(), cells.iter().map(to).collect::<Vec<_>>())
    };
    let before = linked(&document);
    assert_eq!(before.0, [(1, 0), (2, 0)]);
    let bytes = write_odt(&document).unwrap();
    assert_eq!(linked(&read_odt(&bytes).unwrap()), before);
    // As another program keeps it: without what only Desk reads.
    let mut plain = odf::read_odt(&bytes).unwrap();
    for o in objects(&mut plain) {
        if let odf::DrawKind::Table(t) = &mut o.kind {
            t.desk = None;
        }
    }
    let after = read_odt(&odf::write_odt(&plain).unwrap()).unwrap();
    assert_eq!(linked(&after), before);
    let word = desk_filters::write_docx(&document, &desk_filters::DocxExtras::default()).unwrap();
    let after = desk_filters::read_docx(&word).unwrap();
    assert_eq!(linked(&after).0, before.0);
    assert_eq!(&*linked(&after).1[0], link);
    // The look of the cell comes from its text, inside the link.
    assert_eq!(
        table_of(&after).cell(1, 0).style.text.letters().weight,
        Some(desk_model::FontWeight::BOLD)
    );
    let options = desk_filters::EpubOptions::default();
    let extras = desk_filters::EpubExtras::default();
    let book = desk_filters::write_epub(&document, &options, &extras).unwrap();
    let mut chapter = String::new();
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(&book)).unwrap();
    let name = zip
        .file_names()
        .map(|n| n.unwrap().into_owned())
        .find(|n| n.ends_with("chapter1.xhtml"))
        .unwrap();
    std::io::Read::read_to_string(&mut zip.by_name(&name).unwrap(), &mut chapter).unwrap();
    assert!(
        chapter.contains(r#"<a href="https://a.org/?a=1&amp;b=2">Norte</a>"#),
        "{chapter}"
    );
}

/// TAB-22 (B-122-look-of-tables AC-23, NCEL-07, KTAB-06): the fills of cells
/// stay in a file, and another program finds the picture and the first color.
#[test]
fn b122_ac23_the_fills_of_cells_come_back() {
    use desk_model::{Fill, Gradient, GradientStop, ImageFill, Picture};
    let (red, white) = (Rgba::rgb(255, 0, 0), Rgba::WHITE);
    let side = |side: f64| {
        let svg = format!(
            "<svg xmlns='http://www.w3.org/2000/svg' width='{side}' height='{side}'>\
             <circle cx='5' cy='5' r='5' fill='#00aa00'/></svg>"
        );
        Picture::from_svg(svg.into_bytes(), side, side).unwrap()
    };
    let image = |picture, mode, tint| Fill::Image {
        picture,
        mode,
        tint,
    };
    let fills = [
        Fill::Gradient {
            from: red,
            to: white,
            angle: 9000,
        },
        Fill::Advanced(Gradient {
            stops: vec![GradientStop::new(500, white), GradientStop::new(0, red)],
            angle: 0,
            center: Some((500, 500)),
        }),
        image(side(20.0), ImageFill::Tile(50), None),
        image(
            side(20.0),
            ImageFill::ScaleToFit,
            Some(Rgba { a: 100, ..red }),
        ),
        image(side(30.0), ImageFill::OriginalSize, None),
        Fill::NOTHING,
    ];
    let places = [(1, 0), (1, 1), (1, 2), (2, 0), (2, 1), (2, 2)];
    let before = document_with(|table| {
        for (&(row, col), fill) in places.iter().zip(&fills) {
            table.cell_mut(row, col).style.fill = Some(fill.clone());
        }
    });
    let bytes = write_odt(&before).unwrap();
    if let Some(dir) = std::env::var_os("DESK_ODF_OUT") {
        std::fs::write(std::path::Path::new(&dir).join("cell-fills.odt"), &bytes).unwrap();
    }
    let after = read_odt(&bytes).unwrap();
    for (&(row, col), fill) in places.iter().zip(&fills) {
        let read = table_of(&after).cell(row, col).style.fill.clone();
        assert_eq!(read.as_ref(), Some(fill), "{row} {col}");
    }
    // The same without what Desk keeps of the table.
    let mut source = odf::read_odt(&bytes).unwrap();
    for object in objects(&mut source) {
        if let odf::DrawKind::Table(table) = &mut object.kind {
            table.desk = None;
        }
    }
    let plain = desk_filters::odt::import(&source).unwrap();
    let table = table_of(&plain);
    let read = |row, col| table.cell_fill(row, col);
    assert_eq!(read(1, 0), Some(Fill::Color(red)));
    assert_eq!(read(1, 1), Some(Fill::Color(red)));
    let tiled = image(side(20.0), ImageFill::Tile(100), None);
    assert_eq!(read(1, 2), Some(tiled));
    let stretched = image(side(20.0), ImageFill::Stretch, None);
    assert_eq!(read(2, 0), Some(stretched));
    assert_eq!(read(2, 1).as_ref(), Some(&fills[4]));
    assert_eq!(read(2, 2), None);
}

/// T117 AC-12, T117 AC-9: the file keeps the cells of a chart, and other programs see
/// the values that they had, in their format.
#[test]
fn t117_a_file_keeps_the_cells_of_a_chart() {
    let mut editor = Editor::new(Document::new_spreadsheet("Sheet", "Table"));
    let sheet = editor.document().sheets().unwrap()[0].id;
    let mut table = desk_model::Table::new(3, 2);
    table.name = "Sales".into();
    for (r, c, text) in [
        (0, 1, "Tea"),
        (1, 0, "Jan"),
        (1, 1, "10"),
        (2, 0, "Feb"),
        (2, 1, "=B2*2"),
    ] {
        table.type_text(r, c, text, &desk_table::Locale::en_us());
    }
    table.cell_mut(1, 1).format = Format::Percent {
        decimals: Some(1),
        thousands: false,
        negative: Negative::Minus,
    };
    let add = |editor: &mut Editor, kind| {
        editor
            .edit("Insert", |edit| {
                let frame = Frame::from_pt(72.0, 72.0, 300.0, 200.0);
                let mut object = Object::new(edit.new_id(), kind, frame);
                object.anchor = Anchor::Sheet(sheet);
                let id = object.id;
                edit.add_object(object)?;
                Ok(id)
            })
            .unwrap()
    };
    let id = add(&mut editor, ObjectKind::Table(Arc::new(table)));
    let areas = [(id, Area::between((1, 1), (2, 1)))];
    let document = editor.document();
    let cells = document.chart_cells(sheet, &areas, None).unwrap();
    let chart = document.chart_with_cells(sheet, Chart::new(ChartKind::Column), cells.clone());
    add(&mut editor, ObjectKind::Chart(Arc::new(chart)));

    // The cells change after the chart was made.
    let mut object = editor.document().objects().get(id).unwrap().clone();
    if let ObjectKind::Table(table) = &mut object.kind {
        Arc::make_mut(table).type_text(1, 1, "0.4", &desk_table::Locale::en_us());
    }
    editor
        .edit("Typing", |edit| edit.replace_object(object))
        .unwrap();

    let bytes = desk_filters::write_ods_with_thumbnail(editor.document(), None).unwrap();
    let written = &odf::read_ods_document(&bytes).unwrap().charts[0].1;
    assert_eq!(written.categories, ["Jan", "Feb"]);
    assert_eq!(written.series[0].name, "Tea");
    assert_eq!(written.series[0].values, [Some(0.4), Some(0.8)]);

    let read = desk_filters::read_ods(&bytes, "Sheet", "Table").unwrap();
    let charts: Vec<_> = (read.objects().iter())
        .filter_map(|object| match &object.kind {
            ObjectKind::Chart(chart) => Some(chart),
            _ => None,
        })
        .collect();
    assert_eq!(charts.len(), 1);
    assert_eq!(charts[0].cells, Some(cells));
    assert!(matches!(
        charts[0].data.formats[0],
        Some(Format::Percent { .. })
    ));
}

/// A spreadsheet with a table on each of its two sheets, the second table of the
/// first sheet below the other, and charts of their cells: one of columns, one of
/// rows, a pie, a scatter chart, a bubble chart and a line chart of the other
/// sheet.
fn sheets_with_charts() -> Document {
    let mut document = Document::new_spreadsheet("Sales", "Table");
    let first = document.sheets().unwrap()[0].id;
    document
        .transact("Sheet", |edit| {
            edit.add_sheet(Some(first), "It's: two", "Table")
        })
        .unwrap();
    let mut editor = Editor::new(document);
    let sheets: Vec<_> = editor
        .document()
        .sheets()
        .unwrap()
        .iter()
        .map(|s| s.id)
        .collect();
    let add = |editor: &mut Editor, sheet, kind| {
        editor
            .edit("Insert", |edit| {
                let frame = Frame::from_pt(400.0, 20.0, 260.0, 180.0);
                let mut object = Object::new(edit.new_id(), kind, frame);
                object.anchor = Anchor::Sheet(sheet);
                let id = object.id;
                edit.add_object(object)?;
                Ok(id)
            })
            .unwrap()
    };
    let rows = [
        ["", "North", "South", "East"],
        ["Jan", "10", "20", "5"],
        ["Feb", "12", "18", "9"],
        ["Mar", "15", "22", "7"],
    ];
    let table = |name: &str| {
        let mut table = desk_model::Table::new(4, 4);
        table.name = name.into();
        table.set_header_rows(1).unwrap();
        table.set_header_cols(1).unwrap();
        for (r, row) in (0..).zip(rows) {
            for (c, text) in (0..).zip(row) {
                table.type_text(r, c, text, &desk_table::Locale::en_us());
            }
        }
        ObjectKind::Table(Arc::new(table))
    };
    let own: Vec<_> = (editor.document().objects().iter()).map(|o| o.id).collect();
    editor
        .edit("Delete", |edit| {
            own.iter().try_for_each(|id| edit.remove_object(*id))
        })
        .unwrap();
    add(&mut editor, sheets[0], table("First"));
    let below = add(&mut editor, sheets[0], table("Second"));
    let other = add(&mut editor, sheets[1], table("Third"));
    let body = Area::between((1, 1), (3, 3));
    for (kind, table, by_rows) in [
        (ChartKind::Column, below, false),
        (ChartKind::StackedBar, below, true),
        (ChartKind::Pie, below, false),
        (ChartKind::Scatter, below, false),
        (ChartKind::Bubble, below, false),
        (ChartKind::Line, other, false),
    ] {
        let area = match kind {
            ChartKind::Pie => Area::between((1, 1), (1, 3)),
            ChartKind::Scatter => Area::between((1, 1), (3, 2)),
            _ => body,
        };
        let document = editor.document();
        let cells = document
            .chart_cells(sheets[0], &[(table, area)], Some(by_rows))
            .unwrap();
        let chart = document.chart_with_cells(sheets[0], Chart::new(kind), cells);
        add(&mut editor, sheets[0], ObjectKind::Chart(Arc::new(chart)));
    }
    editor.document().clone()
}

/// The charts of a document, with what they show.
fn charts_shown(document: &Document) -> Vec<Chart> {
    let charts = document
        .objects()
        .iter()
        .filter_map(|object| match &object.kind {
            ObjectKind::Chart(chart) => Some((object.id, chart)),
            _ => None,
        });
    let locale = document.locale();
    let shown = |(id, chart)| {
        document
            .chart_shown(id, chart, desk_table::now(), &locale)
            .into_owned()
    };
    charts
        .map(|(id, chart): (_, &Arc<Chart>)| shown((id, chart)))
        .collect()
}

/// A spreadsheet that another program saved.
fn opened(source: &odf::TextDocument) -> Document {
    let bytes = odf::write_ods_with_thumbnail(source, None).unwrap();
    desk_filters::read_ods(&bytes, "Sheet", "Table").unwrap()
}

/// B-357, T117 AC-12: the chart object names the cells of the sheets, where the
/// grid of each has them, and a file with nothing of Desk gives them back.
#[test]
fn b_357_the_cells_of_a_chart_are_in_its_object() {
    let document = sheets_with_charts();
    let bytes = desk_filters::write_ods_with_thumbnail(&document, None).unwrap();
    if let Some(dir) = std::env::var_os("DESK_ODF_OUT") {
        std::fs::write(std::path::Path::new(&dir).join("chart-cells.ods"), &bytes).unwrap();
    }
    let source = odf::read_ods_document(&bytes).unwrap();
    let range = |sheet: &str, start, end| {
        vec![odf::CellRange {
            sheet: sheet.into(),
            start,
            end,
        }]
    };
    // The second table starts at the row 6 of the sheet, below an empty one.
    let here = |start, end| range("Sales 1", start, end);
    let chart = |at: usize| &source.charts[at].1;
    assert_eq!(chart(0).category_cells, here((6, 0), (8, 0)));
    assert_eq!(chart(0).series[1].cells.name, here((5, 2), (5, 2)));
    assert_eq!(chart(0).series[1].cells.values, here((6, 2), (8, 2)));
    assert_eq!(chart(1).category_cells, here((5, 1), (5, 3)));
    assert_eq!(chart(1).series[2].cells.values, here((8, 1), (8, 3)));
    // The slices of a pie are the values of one series.
    assert_eq!(chart(2).category_cells, here((5, 1), (5, 3)));
    assert_eq!(chart(2).series[0].cells.values, here((6, 1), (6, 3)));
    assert_eq!(chart(2).series[0].cells.name, here((6, 0), (6, 0)));
    let points = &chart(3).series[0].cells;
    assert_eq!(points.x_values, here((6, 1), (8, 1)));
    assert_eq!(points.values, here((6, 2), (8, 2)));
    let bubbles = &chart(4).series[0].cells;
    assert_eq!(bubbles.sizes, here((6, 3), (8, 3)));
    assert_eq!(
        chart(5).series[0].cells.values,
        range("It's: two 1", (1, 1), (3, 1))
    );

    // Another program keeps the tables as cells of the sheets, and the charts
    // without what Desk wrote of them.
    let mut plain = source.clone();
    plain.named_ranges.clear();
    for object in plain
        .sheets
        .iter_mut()
        .flatten()
        .flat_map(|sheet| &mut sheet.shapes)
    {
        if let odf::DrawKind::Object { desk, .. } = &mut object.kind {
            *desk = None;
        }
    }
    let read = opened(&plain);
    let (was, now) = (charts_shown(&document), charts_shown(&read));
    assert_eq!(now.len(), 6);
    let cells = now[0].cells.as_ref().unwrap();
    assert_eq!(cells.categories, ["Table 1::A7:A9"]);
    assert_eq!(cells.series[1].name.as_deref(), Some("Table 1::C6"));
    assert_eq!(cells.series[1].values, ["Table 1::C7:C9"]);
    let other = &now[5].cells.as_ref().unwrap().series[0];
    assert_eq!(other.values, ["'It''s: two 1'::Table 1::B2:B4"]);
    for (was, now) in was.iter().zip(&now) {
        assert_eq!(was.kind, now.kind);
        assert_eq!(was.data.values, now.data.values, "{:?}", was.kind);
        if !was.kind.has_x_values() {
            assert_eq!(was.data.cols, now.data.cols);
            assert_eq!(was.data.rows, now.data.rows);
        }
    }

    // The charts follow the cells.
    let table = read
        .objects()
        .iter()
        .find(|o| matches!(o.kind, ObjectKind::Table(_)));
    let mut table = table.unwrap().clone();
    if let ObjectKind::Table(own) = &mut table.kind {
        Arc::make_mut(own).type_text(6, 1, "99", &desk_table::Locale::en_us());
    }
    let mut editor = Editor::new(read);
    editor
        .edit("Typing", |edit| edit.replace_object(table))
        .unwrap();
    let after = charts_shown(editor.document());
    assert!(
        after[..3]
            .iter()
            .all(|chart| chart.value(0, 0) == Some(99.0))
    );

    // A chart of cells past those that the table has shows the ones it has, and
    // one of a sheet that is not there keeps its data.
    let mut past = plain.clone();
    for (_, chart) in &mut past.charts {
        for series in &mut chart.series {
            for range in &mut series.cells.values {
                range.end.0 += 1000;
            }
        }
    }
    let read = opened(&past);
    let cells = charts_shown(&read)[0].cells.clone().unwrap();
    assert_eq!(cells.series[0].values, ["Table 1::B7:B9"]);
    for (_, chart) in &mut past.charts {
        for series in &mut chart.series {
            for range in &mut series.cells.values {
                range.sheet = "Gone".into();
            }
        }
    }
    let read = opened(&past);
    let kept = charts_shown(&read);
    assert_eq!(kept[0].data.values, was[0].data.values);
    assert_eq!(kept[0].cells, None);
}

/// B-357, T117 AC-12: a chart whose cells are not all in the sheets has its data
/// alone, and so has one with an amount for each error bar, which LibreOffice
/// loses beside the cells of a sheet.
#[test]
fn b_357_a_chart_of_cells_that_are_gone_has_its_data() {
    let document = sheets_with_charts();
    let mut editor = Editor::new(document);
    let tables = |document: &Document| -> Vec<_> {
        let tables = document
            .objects()
            .iter()
            .filter(|o| matches!(o.kind, ObjectKind::Table(_)));
        tables.map(|o| o.id).collect()
    };
    let third = tables(editor.document())[2];
    editor
        .edit("Delete", |edit| edit.remove_object(third))
        .unwrap();
    let is_chart = |o: &&Object| matches!(o.kind, ObjectKind::Chart(_));
    let bars = editor.document().objects().iter().find(is_chart);
    let mut bars = bars.unwrap().clone();
    let amounts = [1, 2, 3].map(|n| (Num(f64::from(n)), Num(4.0)));
    if let ObjectKind::Chart(chart) = &mut bars.kind {
        Arc::make_mut(chart).styles_mut()[0].errors =
            Some(ErrorBars::new(ErrorAmount::Custom(amounts.into())));
    }
    editor
        .edit("Error Bars", |edit| edit.replace_object(bars))
        .unwrap();
    let bytes = desk_filters::write_ods_with_thumbnail(editor.document(), None).unwrap();
    let source = odf::read_ods_document(&bytes).unwrap();
    assert!(!source.charts[1].1.series[0].cells.values.is_empty());
    for at in [0, 5] {
        let own = &source.charts[at].1;
        assert!(own.category_cells.is_empty());
        for series in &own.series {
            assert_eq!(series.cells, odf::SeriesCells::default());
            assert_eq!(series.values.len(), 3);
        }
    }
}

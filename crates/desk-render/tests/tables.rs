// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Tables and charts on the pages, drawn and written as PDF.

use std::process::Command;
use std::sync::Arc;

use desk_model::table::{Area, Border, BorderSet, Format, Locale, Negative, Rgba};
use desk_model::{
    Anchor, Chart, Document, Editor, Frame, Metadata, Object, ObjectKind, PageSetup, Table, Wrap,
};
use desk_render::{DisplayList, Painter, cairo};
use desk_text::TextSystem;

fn text_of(pdf: &[u8]) -> String {
    let dir = std::env::temp_dir().join(format!("desk-render-tables-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("out.pdf");
    std::fs::write(&path, pdf).unwrap();
    let output = Command::new("pdftotext")
        .arg(&path)
        .arg("-")
        .output()
        .expect("pdftotext is needed for this test (poppler-utils)");
    String::from_utf8(output.stdout).unwrap()
}

fn document() -> Editor {
    let pt = Locale::pt_br();
    let mut table = Table::new(4, 3);
    table.type_text(0, 1, "2008", &pt);
    table.type_text(0, 2, "2009", &pt);
    table.type_text(1, 0, "Norte", &pt);
    table.type_text(2, 0, "Sul", &pt);
    table.type_text(3, 0, "Total", &pt);
    table.type_text(1, 1, "1234,5", &pt);
    table.type_text(2, 1, "-20", &pt);
    table.type_text(1, 2, "R$ 10,50", &pt);
    table.type_text(2, 2, "3%", &pt);
    table.type_text(3, 1, "=SUM(B2:B3)", &pt);
    table.set_footer_rows(1).unwrap();
    table.cell_mut(1, 1).format = Format::Number {
        decimals: Some(2),
        thousands: true,
        negative: Negative::Parentheses,
    };
    table.cell_mut(2, 1).format = table.cell(1, 1).format.clone();
    table.cell_mut(3, 1).format = table.cell(1, 1).format.clone();
    table.set_borders(
        Area::between((0, 0), (3, 2)),
        BorderSet::Outside,
        Some(Border::solid(2_000, Rgba::BLACK)),
    );
    table.style.alternating = Some(Rgba::rgb(0xee, 0xee, 0xee));
    let mut chart = Chart::new(desk_model::chart::ChartKind::Column);
    chart.title = Some("Vendas por região".into());
    let mut editor = Editor::new(Document::new_word_processing());
    editor
        .edit("Table and chart", |edit| {
            edit.set_page_setup(PageSetup::a4())?;
            let mut t = Object::new(
                edit.new_id(),
                ObjectKind::Table(Arc::new(table.clone())),
                Frame::from_pt(72.0, 72.0, 216.0, 80.0),
            );
            t.anchor = Anchor::Page(0);
            t.wrap = Wrap::Through;
            edit.add_object(t)?;
            let mut c = Object::new(
                edit.new_id(),
                ObjectKind::Chart(Arc::new(chart.clone())),
                Frame::from_pt(72.0, 200.0, 320.0, 220.0),
            );
            c.anchor = Anchor::Page(0);
            c.wrap = Wrap::Through;
            edit.add_object(c)
        })
        .unwrap();
    editor
}

#[test]
fn tab_01_tab_28_grf_01_tables_and_charts_are_drawn() {
    let editor = document();
    let mut system = TextSystem::new();
    let layout = desk_layout::paginate(editor.document(), &mut system);
    let page = &layout.pages[0];
    let table = page
        .objects
        .iter()
        .find_map(|o| o.table.clone())
        .expect("the table is laid out");
    assert_eq!(table.cols.len(), 4);
    assert!((table.width() - 216.0).abs() < 0.01);
    assert!(table.height() >= 80.0);
    assert!(page.objects.iter().any(|o| o.chart.is_some()));
    let pages = DisplayList::pages(&layout);
    let pdf = Painter::new()
        .unwrap()
        .pdf_bytes(&pages, &Metadata::default())
        .unwrap();
    let text = text_of(&pdf);
    if let Ok(dir) = std::env::var("DESK_SNAPSHOTS") {
        let png = Painter::new()
            .unwrap()
            .thumbnail_png(&pages[0], 1200)
            .unwrap();
        std::fs::write(
            std::path::Path::new(&dir).join("tables-and-charts.png"),
            png,
        )
        .unwrap();
    }
    // Numbers are written as the language of the document says.
    let locale = editor.document().locale();
    let shown = |v: f64| {
        Format::Number {
            decimals: Some(2),
            thousands: true,
            negative: Negative::Parentheses,
        }
        .show(&desk_model::table::Value::Number(v), &locale)
        .text
    };
    let (a, b, total) = (shown(1234.5), shown(-20.0), shown(1214.5));
    for expected in [
        "Norte",
        &a,
        &b,
        &total,
        "R$",
        "3%",
        "Vendas por região",
        "Region 1",
        "2010",
    ] {
        if !text.contains(expected) {
            eprintln!("TEXT<<{text}>>");
        }
        assert!(text.contains(expected), "{expected} missing");
    }
}

#[test]
fn grf_01_grf_20_every_kind_of_chart_draws_in_2d_and_3d() {
    use desk_model::chart::ChartKind;
    let mut editor = Editor::new(Document::new_word_processing());
    editor
        .edit("Charts", |edit| {
            edit.set_page_setup(PageSetup {
                width: desk_model::Length::from_points(900),
                height: desk_model::Length::from_points(1200),
                ..PageSetup::default()
            })?;
            for (i, kind) in ChartKind::ALL.iter().enumerate() {
                for three_d in [false, true] {
                    if three_d && !kind.has_3d() {
                        continue;
                    }
                    let mut chart = Chart::new(*kind);
                    chart.three_d = three_d;
                    chart.title = Some(format!("{kind:?}"));
                    chart.series[0].labels.show = true;
                    let x =
                        if three_d { 450.0 } else { 0.0 } + if i % 2 == 0 { 0.0 } else { 225.0 };
                    let y = (i / 2) as f64 * 165.0;
                    let mut c = Object::new(
                        edit.new_id(),
                        ObjectKind::Chart(Arc::new(chart)),
                        Frame::from_pt(x + 5.0, y + 5.0, 215.0, 155.0),
                    );
                    c.anchor = Anchor::Page(0);
                    c.wrap = Wrap::Through;
                    edit.add_object(c)?;
                }
            }
            Ok(())
        })
        .unwrap();
    let layout = desk_layout::paginate(editor.document(), &mut TextSystem::new());
    let pages = DisplayList::pages(&layout);
    let charts = layout.pages[0]
        .objects
        .iter()
        .filter(|o| o.chart.is_some())
        .count();
    // Each kind in 2D, and in 3D those that have it.
    let kinds = ChartKind::ALL.len() + ChartKind::ALL.iter().filter(|k| k.has_3d()).count();
    assert_eq!(charts, kinds);
    assert_eq!(kinds, 22);
    if let Ok(dir) = std::env::var("DESK_SNAPSHOTS") {
        let png = Painter::new()
            .unwrap()
            .thumbnail_png(&pages[0], 1800)
            .unwrap();
        std::fs::write(std::path::Path::new(&dir).join("charts.png"), png).unwrap();
    }
}

/// B-123 (B-123-drawing-of-charts AC-1, AC-3 and AC-4), T121, T124, T125 and
/// S132. The lines of a chart, with their ends and their shadows, on a page,
/// a sheet and a slide.
#[test]
fn b123_the_lines_of_a_chart_are_drawn_on_every_surface() {
    use desk_model::chart::{ChartKind, ChartLine, DEFAULT_SHADOW, ErrorAmount, ErrorBars};
    use desk_model::table::{LineStyle, Num};
    use desk_render::Item;
    let look = |color, style| ChartLine {
        line: Border {
            width: 1_500,
            color,
            style,
        },
        shadow: Some(DEFAULT_SHADOW),
    };
    let mut chart = Chart::new(ChartKind::Column);
    chart.value_axis.grid = look(Rgba::rgb(0xc0, 0x1c, 0x28), LineStyle::Dotted);
    chart.series[0].errors = Some(ErrorBars {
        line: look(Rgba::rgb(0x26, 0xa2, 0x69), LineStyle::Solid),
        ..ErrorBars::new(ErrorAmount::Fixed(Num(9.0)))
    });
    let grids = desk_model::chart::draw(
        &chart,
        300.0,
        200.0,
        &|t, s| t.len() as f32 * s,
        &desk_model::table::Locale::default(),
    );
    let grids = grids.marks.iter().filter(|mark| {
        matches!(
            mark,
            desk_model::chart::Mark::Shape {
                shadow: Some(_),
                ..
            }
        )
    });
    let grids = grids.count();
    for (name, document) in [
        ("page", Document::new_word_processing()),
        ("sheet", Document::new_spreadsheet("Sheet 1", "Table 1")),
        ("slide", Document::new_presentation()),
    ] {
        let on = document
            .sheets()
            .map_or(Anchor::Page(0), |sheets| Anchor::Sheet(sheets[0].id));
        let mut editor = Editor::new(document);
        editor
            .edit("Chart", |edit| {
                let mut object = Object::new(
                    edit.new_id(),
                    ObjectKind::Chart(Arc::new(chart.clone())),
                    Frame::from_pt(20.0, 20.0, 300.0, 200.0),
                );
                object.anchor = on;
                object.wrap = Wrap::Through;
                edit.add_object(object)
            })
            .unwrap();
        let layout = desk_layout::paginate(editor.document(), &mut TextSystem::new());
        let page = &DisplayList::pages(&layout)[0];
        let mut shadows = Vec::new();
        let mut groups = vec![&page.items];
        while let Some(items) = groups.pop() {
            for item in items {
                match item {
                    Item::Group { items, .. } | Item::Tagged { items, .. } => groups.push(items),
                    Item::CastShadow { items, offset, .. } => shadows.push((items.len(), *offset)),
                    _ => {}
                }
            }
        }
        assert_eq!(shadows.len(), grids, "{name}");
        // An error bar is a line and the bars at its two ends.
        let bars = shadows.iter().filter(|(pieces, _)| *pieces == 3).count();
        assert_eq!(bars, chart.category_count(), "{name}");
        let (_, (right, down)) = shadows[0];
        assert!((right - 2.0).abs() < 0.01 && (down - 2.0).abs() < 0.01);
        if let Ok(dir) = std::env::var("DESK_SNAPSHOTS") {
            let png = Painter::new().unwrap().thumbnail_png(page, 1200).unwrap();
            std::fs::write(
                std::path::Path::new(&dir).join(format!("lines-{name}.png")),
                png,
            )
            .unwrap();
        }
    }
}

/// Puts charts one under the other on a page, a sheet and a slide, and gives
/// each document to a check.
fn charts_on_every_surface(called: &str, charts: &[&Chart], check: impl Fn(&str, &Document)) {
    for (name, document) in [
        ("page", Document::new_word_processing()),
        ("sheet", Document::new_spreadsheet("Sheet 1", "Table 1")),
        ("slide", Document::new_presentation()),
    ] {
        let on = document
            .sheets()
            .map_or(Anchor::Page(0), |sheets| Anchor::Sheet(sheets[0].id));
        let mut editor = Editor::new(document);
        editor
            .edit("Chart", |edit| {
                for (i, chart) in charts.iter().enumerate() {
                    let kind = ObjectKind::Chart(Arc::new((*chart).clone()));
                    let top = 20.0 + 190.0 * i as f64;
                    let frame = Frame::from_pt(20.0, top, 340.0, 180.0);
                    let mut object = Object::new(edit.new_id(), kind, frame);
                    object.anchor = on;
                    object.wrap = Wrap::Through;
                    edit.add_object(object)?;
                }
                Ok(())
            })
            .unwrap();
        let layout = desk_layout::paginate(editor.document(), &mut TextSystem::new());
        let page = &DisplayList::pages(&layout)[0];
        if let Ok(dir) = std::env::var("DESK_SNAPSHOTS") {
            let png = Painter::new().unwrap().thumbnail_png(page, 1200).unwrap();
            let name = format!("{called}-{name}.png");
            std::fs::write(std::path::Path::new(&dir).join(name), png).unwrap();
        }
        check(name, editor.document());
    }
}

/// The texts of a chart as big as the ones of [`charts_on_every_surface`],
/// and whether each is bold.
fn texts_of(document: &Document, chart: &Chart) -> Vec<(String, bool)> {
    let locale = document.locale();
    let mut system = TextSystem::new();
    desk_layout::lay_out_chart(document, chart, 340.0, 180.0, &mut system, &locale)
        .drawing
        .marks
        .into_iter()
        .filter_map(|mark| match mark {
            desk_model::chart::Mark::Text { text, weight, .. } => Some((text, weight >= 700)),
            _ => None,
        })
        .collect()
}

/// B-123 AC-12, AC-13, AC-16 and AC-17 (T121, T122, T123): the formats of the
/// numbers, the sums of the stacks and the labels of the axes, on a page, a
/// sheet and a slide.
#[test]
fn b123_the_labels_of_a_chart_are_drawn_on_every_surface() {
    use desk_model::chart::{AxisSide, ChartKind, ChartPart, PointPlace, SummaryLabels};
    use desk_model::table::{Format, Negative};
    let money = Format::Number {
        decimals: Some(1),
        thousands: true,
        negative: Negative::Parentheses,
    };
    let mut stacks = Chart::new(ChartKind::StackedColumn);
    stacks.summary = Some(SummaryLabels::default());
    stacks.summary.as_mut().unwrap().number.format = Some(money.clone());
    stacks.change_text(ChartPart::Summary, |text| text.bold = true);
    stacks.value_axis.number.format = Some(money.clone());
    for style in &mut stacks.series {
        style.labels.show = true;
    }
    let mut columns = Chart::new(ChartKind::Column);
    columns.three_d = true;
    columns.value_axis.side = AxisSide::Right;
    columns.category_axis.series_names = true;
    let mut bubbles = Chart::new(ChartKind::Bubble);
    let y = bubbles.point_series()[0].y;
    while bubbles.series.len() <= y {
        let next = bubbles.style(bubbles.series.len());
        bubbles.series.push(next);
    }
    let labels = &mut bubbles.series[y].labels;
    (labels.show, labels.series_name) = (true, true);
    labels.place = Some(PointPlace::Right);
    let total: f64 = (0..stacks.series_count())
        .filter_map(|s| stacks.value(s, 0))
        .sum();
    let sum = (format!("{total:.1}"), true);
    charts_on_every_surface(
        "labels",
        &[&stacks, &columns, &bubbles],
        |name, document| {
            assert!(texts_of(document, &stacks).contains(&sum), "{name}");
        },
    );
}

/// C5-chart-panes AC-54 (T121): the text of a part has a font, a face, lines,
/// a background and a shadow of its own, on a page, a sheet and a slide.
#[test]
fn t121_the_text_of_a_part_is_drawn_with_its_own_look_on_every_surface() {
    use desk_model::chart::{ChartKind, ChartPart, DEFAULT_SHADOW};
    let mut plain = Chart::new(ChartKind::Column);
    plain.title = Some("Sales".into());
    type Look = fn(&mut desk_model::chart::ChartText);
    let looks: [Look; 6] = [
        |text| text.font = "DejaVu Serif".into(),
        |text| text.set_face(400),
        |text| text.underline = true,
        |text| text.strikethrough = true,
        |text| text.background = Some(desk_model::Fill::Color(Rgba::rgb(255, 255, 0))),
        |text| text.shadow = Some(DEFAULT_SHADOW),
    ];
    let mut charts = vec![plain.clone(), plain];
    charts.extend(looks.map(|look| {
        let mut chart = charts[0].clone();
        chart.change_text(ChartPart::Title, look);
        chart
    }));
    // What each surface draws of each chart.
    let drawn = std::cell::RefCell::new(Vec::new());
    for (i, chart) in charts.iter().enumerate() {
        charts_on_every_surface(&format!("text-{i}"), &[chart], |on, document| {
            let layout = desk_layout::paginate(document, &mut TextSystem::new());
            let page = &DisplayList::pages(&layout)[0];
            let png = Painter::new().unwrap().thumbnail_png(page, 800).unwrap();
            drawn.borrow_mut().push((on.to_owned(), i, png));
        });
    }
    let drawn = drawn.into_inner();
    for (on, i, png) in &drawn {
        for (_, j, other) in drawn.iter().filter(|(other, j, _)| other == on && j < i) {
            // The first two charts are the same one.
            assert_eq!(png == other, (*j, *i) == (0, 1), "{on}: looks {j} and {i}");
        }
    }
}

/// B-123 AC-21 to AC-23 (T116, T121, T129, T130, S134): a 2-axis chart, ribbons in
/// 3D and a legend in a frame of its own, on a page, a sheet and a slide.
#[test]
fn b123_two_axes_ribbons_and_a_placed_legend_are_drawn_on_every_surface() {
    use desk_model::chart::{ChartKind, DEFAULT_SHADOW, LegendLook, Lighting};
    let mut axes = Chart::new(ChartKind::TwoAxis);
    axes.corner_radius = 30;
    axes.legend_look = LegendLook {
        frame: Some([60, 30, 110, 24].map(desk_model::Length::from_points)),
        fill: Some(desk_model::Fill::Color(Rgba::rgb(0xf6, 0xf5, 0xf4))),
        stroke: Some(Border::solid(500, Rgba::BLACK)),
        shadow: Some(DEFAULT_SHADOW),
    };
    let mut ribbons = Chart::new(ChartKind::Line);
    ribbons.three_d = true;
    let mut bars = Chart::new(ChartKind::Column);
    bars.three_d = true;
    bars.scene.lighting = Lighting::Glossy;
    charts_on_every_surface("axes", &[&axes, &ribbons, &bars], |name, document| {
        let locale = document.locale();
        let mut system = TextSystem::new();
        let drawn = desk_layout::lay_out_chart(document, &axes, 340.0, 180.0, &mut system, &locale);
        let first = drawn.drawing.marks.iter().find_map(|mark| match mark {
            desk_model::chart::Mark::Text { text, x, y, .. } if text == axes.series_name(0) => {
                Some((*x, *y))
            }
            _ => None,
        });
        let (x, y) = first.unwrap();
        assert!(
            (60.0..170.0).contains(&x) && (30.0..54.0).contains(&y),
            "{name}"
        );
    });
}

/// B-123 AC-18 to AC-20 (T128, T130): the lines to the labels of a
/// pie, the title in the hole of a donut and the radar, on a page, a sheet
/// and a slide.
#[test]
fn b123_pies_donuts_and_radars_are_drawn_on_every_surface() {
    use desk_model::chart::{ChartKind, LeaderLines, RadarStyle};
    use desk_model::table::LineEnd;
    let round = |kind, angled| {
        let mut chart = Chart::new(kind);
        chart.pie.series_names = true;
        chart.pie.label_distance = 125;
        chart.pie.leader = Some(LeaderLines {
            angled,
            ends: (LineEnd::Circle, LineEnd::None),
            ..LeaderLines::default()
        });
        for style in &mut chart.series {
            style.labels.show = true;
        }
        chart
    };
    let pie = round(ChartKind::Pie, true);
    let mut donut = round(ChartKind::Donut, false);
    donut.title = Some("Year".into());
    donut.pie.title_in_middle = true;
    let mut radar = Chart::new(ChartKind::Radar);
    (radar.radar.style, radar.radar.extend) = (RadarStyle::Line, true);
    radar.series[0].curved = true;
    charts_on_every_surface("round", &[&pie, &donut, &radar], |name, document| {
        let names = texts_of(document, &pie);
        let first = pie.series_name(0).to_owned();
        assert!(names.contains(&(first, false)), "{name}");
        let title = ("Year".to_owned(), true);
        assert!(texts_of(document, &donut).contains(&title), "{name}");
    });
}

/// B-123 (B-123-drawing-of-charts AC-8 to AC-10), T126 and T131. The
/// background and the border of a chart, and the one shadow of its series.
#[test]
fn b123_the_background_and_the_one_shadow_of_a_chart_are_drawn() {
    use desk_model::Fill;
    use desk_model::chart::{ChartKind, DEFAULT_SHADOW, SeriesFill};
    use desk_render::Item;
    let blend = |from, to, angle| Fill::Gradient { from, to, angle };
    for kind in [ChartKind::Column, ChartKind::StackedArea, ChartKind::Pie] {
        let mut chart = Chart::new(kind);
        let (sky, white) = (Rgba::rgb(0x99, 0xc1, 0xf1), Rgba::WHITE);
        chart.background = Some(blend(white, sky, 9_000));
        chart.border = Some(Border::solid(1_000, Rgba::BLACK));
        chart.group_shadow = true;
        for style in &mut chart.series {
            style.shadow = true;
            style.shadow_look.offset = desk_model::Length::from_points(6);
        }
        let dark = Rgba::rgb(0x1a, 0x5f, 0xb4);
        chart.series[0].fill = SeriesFill::Fill(blend(sky, dark, 0));
        let mut editor = Editor::new(Document::new_word_processing());
        editor
            .edit("Chart", |edit| {
                let kind = ObjectKind::Chart(Arc::new(chart.clone()));
                let frame = Frame::from_pt(20.0, 20.0, 300.0, 200.0);
                let mut object = Object::new(edit.new_id(), kind, frame);
                object.anchor = Anchor::Page(0);
                object.wrap = Wrap::Through;
                edit.add_object(object)
            })
            .unwrap();
        let layout = desk_layout::paginate(editor.document(), &mut TextSystem::new());
        let page = &DisplayList::pages(&layout)[0];
        if let Ok(dir) = std::env::var("DESK_SNAPSHOTS") {
            let png = Painter::new().unwrap().thumbnail_png(page, 1200).unwrap();
            let name = format!("shadow-{kind:?}.png");
            std::fs::write(std::path::Path::new(&dir).join(name), png).unwrap();
        }
        // One shadow under every bar, area or slice.
        let mut shadows = Vec::new();
        let mut groups = vec![&page.items];
        while let Some(items) = groups.pop() {
            for item in items {
                match item {
                    Item::Group { items, .. } | Item::Tagged { items, .. } => groups.push(items),
                    Item::CastShadow { items, blur, .. } => shadows.push((items.len(), *blur)),
                    _ => {}
                }
            }
        }
        let shapes = match kind {
            ChartKind::Column => 8,
            _ => 2,
        };
        let blur = DEFAULT_SHADOW.blur.to_pt() as f32;
        assert_eq!(shadows, [(shapes, blur)], "{kind:?}");
    }
}

/// B-317 (B-317-text-of-cells AC-7), T093. A link over part of the text of
/// a cell is over its letters alone, and that of the cell over all of them.
#[test]
fn b317_ac7_a_cell_has_the_links_of_its_text() {
    use desk_model::{CELL_STYLE, CharAttrs, NodeId, ParaAttrs, Paragraph, RichText, Run};
    let link = CharAttrs {
        link: Some(Some("https://example.org/".into())),
        ..CharAttrs::default()
    };
    let runs = [
        Run::with_attrs("See ", None, CharAttrs::default()),
        Run::with_attrs("this", None, link),
    ];
    let attrs = ParaAttrs::default();
    let paragraph = Paragraph::from_runs(NodeId::new(1).unwrap(), CELL_STYLE, attrs, runs);
    let mut table = Table::new(2, 2);
    let text = RichText::from_paragraphs([paragraph.unwrap()]);
    table.set_content(1, 1, desk_model::table::Content::Text(text));
    let links = |table: &Table| {
        let layout = desk_layout::lay_out_table(
            &Document::new_word_processing(),
            table,
            &mut TextSystem::new(),
            &Locale::en_us(),
            0.0,
            &desk_text::FieldValues::default(),
        );
        let cell = (layout.cells.iter())
            .find(|cell| (cell.row, cell.col) == (1, 1))
            .unwrap();
        desk_render::cell_links(table, cell)
    };
    let word = links(&table);
    assert_eq!(word.len(), 1);
    assert_eq!(&*word[0].0, "https://example.org/");
    table.cell_mut(1, 1).link = Some("https://example.com/".into());
    let whole = links(&table);
    assert_eq!(&*whole[0].0, "https://example.com/");
    let ((word, _, right, _), (start, _, end, _)) = (word[0].1, whole[0].1);
    assert!(word > start + 10.0, "{word} {start}");
    assert!((right - end).abs() < 0.01);
}

/// T055 (AC-19): what a screen shows of a table is the same with the items
/// that are out of it left out.
#[test]
fn t055_ac19_a_part_of_a_table_on_a_screen_is_drawn_the_same() {
    let mut editor = document();
    let long = |edit: &mut desk_model::Edit| {
        let mut table = Table::new(400, 8);
        for (row, col) in (0..400).flat_map(|row| (0..8).map(move |col| (row, col))) {
            table.type_text(row, col, &format!("R{row}C{col}"), &Locale::en_us());
        }
        table.style.alternating = Some(Rgba::rgb(0xee, 0xee, 0xee));
        let frame = Frame::from_pt(72.0, 450.0, 400.0, 80.0);
        let id = edit.new_id();
        edit.add_object(Object::new(id, ObjectKind::Table(Arc::new(table)), frame))
    };
    editor.edit("Table", long).unwrap();
    let layout = desk_layout::paginate(editor.document(), &mut TextSystem::new());
    let pages = DisplayList::pages(&layout);
    // A window of 300 by 200 points, at several places.
    let mut painter = Painter::new().unwrap();
    let mut drawn = |screen: Option<f64>, (x, y): (f64, f64)| {
        let mut shown = cairo::ImageSurface::create(cairo::Format::ARgb32, 300, 200).unwrap();
        let cr = cairo::Context::new(&shown).unwrap();
        cr.translate(-x, -y);
        painter.set_screen(screen);
        painter.paint(&cr, &pages[0]).unwrap();
        drop(cr);
        shown.data().unwrap().to_vec()
    };
    let places = [
        (60.0, 60.0),
        (100.5, 150.0),
        (300.0, 440.0),
        (60.0, 455.3),
        (250.0, 640.0),
    ];
    for at in places {
        let whole = drawn(None, at);
        assert!(whole.iter().any(|byte| *byte != 0), "{at:?}");
        assert!(whole == drawn(Some(1.0), at), "{at:?}");
    }
}

/// T088, T089 (AC-19 of docs/specs/B-122-cell-formats.md): a checkbox and
/// the stars of a rating are drawn in place of the value.
#[test]
fn b122_ac19_t088_a_checkbox_and_stars_are_drawn() {
    let mut table = Table::new(1, 3);
    for (col, format, text) in [
        (0, Format::Checkbox, "true"),
        (1, Format::Checkbox, "false"),
        (2, Format::Rating, "2.5"),
    ] {
        table.cell_mut(0, col).format = format;
        table.type_text(0, col, text, &Locale::en_us());
    }
    let mut editor = Editor::new(Document::new_word_processing());
    editor
        .edit("Table", |edit| {
            let mut object = Object::new(
                edit.new_id(),
                ObjectKind::Table(Arc::new(table.clone())),
                Frame::from_pt(72.0, 72.0, 300.0, 40.0),
            );
            object.anchor = Anchor::Page(0);
            object.wrap = Wrap::Through;
            edit.add_object(object)
        })
        .unwrap();
    let layout = desk_layout::paginate(editor.document(), &mut TextSystem::new());
    let placed = &layout.pages[0].objects[0];
    let laid = placed.table.as_ref().unwrap();
    let scale = 4.0;
    let (width, height) = (1600, 480);
    let mut surface = cairo::ImageSurface::create(cairo::Format::ARgb32, width, height).unwrap();
    {
        let cr = cairo::Context::new(&surface).unwrap();
        cr.set_source_rgb(1.0, 1.0, 1.0);
        cr.paint().unwrap();
        cr.scale(scale, scale);
        let pages = DisplayList::pages(&layout);
        Painter::new().unwrap().paint(&cr, &pages[0]).unwrap();
    }
    let stride = surface.stride() as usize;
    let data = surface.data().unwrap();
    // How many of the points in a part of the mark of a cell are of a color.
    let share = |cell: usize, (from, to): (f32, f32), of: fn(u8, u8, u8) -> bool| {
        let cell = &laid.cells[cell];
        let (x, y, w, h) = cell.mark.unwrap().rect;
        let left = placed.x + cell.rect.0 + x;
        let top = placed.y + cell.rect.1 + y;
        let at = |n: f32| (n * scale as f32) as usize;
        let (mut all, mut found) = (0, 0);
        for row in at(top)..at(top + h) {
            for col in at(left + w * from)..at(left + w * to) {
                let i = row * stride + col * 4;
                all += 1;
                found += i32::from(of(data[i + 2], data[i + 1], data[i]));
            }
        }
        f64::from(found) / f64::from(all)
    };
    let blue = |r, _, b| r < 100 && b > 180;
    let white = |r, g, b| (r, g, b) == (255, 255, 255);
    let black = |r, g, b| r < 60 && g < 60 && b < 60;
    // A white check on blue, and an empty box.
    assert!(share(0, (0.0, 1.0), blue) > 0.6);
    assert!(share(0, (0.3, 0.7), white) > 0.05);
    assert_eq!(share(1, (0.0, 1.0), blue), 0.0);
    assert!(share(1, (0.2, 0.8), white) > 0.7);
    // Two stars, the left half of the third, and dots.
    let stars: Vec<f64> = (0..10)
        .map(|half| half as f32 / 10.0)
        .map(|from| share(2, (from, from + 0.1), black))
        .collect();
    assert!(stars[..5].iter().all(|part| *part > 0.2), "{stars:?}");
    assert!(stars[5..].iter().all(|part| *part < 0.02), "{stars:?}");
}

/// TAB-22 (B-122-look-of-tables AC-22): a gradient goes across its cell, and a
/// picture larger than its cell stays inside it.
#[test]
fn b122_ac22_gradients_and_pictures_fill_cells() {
    use desk_model::{Fill, ImageFill, Picture};
    const SCALE: f64 = 2.0;
    let picture = {
        let surface = cairo::ImageSurface::create(cairo::Format::ARgb32, 300, 300).unwrap();
        let cr = cairo::Context::new(&surface).unwrap();
        cr.set_source_rgb(0.0, 1.0, 0.0);
        cr.paint().unwrap();
        let mut png = Vec::new();
        surface.write_to_png(&mut png).unwrap();
        Picture::from_png(png).unwrap()
    };
    let mut table = Table::new(3, 3);
    table.set_borders(Area::between((0, 0), (2, 2)), BorderSet::All, None);
    table.style.header_row_fill = None;
    table.style.header_column_fill = None;
    table.set_cell_fill(
        1,
        0,
        Some(Fill::Gradient {
            from: Rgba::rgb(255, 0, 0),
            to: Rgba::rgb(0, 0, 255),
            angle: 0,
        }),
    );
    table.set_cell_fill(
        1,
        1,
        Some(Fill::Image {
            picture,
            mode: ImageFill::OriginalSize,
            tint: None,
        }),
    );
    let mut editor = Editor::new(Document::new_word_processing());
    editor
        .edit("Table", |edit| {
            edit.set_page_setup(PageSetup::a4())?;
            let kind = ObjectKind::Table(Arc::new(table));
            let frame = Frame::from_pt(72.0, 72.0, 300.0, 90.0);
            let mut object = Object::new(edit.new_id(), kind, frame);
            object.anchor = Anchor::Page(0);
            edit.add_object(object)
        })
        .unwrap();
    let mut system = TextSystem::new();
    let layout = desk_layout::paginate(editor.document(), &mut system);
    let laid = layout.pages[0].objects.iter().find_map(|o| o.table.clone());
    let laid = laid.unwrap();
    let page = &DisplayList::pages(&layout)[0];
    let size = (f64::from(page.height) * SCALE).round();
    let png = Painter::new()
        .unwrap()
        .thumbnail_png(page, size as u32)
        .unwrap();
    let mut surface = cairo::ImageSurface::create_from_png(&mut &png[..]).unwrap();
    let stride = surface.stride() as usize;
    let data = surface.data().unwrap();
    // The color at a share of the width of a cell, half down it.
    let color = |row: usize, col: usize, across: f32| {
        let (x0, x1) = (laid.col_x(col), laid.col_x(col + 1));
        let x = 72.0 + x0 + (x1 - x0) * across;
        let y = 72.0 + (laid.rows[row] + laid.rows[row + 1]) / 2.0;
        let at = |v: f32| (f64::from(v) * SCALE) as usize;
        let at = at(y) * stride + at(x) * 4;
        (data[at + 2], data[at + 1], data[at])
    };
    let (red, _, blue) = color(1, 0, 0.05);
    assert!(red > 230 && blue < 25);
    let (red, _, blue) = color(1, 0, 0.95);
    assert!(red < 25 && blue > 230);
    assert_eq!(color(1, 1, 0.1), (0, 255, 0));
    assert_eq!(color(1, 1, 0.9), (0, 255, 0));
    for (row, col) in [(0, 1), (2, 1), (1, 2)] {
        assert_eq!(color(row, col, 0.5), (255, 255, 255), "{row} {col}");
    }
}

// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: MPL-2.0
//! Hostile packages found by the security audit of phase SA: each must give
//! a result or an error, never take the process down.

use std::io::Write;
use std::time::{Duration, Instant};
use zip::write::SimpleFileOptions;

const REL: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";

fn package(parts: &[(&str, String)]) -> Vec<u8> {
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let options = SimpleFileOptions::default();
    for (name, text) in parts {
        zip.start_file(*name, options).unwrap();
        zip.write_all(text.as_bytes()).unwrap();
    }
    zip.finish().unwrap().into_inner()
}

fn rels(id: &str, kind: &str, target: &str) -> String {
    format!(
        r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="{id}" Type="{REL}/{kind}" Target="{target}"/></Relationships>"#
    )
}

const W: &str = r#"xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships""#;

/// Reads on a thread with the stack of an ordinary thread, so that a
/// recursion without end fails the test instead of passing by luck.
fn read(bytes: Vec<u8>) -> Result<desk_ooxml::WordDocument, String> {
    std::thread::Builder::new()
        .stack_size(8 << 20)
        .spawn(move || desk_ooxml::read_docx(&bytes).map_err(|e| e.to_string()))
        .unwrap()
        .join()
        .unwrap()
}

#[test]
fn s012_a_header_that_names_itself_is_read_once() {
    let bytes = package(&[
        (
            "_rels/.rels",
            rels("r1", "officeDocument", "word/document.xml"),
        ),
        (
            "word/document.xml",
            format!(
                r#"<w:document {W}><w:body><w:p/><w:sectPr><w:headerReference w:type="default" r:id="h"/></w:sectPr></w:body></w:document>"#
            ),
        ),
        (
            "word/_rels/document.xml.rels",
            rels("h", "header", "header1.xml"),
        ),
        (
            "word/header1.xml",
            format!(
                r#"<w:hdr {W}><w:p><w:pPr><w:sectPr><w:headerReference w:type="default" r:id="h"/></w:sectPr></w:pPr></w:p></w:hdr>"#
            ),
        ),
        (
            "word/_rels/header1.xml.rels",
            rels("h", "header", "header1.xml"),
        ),
    ]);
    let doc = read(bytes).expect("the document reads");
    assert_eq!(doc.headers.len(), 1);
}

#[test]
fn s012_two_footers_that_name_each_other_are_read_once_each() {
    let footer = |n: &str| {
        format!(
            r#"<w:ftr {W}><w:p><w:pPr><w:sectPr><w:footerReference w:type="default" r:id="f"/></w:sectPr></w:pPr><w:r><w:t>{n}</w:t></w:r></w:p></w:ftr>"#
        )
    };
    let bytes = package(&[
        (
            "_rels/.rels",
            rels("r1", "officeDocument", "word/document.xml"),
        ),
        (
            "word/document.xml",
            format!(
                r#"<w:document {W}><w:body><w:p/><w:sectPr><w:footerReference w:type="default" r:id="f"/></w:sectPr></w:body></w:document>"#
            ),
        ),
        (
            "word/_rels/document.xml.rels",
            rels("f", "footer", "footer1.xml"),
        ),
        ("word/footer1.xml", footer("one")),
        (
            "word/_rels/footer1.xml.rels",
            rels("f", "footer", "footer2.xml"),
        ),
        ("word/footer2.xml", footer("two")),
        (
            "word/_rels/footer2.xml.rels",
            rels("f", "footer", "footer1.xml"),
        ),
    ]);
    let doc = read(bytes).expect("the document reads");
    assert_eq!(doc.footers.len(), 2);
}

#[test]
fn s004_a_style_id_repeated_thousands_of_times_is_kept_once() {
    let mut styles = format!(r#"<w:styles {W}>"#);
    for _ in 0..20_000 {
        styles.push_str(r#"<w:style w:type="paragraph" w:styleId="a"/>"#);
    }
    styles.push_str(r#"<w:style w:type="paragraph" w:styleId="b"/></w:styles>"#);
    let bytes = package(&[
        (
            "_rels/.rels",
            rels("r1", "officeDocument", "word/document.xml"),
        ),
        (
            "word/document.xml",
            format!(r#"<w:document {W}><w:body><w:p/></w:body></w:document>"#),
        ),
        (
            "word/_rels/document.xml.rels",
            rels("s", "styles", "styles.xml"),
        ),
        ("word/styles.xml", styles),
    ]);
    let doc = read(bytes).expect("the document reads");
    let ids: Vec<&str> = doc.styles.iter().map(|s| s.id.as_str()).collect();
    assert_eq!(ids, ["a", "b"]);
}

/// S-029: a picture too large to read is unpacked once, not for each
/// drawing that shows it.
#[test]
fn s029_a_picture_too_large_is_read_once() {
    let shown = |times: usize| {
        let drawing = r#"<w:p><w:r><w:drawing><wp:inline><wp:extent cx="914400" cy="914400"/><a:graphic><a:graphicData uri="http://schemas.openxmlformats.org/drawingml/2006/picture"><pic:pic><pic:blipFill><a:blip r:embed="p"/></pic:blipFill></pic:pic></a:graphicData></a:graphic></wp:inline></w:drawing></w:r></w:p>"#;
        let bytes = package(&[
            (
                "_rels/.rels",
                rels("r1", "officeDocument", "word/document.xml"),
            ),
            (
                "word/document.xml",
                format!(
                    r#"<w:document {W} xmlns:wp="http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:pic="http://schemas.openxmlformats.org/drawingml/2006/picture"><w:body>{}</w:body></w:document>"#,
                    drawing.repeat(times)
                ),
            ),
            (
                "word/_rels/document.xml.rels",
                rels("p", "image", "media/p.png"),
            ),
            ("word/media/p.png", " ".repeat((64 << 20) + 1)),
        ]);
        let started = Instant::now();
        read(bytes).expect("the document reads");
        started.elapsed()
    };
    let once = shown(1);
    let often = shown(200);
    assert!(
        often < once * 5 + Duration::from_secs(1),
        "{often:?} against {once:?}"
    );
}

/// A Word document with this XML in the parts of so many charts.
fn with_charts(count: usize, chart: &str) -> Vec<u8> {
    let drawing = |n: usize| {
        format!(
            r#"<w:p><w:r><w:drawing><wp:inline xmlns:wp="http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing"><wp:extent cx="4000000" cy="3000000"/><a:graphic xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main"><a:graphicData uri="http://schemas.openxmlformats.org/drawingml/2006/chart"><c:chart xmlns:c="http://schemas.openxmlformats.org/drawingml/2006/chart" r:id="c{n}"/></a:graphicData></a:graphic></wp:inline></w:drawing></w:r></w:p>"#
        )
    };
    let drawings: String = (0..count).map(drawing).collect();
    let related =
        |n: usize| format!(r#"<Relationship Id="c{n}" Type="{REL}/chart" Target="chart{n}.xml"/>"#);
    let related: String = (0..count).map(related).collect();
    let chart = format!(
        r#"<c:chartSpace xmlns:c="http://schemas.openxmlformats.org/drawingml/2006/chart"><c:chart><c:plotArea>{chart}</c:plotArea></c:chart></c:chartSpace>"#
    );
    let names: Vec<_> = (0..count).map(|n| format!("word/chart{n}.xml")).collect();
    let mut parts = vec![
        (
            "_rels/.rels",
            rels("r1", "officeDocument", "word/document.xml"),
        ),
        (
            "word/document.xml",
            format!("<w:document {W}><w:body>{drawings}</w:body></w:document>"),
        ),
        (
            "word/_rels/document.xml.rels",
            format!(
                r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">{related}</Relationships>"#
            ),
        ),
    ];
    parts.extend(names.iter().map(|name| (name.as_str(), chart.clone())));
    package(&parts)
}

/// B-366: a point says its place, so a few bytes could ask for a list of any
/// length, in each series of each chart. All the charts share a limit.
#[test]
fn b_366_the_values_of_the_charts_have_a_limit() {
    let far = |at: u32| {
        format!(
            r#"<c:ser><c:val><c:numLit><c:pt idx="{at}"><c:v>1</c:v></c:pt></c:numLit></c:val></c:ser>"#
        )
    };
    let values = |document: &desk_ooxml::WordDocument| -> usize {
        let groups = document.charts.iter().flat_map(|chart| &chart.groups);
        let series = groups.flat_map(|group| &group.series);
        series.map(|series| series.values.len()).sum()
    };
    let limit = desk_ooxml::chart::MAX_VALUES;
    // A place that no chart has is that of no point.
    let read_one = read(with_charts(
        1,
        &format!("<c:lineChart>{}</c:lineChart>", far(u32::MAX)),
    ));
    assert_eq!(values(&read_one.unwrap()), 0);
    let line = format!("<c:lineChart>{}</c:lineChart>", far(999_999));
    let some = read(with_charts(50, &line)).unwrap();
    assert_eq!(values(&some), 4_000_000);
    assert_eq!(some.charts.len(), 4);
    let line = format!("<c:lineChart>{}</c:lineChart>", far(999_999).repeat(50));
    assert!(values(&read(with_charts(1, &line)).unwrap()) <= limit);
}

/// S-048: what a chart keeps besides its values takes of the same room, however
/// little of the file it is.
#[test]
fn s_048_the_looks_and_the_texts_of_the_charts_have_a_limit() {
    let chart = |inside: &str| format!("<c:lineChart>{inside}</c:lineChart>");
    let series = |document: &desk_ooxml::WordDocument| -> usize {
        let groups = document.charts.iter().flat_map(|chart| &chart.groups);
        groups.map(|group| group.series.len()).sum()
    };
    // The labels of a group give their code to each series.
    let labels = |code: &str| {
        let labels =
            format!(r#"<c:dLbls><c:numFmt formatCode="{code}"/><c:showVal val="1"/></c:dLbls>"#);
        read(with_charts(1, &chart(&(labels + &"<c:ser/>".repeat(1000))))).unwrap()
    };
    let codes = |document: &desk_ooxml::WordDocument| -> usize {
        let groups = document.charts.iter().flat_map(|chart| &chart.groups);
        let labels = groups
            .flat_map(|group| &group.series)
            .flat_map(|series| &series.labels);
        labels.flat_map(|labels| &labels.code).count()
    };
    assert_eq!(codes(&labels("0.00")), 1000);
    assert_eq!(codes(&labels(&"0".repeat(100_000))), 0);
    // Series and points with nothing in them, and one chart with too many.
    let many = read(with_charts(100, &chart(&"<c:ser/>".repeat(10_000)))).unwrap();
    assert!(
        (10_000..70_000).contains(&series(&many)),
        "{}",
        series(&many)
    );
    let points = r#"<c:dPt><c:idx val="1"/></c:dPt>"#.repeat(100_000);
    let many = read(with_charts(9, &chart(&format!("<c:ser>{points}</c:ser>")))).unwrap();
    assert!((1..3).contains(&many.charts.len()), "{}", many.charts.len());
    let title = format!(
        "<c:ser><c:tx><c:v>{}</c:v></c:tx></c:ser>",
        "a".repeat(20 << 20)
    );
    let many = read(with_charts(9, &chart(&title))).unwrap();
    assert_eq!(many.charts.len(), 3);
}

/// B-366: the parts of a chart that say nonsense are left out.
#[test]
fn b_366_a_chart_of_nonsense_is_read_without_harm() {
    for chart in [
        "",
        "<c:barChart/>",
        "<c:barChart><c:ser/></c:barChart>",
        r#"<c:doughnutChart><c:ser><c:explosion val="-5"/><c:dPt><c:idx val="x"/></c:dPt></c:ser><c:holeSize val="100000"/></c:doughnutChart>"#,
        r#"<c:bubbleChart><c:ser><c:xVal><c:numLit><c:pt idx="0"><c:v>NaN</c:v></c:pt></c:numLit></c:xVal><c:yVal><c:numLit><c:pt idx="-1"><c:v>inf</c:v></c:pt></c:numLit></c:yVal></c:ser><c:bubbleScale val="99999999999"/></c:bubbleChart>"#,
        r#"<c:barChart><c:ser><c:val><c:numLit><c:pt idx="0"><c:v>1e999</c:v></c:pt></c:numLit></c:val><c:trendline><c:trendlineType val="poly"/><c:order val="-7"/></c:trendline><c:errBars><c:errValType val="cust"/></c:errBars></c:ser><c:gapWidth val="-1"/><c:overlap val="1000"/></c:barChart><c:valAx><c:axId val="0"/><c:scaling><c:logBase val="0"/><c:max val="NaN"/></c:scaling><c:majorUnit val="0"/></c:valAx>"#,
    ] {
        let document = read(with_charts(1, chart)).unwrap();
        for series in document.charts.iter().flat_map(|c| &c.groups) {
            let values = series.series.iter().flat_map(|s| &s.values);
            assert!(values.flatten().all(|value| value.is_finite()), "{chart}");
        }
    }
}

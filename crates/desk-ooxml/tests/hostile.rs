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

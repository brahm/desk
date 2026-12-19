// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Files made to make Desk do far more work than their size, found by
//! the security audit of phase SA.

use std::io::Write;
use std::time::{Duration, Instant};

const NS: &str = r#"xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:style="urn:oasis:names:tc:opendocument:xmlns:style:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" xmlns:fo="urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0" office:version="1.3""#;

/// An ODF text document with `styles` in `office:styles` and `body` in
/// its text.
fn odt(styles: &str, body: &str) -> Vec<u8> {
    let styles = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?><office:document-styles {NS}><office:styles>{styles}</office:styles></office:document-styles>"#
    );
    let content = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?><office:document-content {NS}><office:body><office:text>{body}</office:text></office:body></office:document-content>"#
    );
    let mut bytes = Vec::new();
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(&mut bytes));
    let stored =
        zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    zip.start_file("mimetype", stored).unwrap();
    zip.write_all(b"application/vnd.oasis.opendocument.text")
        .unwrap();
    zip.start_file("styles.xml", stored).unwrap();
    zip.write_all(styles.as_bytes()).unwrap();
    zip.start_file("content.xml", stored).unwrap();
    zip.write_all(content.as_bytes()).unwrap();
    zip.finish().unwrap();
    bytes
}

/// How long reading `bytes` takes.
fn reading(bytes: &[u8]) -> (desk_model::Document, Duration) {
    let started = Instant::now();
    let document = desk_filters::read_odt(bytes).unwrap();
    (document, started.elapsed())
}

/// S-024: list styles that all share one name are named in one pass
/// each: 2,000 of them in 7 KB took 10 s to open.
#[test]
fn s024_list_styles_of_one_name_open_in_time() {
    let style = |i| {
        format!(
            r#"<text:list-style style:name="L{i}" style:display-name="L"><text:list-level-style-bullet text:level="1" text:bullet-char="*"/></text:list-style>"#
        )
    };
    let styles: String = (0..1500).map(style).collect();
    let (document, took) = reading(&odt(&styles, "<text:p>x</text:p>"));
    let lists = document
        .styles()
        .iter()
        .filter(|s| s.family() == desk_model::StyleFamily::List)
        .count();
    assert!(lists >= 1500, "{lists}");
    assert!(took < Duration::from_secs(5), "{took:?}");
}

/// S-019: styles that share one shown name take the next free number
/// each, without trying every number again.
#[test]
fn s019_styles_of_one_shown_name_open_in_time() {
    let style = |shown: &dyn Fn(usize) -> String| {
        (0..6000)
            .map(|i| {
                format!(
                    r#"<style:style style:name="S{i}" style:display-name="{}" style:family="paragraph"/>"#,
                    shown(i)
                )
            })
            .collect::<String>()
    };
    let (_, alike) = reading(&odt(&style(&|_| "X".into()), "<text:p>x</text:p>"));
    let (_, apart) = reading(&odt(&style(&|i| format!("Y{i}")), "<text:p>x</text:p>"));
    assert!(
        alike < apart * 2 + Duration::from_secs(1),
        "{alike:?} against {apart:?}"
    );
}

/// S-023 and S-020: a chain of thousands of parents, and a style that is
/// its own parent, do not make every paragraph walk the whole chain or
/// look its styles up one by one.
#[test]
fn s023_s020_long_chains_of_styles_open_in_time() {
    let n = 3000;
    let chain: String = (0..n)
        .map(|i| match i {
            0 => r#"<style:style style:name="S0" style:family="paragraph"/>"#.to_owned(),
            _ => format!(
                r#"<style:style style:name="S{i}" style:family="paragraph" style:parent-style-name="S{}"/>"#,
                i - 1
            ),
        })
        .collect();
    let looped: String = (0..n)
        .map(|i| {
            let parent = if i == n - 1 {
                format!(r#" style:parent-style-name="S{i}""#)
            } else {
                String::new()
            };
            format!(r#"<style:style style:name="S{i}" style:family="paragraph"{parent}/>"#)
        })
        .collect();
    let flat: String = (0..n)
        .map(|i| format!(r#"<style:style style:name="S{i}" style:family="paragraph"/>"#))
        .collect();
    let body = format!(r#"<text:p text:style-name="S{}">x</text:p>"#, n - 1).repeat(n);
    let (_, apart) = reading(&odt(&flat, &body));
    for styles in [chain, looped] {
        let (_, took) = reading(&odt(&styles, &body));
        assert!(
            took < apart * 2 + Duration::from_secs(1),
            "{took:?} against {apart:?}"
        );
    }
}

/// S-023: a style keeps at most 64 styles in its chain.
#[test]
fn s023_a_chain_of_styles_stops_at_its_depth() {
    let chain: String = (0..100)
        .map(|i| match i {
            0 => r#"<style:style style:name="S0" style:family="paragraph" style:display-name="S0"><style:text-properties fo:font-size="20pt"/></style:style>"#.to_owned(),
            _ => format!(
                r#"<style:style style:name="S{i}" style:family="paragraph" style:parent-style-name="S{}"/>"#,
                i - 1
            ),
        })
        .collect();
    let (document, _) = reading(&odt(&chain, r#"<text:p text:style-name="S99">x</text:p>"#));
    let styles = document.styles();
    let deepest = styles
        .by_name(desk_model::StyleFamily::Paragraph, "S99")
        .unwrap();
    let mut depth = 1;
    let mut parent = deepest.parent();
    while let Some(id) = parent {
        depth += 1;
        parent = styles.get(id).and_then(|s| s.parent());
    }
    assert!(depth <= 64, "{depth}");
}

/// S-018: bookmarks alike in their first 40 characters take the next
/// free number in Word each, without trying every number again.
#[test]
fn s018_bookmarks_alike_in_word_export_in_time() {
    let bookmarks = |prefix: &str| {
        let marks: String = (0..1500)
            .map(|i| {
                format!(
                    r#"<text:bookmark-start text:name="{prefix}{i}"/>x<text:bookmark-end text:name="{prefix}{i}"/>"#
                )
            })
            .collect();
        let (document, _) = reading(&odt("", &format!("<text:p>{marks}</text:p>")));
        let started = Instant::now();
        desk_filters::write_docx(&document, &desk_filters::DocxExtras::default()).unwrap();
        started.elapsed()
    };
    let alike = bookmarks(&"A".repeat(40));
    let apart = bookmarks("B");
    assert!(
        alike < apart * 2 + Duration::from_secs(1),
        "{alike:?} against {apart:?}"
    );
}

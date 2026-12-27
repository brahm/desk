// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! W172 and EXP-06: documents of Desk written as Word documents, with
//! their styles, lists, notes, comments, changes, fields, tables and
//! pictures.

use std::io::{Cursor, Read, Write};

use desk_filters::{DocxExtras, read_docx, read_odt, write_docx};
use desk_model::{
    BorderSides, BorderStyle, CharAttrs, Document, Fill, Frame, Gradient, GradientStop, ImageFill,
    Length, LineColor, Object, ObjectKind, ParaAttrs, ParaBorder, Picture, Position, Rgba, Run,
    TextOutline,
};

fn odt(content: &str) -> Vec<u8> {
    let mut bytes = Vec::new();
    {
        let mut zip = zip::ZipWriter::new(Cursor::new(&mut bytes));
        let stored = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Stored);
        zip.start_file("mimetype", stored).unwrap();
        zip.write_all(b"application/vnd.oasis.opendocument.text")
            .unwrap();
        zip.start_file("content.xml", stored).unwrap();
        zip.write_all(content.as_bytes()).unwrap();
        zip.finish().unwrap();
    }
    bytes
}

const HEAD: &str = r##"<?xml version="1.0" encoding="UTF-8"?>
<office:document-content xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:style="urn:oasis:names:tc:opendocument:xmlns:style:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" xmlns:fo="urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0" xmlns:dc="http://purl.org/dc/elements/1.1/" xmlns:draw="urn:oasis:names:tc:opendocument:xmlns:drawing:1.0" xmlns:svg="urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0" xmlns:table="urn:oasis:names:tc:opendocument:xmlns:table:1.0" xmlns:xlink="http://www.w3.org/1999/xlink" office:version="1.3">
<office:automatic-styles>
<style:style style:name="B" style:family="text"><style:text-properties fo:font-weight="bold" fo:color="#c00000"/></style:style>
<style:style style:name="C" style:family="paragraph"><style:paragraph-properties fo:text-align="center"/></style:style>
<text:list-style style:name="L1">
<text:list-level-style-number text:level="1" style:num-suffix="." style:num-format="1">
<style:list-level-properties text:list-level-position-and-space-mode="label-alignment">
<style:list-level-label-alignment text:label-followed-by="listtab" fo:text-indent="-0.25in" fo:margin-left="0.5in"/>
</style:list-level-properties>
</text:list-level-style-number>
</text:list-style>
</office:automatic-styles>
<office:body><office:text>"##;
const TAIL: &str = "</office:text></office:body></office:document-content>";

/// The parts of a package, by name.
fn parts(bytes: &[u8]) -> Vec<(String, String)> {
    let mut zip = zip::ZipArchive::new(Cursor::new(bytes)).unwrap();
    let mut out = Vec::new();
    for i in 0..zip.len() {
        let mut file = zip.by_index(i).unwrap();
        let mut data = Vec::new();
        file.read_to_end(&mut data).unwrap();
        let name = file.name().unwrap().to_string();
        out.push((name, String::from_utf8_lossy(&data).into_owned()));
    }
    out
}

fn part<'a>(parts: &'a [(String, String)], name: &str) -> &'a str {
    &parts
        .iter()
        .find(|(n, _)| n == name)
        .unwrap_or_else(|| panic!("no {name}"))
        .1
}

/// Reads every XML part to its end, which fails when one is not well
/// formed.
fn well_formed(parts: &[(String, String)]) {
    for (name, xml) in parts {
        if !(name.ends_with(".xml") || name.ends_with(".rels")) {
            continue;
        }
        let mut reader = quick_xml::Reader::from_str(xml);
        loop {
            match reader.read_event() {
                Ok(quick_xml::events::Event::Eof) => break,
                Ok(_) => {}
                Err(error) => panic!("{name}: {error}"),
            }
        }
    }
}

/// A white picture, in PNG.
fn pixels() -> Vec<u8> {
    let mut out = Vec::new();
    let mut encoder = png::Encoder::new(&mut out, 2, 2);
    encoder.set_color(png::ColorType::Rgb);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header().unwrap();
    writer.write_image_data(&[255; 12]).unwrap();
    drop(writer);
    out
}

/// Keeps a written file when `DESK_DOCX_OUT` names a directory, to open
/// it in Word or LibreOffice.
fn keep(name: &str, bytes: &[u8]) {
    if let Some(dir) = std::env::var_os("DESK_DOCX_OUT") {
        std::fs::write(std::path::Path::new(&dir).join(name), bytes).unwrap();
    }
}

fn written(document: &Document, name: &str) -> Vec<(String, String)> {
    let bytes = write_docx(document, &DocxExtras::default()).unwrap();
    keep(name, &bytes);
    let parts = parts(&bytes);
    well_formed(&parts);
    parts
}

#[test]
fn exp_06_text_styles_and_lists_go_to_word() {
    let content = format!(
        r#"{HEAD}<text:p text:style-name="C">A <text:span text:style-name="B">bold</text:span> title<text:tab/>tab<text:line-break/>line</text:p>
<text:list text:style-name="L1"><text:list-item><text:p>one</text:p></text:list-item><text:list-item><text:p>two</text:p></text:list-item></text:list>
<text:p>See <text:a xlink:href="https://example.org/a?b&amp;c">the site</text:a> and <text:bookmark-start text:name="here"/>here<text:bookmark-end text:name="here"/>.</text:p>{TAIL}"#
    );
    let document = read_odt(&odt(&content)).unwrap();
    let parts = written(&document, "w172-text.docx");
    let body = part(&parts, "word/document.xml");
    for expected in [
        "<w:jc w:val=\"center\"/>",
        "<w:b/><w:bCs/><w:color w:val=\"C00000\"/>",
        "<w:t xml:space=\"preserve\">bold</w:t>",
        "<w:tab/>",
        "<w:br/>",
        "<w:numPr><w:ilvl w:val=\"0\"/><w:numId w:val=\"1\"/></w:numPr>",
        "<w:bookmarkStart w:id=\"1\" w:name=\"here\"/>",
        "<w:t xml:space=\"preserve\">here</w:t></w:r><w:bookmarkEnd w:id=\"1\"/>",
    ] {
        assert!(body.contains(expected), "{expected}\n{body}");
    }
    // The link, with its address among the relationships.
    assert!(body.contains("<w:hyperlink r:id=\"rId1\"><w:r>"), "{body}");
    let rels = part(&parts, "word/_rels/document.xml.rels");
    assert!(rels.contains("Target=\"https://example.org/a?b&amp;c\" TargetMode=\"External\""));
    // Both items in one list, numbered 1. and 2.
    assert_eq!(body.matches("<w:numId w:val=\"1\"/>").count(), 2);
    let numbering = part(&parts, "word/numbering.xml");
    assert!(
        numbering.contains("<w:numFmt w:val=\"decimal\"/>"),
        "{numbering}"
    );
    assert!(
        numbering.contains("<w:lvlText w:val=\"%1.\"/>"),
        "{numbering}"
    );
    // The styles, with Desk's defaults, which Word's are not.
    let styles = part(&parts, "word/styles.xml");
    assert!(
        styles.contains("<w:rFonts w:ascii=\"Helvetica\""),
        "{styles}"
    );
    assert!(
        styles.contains("w:default=\"1\" w:styleId=\"Normal\"")
            || styles.contains("w:styleId=\"Normal\" w:default=\"1\""),
        "{styles}"
    );
}

#[test]
fn exp_06_notes_comments_and_changes_go_to_word() {
    let content = format!(
        r#"{HEAD}<text:tracked-changes>
<text:changed-region text:id="i"><text:insertion><office:change-info><dc:creator>Ana</dc:creator><dc:date>2026-11-24T13:00:00</dc:date></office:change-info></text:insertion></text:changed-region>
<text:changed-region text:id="d"><text:deletion><office:change-info><dc:creator>Bo</dc:creator><dc:date>2026-11-24T13:05:00</dc:date></office:change-info><text:p>old</text:p></text:deletion></text:changed-region>
</text:tracked-changes>
<text:p>Body<text:note text:id="ftn1" text:note-class="footnote"><text:note-citation>1</text:note-citation><text:note-body><text:p>The note</text:p></text:note-body></text:note> and <text:change-start text:change-id="i"/>new<text:change-end text:change-id="i"/> <text:change text:change-id="d"/>text.</text:p>
<text:p>Hello <office:annotation office:name="c0"><dc:creator>Ana Lima</dc:creator><dc:date>2026-11-22T09:14:00</dc:date><text:p>Look</text:p></office:annotation>world<office:annotation-end office:name="c0"/>.</text:p>{TAIL}"#
    );
    let mut document = read_odt(&odt(&content)).unwrap();
    // A reply to the comment.
    let comment = document.comments().iter().next().unwrap().clone();
    document
        .transact("Reply", |edit| {
            edit.set_comment(
                comment.id,
                Some(desk_model::Comment {
                    replies: vec![desk_model::Reply {
                        author: "Bo".into(),
                        date: Some("2026-11-22T10:00:00".into()),
                        text: "Done".into(),
                    }]
                    .into(),
                    ..comment.clone()
                }),
            )
        })
        .unwrap();
    let parts = written(&document, "w172-review.docx");
    let body = part(&parts, "word/document.xml");
    for expected in [
        "<w:footnoteReference w:id=\"1\"/>",
        "w:author=\"Ana\" w:date=\"2026-11-24T13:00:00\"><w:r><w:t xml:space=\"preserve\">new</w:t>",
        "w:author=\"Bo\" w:date=\"2026-11-24T13:05:00\"><w:r><w:delText xml:space=\"preserve\">old</w:delText>",
        "<w:commentRangeStart w:id=\"1\"/><w:commentRangeStart w:id=\"2\"/>",
        "<w:commentRangeEnd w:id=\"1\"/><w:r><w:commentReference w:id=\"1\"/></w:r>",
    ] {
        assert!(body.contains(expected), "{expected}\n{body}");
    }
    let notes = part(&parts, "word/footnotes.xml");
    assert!(notes.contains("<w:footnoteRef/>"), "{notes}");
    assert!(notes.contains("The note"), "{notes}");
    let comments = part(&parts, "word/comments.xml");
    assert!(
        comments.contains("w:author=\"Ana Lima\" w:initials=\"AL\" w:date=\"2026-11-22T09:14:00\""),
        "{comments}"
    );
    assert!(comments.contains("Done"), "{comments}");
    let extended = part(&parts, "word/commentsExtended.xml");
    assert!(
        extended.contains("w15:paraIdParent=\"00000001\""),
        "{extended}"
    );
}

#[test]
fn exp_06_fields_headers_and_sections_go_to_word() {
    use desk_model::{CharAttrs, Field, MarginKind, MarginPages, MarginPlace, Paragraph, Run};
    let mut document = Document::new_word_processing();
    document
        .transact("Footer", |edit| {
            let start = edit.document().start();
            edit.insert_text(start, "Text")?;
            let style = edit.document().styles().default_paragraph();
            let id = edit.new_id();
            let page = Run::with_attrs(
                &desk_model::FIELD_CHARACTER.to_string(),
                None,
                CharAttrs {
                    field: Some(Some(Field::PAGE_NUMBER)),
                    ..CharAttrs::default()
                },
            );
            let paragraph =
                Paragraph::from_runs(id, style, Default::default(), [Run::new("Page "), page])?;
            edit.set_header_footer(
                MarginPlace::new(MarginKind::Footer, MarginPages::Default),
                vec![paragraph],
            )
        })
        .unwrap();
    let parts = written(&document, "w172-fields.docx");
    let body = part(&parts, "word/document.xml");
    assert!(
        body.contains("<w:footerReference w:type=\"default\""),
        "{body}"
    );
    assert!(body.contains("<w:pgSz w:w=\""), "{body}");
    let footer = parts
        .iter()
        .find(|(n, _)| n.starts_with("word/footer"))
        .map(|(_, x)| x.as_str())
        .unwrap();
    assert!(
        footer.contains("<w:instrText xml:space=\"preserve\"> PAGE </w:instrText>"),
        "{footer}"
    );
    assert!(footer.contains("Page "), "{footer}");
}

#[test]
fn exp_06_tables_and_pictures_go_to_word() {
    let content = format!(
        r#"{HEAD}<text:p>Before</text:p>
<table:table table:name="T"><table:table-column table:number-columns-repeated="2"/><table:table-row><table:table-cell table:number-columns-spanned="2"><text:p>Both</text:p></table:table-cell><table:covered-table-cell/></table:table-row><table:table-row><table:table-cell><text:p>A</text:p></table:table-cell><table:table-cell><text:p>B</text:p></table:table-cell></table:table-row></table:table>
<text:p>After</text:p>{TAIL}"#
    );
    let mut document = read_odt(&odt(&content)).unwrap();
    // A PNG picture in the line of the text.
    let png = pixels();
    document
        .transact("Picture", |edit| {
            let start = edit.document().start();
            let object = Object::new(
                edit.new_id(),
                ObjectKind::Image(Picture::from_png(png.clone()).unwrap()),
                Frame::from_pt(0.0, 0.0, 72.0, 36.0),
            );
            edit.insert_object_in_text(Position::new(start.paragraph, 6), object)
                .map(|_| ())
        })
        .unwrap();
    let parts = written(&document, "w172-objects.docx");
    let body = part(&parts, "word/document.xml");
    assert!(body.contains("<w:tbl>"), "{body}");
    assert!(body.contains("<w:gridSpan w:val=\"2\"/>"), "{body}");
    assert!(body.contains(">Both<"), "{body}");
    // The table between the paragraphs around it.
    let (before, after) = (
        body.find(">Before<").unwrap(),
        body.find(">After<").unwrap(),
    );
    let table = body.find("<w:tbl>").unwrap();
    assert!(before < table && table < after);
    assert!(body.contains("<wp:inline"), "{body}");
    assert!(
        body.contains("<wp:extent cx=\"914400\" cy=\"457200\"/>"),
        "{body}"
    );
    assert!(parts.iter().any(|(n, _)| n == "word/media/image1.png"));
}

#[test]
fn exp_06_an_object_word_cannot_hold_goes_as_its_picture() {
    use desk_model::Shape;
    let mut document = Document::new_word_processing();
    let id = document
        .transact("Shape", |edit| {
            let start = edit.document().start();
            edit.insert_text(start, "Text")?;
            let object = Object::new(
                edit.new_id(),
                // A polygon that Word has no shape for.
                ObjectKind::Shape(Shape::Polygon(std::sync::Arc::from(
                    [(0, 0), (10_000, 0), (5_000, 4_000), (0, 10_000)].as_slice(),
                ))),
                Frame::from_pt(100.0, 200.0, 50.0, 50.0),
            );
            let id = object.id;
            edit.add_object(object)?;
            Ok(id)
        })
        .unwrap()
        .0;
    let asked = std::cell::Cell::new(None);
    let picture = |object| {
        asked.set(Some(object));
        Some(b"\x89PNG drawn".to_vec())
    };
    let bytes = write_docx(
        &document,
        &DocxExtras {
            picture: &picture,
            ..DocxExtras::default()
        },
    )
    .unwrap();
    assert_eq!(asked.get(), Some(id));
    let parts = parts(&bytes);
    let body = part(&parts, "word/document.xml");
    // Fixed on the first page, where it was, the text around it.
    assert!(
        body.contains("<wp:positionH relativeFrom=\"page\"><wp:posOffset>1270000</wp:posOffset>"),
        "{body}"
    );
    assert!(
        body.contains("<wp:wrapSquare wrapText=\"bothSides\"/>"),
        "{body}"
    );
    assert_eq!(part(&parts, "word/media/image1.png"), "\u{fffd}PNG drawn");
    // Without a picture, it is left out.
    let parts = written(&document, "w172-shape.docx");
    assert!(!part(&parts, "word/document.xml").contains("<w:drawing>"));
}

#[test]
fn exp_06_a_new_document_is_a_word_document() {
    let parts = written(&Document::new_word_processing(), "w172-empty.docx");
    let types = part(&parts, "[Content_Types].xml");
    assert!(types.contains("wordprocessingml.document.main+xml"));
    assert!(part(&parts, "word/document.xml").contains("<w:body><w:p>"));
}

#[test]
fn exp_06_fields_in_changes_and_bookmark_names_follow_word() {
    let content = format!(
        r##"{HEAD}<text:tracked-changes>
<text:changed-region text:id="i"><text:insertion><office:change-info><dc:creator>Ana</dc:creator><dc:date>2026-11-24T13:00:00</dc:date></office:change-info></text:insertion></text:changed-region>
</text:tracked-changes>
<text:p>Page <text:change-start text:change-id="i"/>at <text:page-number text:select-page="current">1</text:page-number><text:change-end text:change-id="i"/>.</text:p>
<text:p><text:bookmark-start text:name="Chapter one"/>Start<text:bookmark-end text:name="Chapter one"/> and <text:a xlink:href="#Chapter one">back</text:a>.</text:p>
<text:p>See <text:a xlink:href="desk:page/2">page two</text:a>.</text:p>{TAIL}"##
    );
    let document = read_odt(&odt(&content)).unwrap();
    let parts = written(&document, "w172-names.docx");
    let body = part(&parts, "word/document.xml");
    // A field in a tracked insertion is made of runs, which w:ins holds.
    assert!(!body.contains("fldSimple"), "{body}");
    let begin = body.find("<w:fldChar w:fldCharType=\"begin\"/>").unwrap();
    let end = body.find("<w:fldChar w:fldCharType=\"end\"/>").unwrap();
    let opened = body[..begin].rfind("<w:ins ").unwrap();
    assert!(body[opened..begin].find("</w:ins>").is_none(), "{body}");
    assert!(body[begin..end].contains("> PAGE </w:instrText>"), "{body}");
    assert!(body[begin..end].find("</w:ins>").is_none(), "{body}");
    // A name with a space is one Word takes, the same in the link.
    assert!(
        body.contains("<w:bookmarkStart w:id=\"1\" w:name=\"Chapter_one\"/>"),
        "{body}"
    );
    assert!(
        body.contains("<w:hyperlink w:anchor=\"Chapter_one\">"),
        "{body}"
    );
    // A link to a page of a page layout document keeps its text, with no
    // link Word could not follow (B-079).
    assert!(body.contains("page two"), "{body}");
    assert!(!body.contains("desk:page"), "{body}");
    assert!(!part(&parts, "word/_rels/document.xml.rels").contains("desk:page"));
}

/// FMT-21: Word keeps each side of a paragraph that has a line, alone or
/// with others, and Desk reads the same sides back.
#[test]
fn fmt_21_the_sides_with_a_line_go_to_word() {
    for bits in 1..16 {
        let border = ParaBorder {
            sides: BorderSides {
                above: bits & 1 != 0,
                below: bits & 2 != 0,
                left: bits & 4 != 0,
                right: bits & 8 != 0,
            },
            width: Length::from_points(3),
            offset: Length::from_points(9),
            ..ParaBorder::default()
        };
        let mut document = Document::new_word_processing();
        document
            .transact("Lines", |edit| {
                let start = edit.document().start();
                let end = edit.insert_text(start, "Text")?;
                let attrs = ParaAttrs {
                    border: Some(border),
                    ..ParaAttrs::default()
                };
                edit.set_paragraph_attrs(start, end, &attrs)
            })
            .unwrap();
        let bytes = write_docx(&document, &DocxExtras::default()).unwrap();
        let parts = parts(&bytes);
        let body = part(&parts, "word/document.xml");
        let lines = body.split("w:pBdr>").nth(1).unwrap();
        for (tag, on) in [
            ("<w:top ", border.sides.above),
            ("<w:bottom ", border.sides.below),
            ("<w:left ", border.sides.left),
            ("<w:right ", border.sides.right),
        ] {
            assert_eq!(lines.contains(tag), on, "{tag} of {lines}");
        }
        let read = read_docx(&bytes).unwrap();
        let paragraph = read.body().get(0).unwrap();
        let format = read
            .styles()
            .resolve_paragraph(paragraph.style(), paragraph.attrs());
        assert_eq!(format.border.sides, border.sides);
    }
}

/// T133, S067, B-125 AC-86: the line around the letters goes to Word with its color, its width and
/// its style, and comes back (B-321). A style and the text in it say it apart.
#[test]
fn b_321_the_line_around_letters_goes_to_word() {
    use desk_model::Brush;
    let red = Rgba::rgb(0xC0, 0, 0);
    let line = |style, width: f64, filled| TextOutline {
        style,
        color: LineColor::Custom(red),
        width: Some(Length::from_pt(width)),
        filled,
    };
    let kept = [
        line(BorderStyle::Solid, 1.0, true),
        line(BorderStyle::Dashed, 2.5, true),
        line(BorderStyle::LongDashed, 0.5, false),
        line(BorderStyle::Dotted, 1.0, false),
        line(BorderStyle::RoundDots, 3.0, true),
        TextOutline::HOLLOW,
    ];
    let of_the_text = TextOutline {
        color: LineColor::Text,
        width: None,
        ..line(BorderStyle::Artistic(Brush::Chalk), 1.0, true)
    };
    // Each line in the style of the paragraph, and each one set on its text.
    let under = [None].into_iter().chain(kept.map(Some));
    for under in under {
        let mut document = Document::new_word_processing();
        let set = |outline| CharAttrs {
            outline: Some(outline),
            ..CharAttrs::default()
        };
        let style = document.body().get(0).unwrap().style();
        let mut style = document.styles().paragraph(style).unwrap().clone();
        style.character = CharAttrs {
            color: Some(Rgba::rgb(0, 0, 0xFF)),
            font_size: Some(Length::from_points(50)),
            ..set(under)
        };
        document.put_style(style).unwrap();
        document
            .transact("Lines", |edit| {
                let mut at = edit.document().start();
                let outlines = kept.map(Some).into_iter().chain([None, Some(of_the_text)]);
                for (i, outline) in outlines.enumerate() {
                    let end = edit.insert_text(at, &i.to_string())?;
                    edit.set_character_attrs(at, end, &set(outline))?;
                    at = end;
                }
                Ok(())
            })
            .unwrap();
        let bytes = write_docx(&document, &DocxExtras::default()).unwrap();
        keep("outlines.docx", &bytes);
        let written = parts(&bytes);
        well_formed(&written);
        // Word would draw nothing for letters that are empty and have no line.
        let body = part(&written, "word/document.xml");
        let run = body.split("<w:r>").find(|run| run.contains(">6<")).unwrap();
        let filled = run.contains("<w14:textFill><w14:solidFill><w14:srgbClr w14:val=\"0000FF\"/>");
        let empty = under.is_some_and(|under| under != TextOutline::HOLLOW && !under.filled);
        assert_eq!(filled, empty, "{under:?}: {run}");

        let read = read_docx(&bytes).unwrap();
        let paragraph = read.body().get(0).unwrap();
        let styles = read.styles();
        let format = |run: &Run| {
            let format = styles.resolve_character(paragraph.style(), run.style, &run.attrs);
            format.outline
        };
        let outlines = paragraph.runs().map(format);
        assert_eq!(format(&Run::new("")), under);
        // A line in the color and for the size of the text has them as its own there.
        let of_the_text = TextOutline {
            style: BorderStyle::Solid,
            color: LineColor::Custom(Rgba::rgb(0, 0, 0xFF)),
            width: Some(Length::from_pt(0.5)),
            filled: true,
        };
        let wanted = kept.map(Some).into_iter().chain([None, Some(of_the_text)]);
        assert_eq!(
            outlines.collect::<Vec<_>>(),
            wanted.collect::<Vec<_>>(),
            "{under:?}"
        );
    }
}

/// T133: a line in the color and for the size of the text goes with them, when the text
/// has others than its style (B-321).
#[test]
fn b_321_the_line_around_letters_follows_the_text_to_word() {
    let mut document = Document::new_word_processing();
    let style = document.body().get(0).unwrap().style();
    let mut style = document.styles().paragraph(style).unwrap().clone();
    style.character.outline = Some(Some(TextOutline {
        filled: true,
        ..TextOutline::HOLLOW
    }));
    document.put_style(style).unwrap();
    document
        .transact("Text", |edit| {
            let at = edit.document().start();
            let end = edit.insert_text(at, "Text")?;
            let attrs = CharAttrs {
                color: Some(Rgba::rgb(0, 0x80, 0)),
                font_size: Some(Length::from_points(40)),
                ..CharAttrs::default()
            };
            edit.set_character_attrs(at, end, &attrs)
        })
        .unwrap();
    let written = parts(&write_docx(&document, &DocxExtras::default()).unwrap());
    let body = part(&written, "word/document.xml");
    // A hundredth of the size, 0.4 points, is 5,080 EMU.
    let line = body
        .split("<w14:textOutline w14:w=\"5080\"")
        .nth(1)
        .unwrap();
    assert!(line.contains("<w14:srgbClr w14:val=\"008000\"/>"), "{line}");
}

/// T133, PXV-04, B-125 AC-88: a gradient that fills the letters goes to Word, from a style and
/// from the text in it, and comes back (B-370).
#[test]
fn b_370_letters_filled_with_a_gradient_go_to_word() {
    let (red, blue) = (Rgba::rgb(0xC0, 0, 0), Rgba::rgb(0, 0, 0xFF));
    let clear = Rgba { a: 51, ..red };
    let gradient = Fill::Gradient {
        from: red,
        to: clear,
        angle: 27_000,
    };
    let advanced = |center: Option<(u16, u16)>, stops: &[u16]| {
        let color = |n: usize| if n.is_multiple_of(2) { red } else { blue };
        let stops = (stops.iter().enumerate()).map(|(n, at)| GradientStop::new(*at, color(n)));
        Fill::Advanced(Gradient {
            stops: stops.collect(),
            angle: if center.is_none() { 4_500 } else { 0 },
            center,
        })
    };
    let every: Vec<u16> = (0..=20).map(|n| n * 50).collect();
    // The places of the ten stops that Word lets a gradient have.
    let ten = [0, 100, 200, 300, 400, 550, 650, 750, 850, 1000];
    let picture = Picture::from_png(pixels()).unwrap();
    let hollow = TextOutline {
        width: Some(Length::from_pt(2.0)),
        color: LineColor::Custom(blue),
        ..TextOutline::HOLLOW
    };
    let cases = [
        gradient.clone(),
        advanced(None, &[0, 250, 1000]),
        advanced(Some((200, 700)), &[100, 900]),
        advanced(None, &every),
    ];
    let set = |fill: Option<Fill>| CharAttrs {
        fill: Some(fill),
        ..CharAttrs::default()
    };
    for under in [None, Some(gradient)] {
        let mut document = Document::new_word_processing();
        let style = document.body().get(0).unwrap().style();
        let mut style = document.styles().paragraph(style).unwrap().clone();
        style.character = CharAttrs {
            color: Some(blue),
            ..set(under.clone())
        };
        document.put_style(style).unwrap();
        let line = |outline| CharAttrs {
            outline: Some(Some(outline)),
            ..CharAttrs::default()
        };
        let image = Fill::Image {
            picture: picture.clone(),
            mode: ImageFill::Stretch,
            tint: None,
        };
        let others = [
            CharAttrs::default(),
            set(None),
            set(Some(image)),
            line(hollow),
            line(TextOutline::HOLLOW),
        ];
        document
            .transact("Letters", |edit| {
                let start = edit.document().start();
                edit.insert_text(start, "012345678")?;
                let filled = cases.iter().cloned().map(|fill| set(Some(fill)));
                for (n, attrs) in filled.chain(others).enumerate() {
                    let letter = |offset| Position { offset, ..start };
                    edit.set_character_attrs(letter(n), letter(n + 1), &attrs)?;
                }
                Ok(())
            })
            .unwrap();
        let bytes = write_docx(&document, &DocxExtras::default()).unwrap();
        keep(&format!("gradients-{}.docx", under.is_some()), &bytes);
        well_formed(&parts(&bytes));

        let read = read_docx(&bytes).unwrap();
        let paragraph = read.body().get(0).unwrap();
        // The format of each letter: those alike come back in one run.
        let mut formats = Vec::new();
        for run in paragraph.runs() {
            let styles = read.styles();
            let format = styles.resolve_character(paragraph.style(), run.style, &run.attrs);
            formats.extend(run.text().chars().map(|_| format.clone()));
        }
        let fills: Vec<_> = formats.iter().map(|format| format.fill.clone()).collect();
        // Letters that are empty have no fill in Word, and a picture is one color there.
        let mut wanted = cases.to_vec();
        let Some(Fill::Advanced(most)) = wanted.last_mut() else {
            panic!("no gradient");
        };
        most.stops.retain(|stop| ten.contains(&stop.at));
        assert_eq!(fills[..4], wanted.into_iter().map(Some).collect::<Vec<_>>());
        assert_eq!(fills[4], under);
        assert_eq!(fills[5..7], [None, None]);
        assert_eq!(formats[7].outline, Some(hollow));
        assert_eq!(formats[8].outline, Some(TextOutline::HOLLOW));
        for format in &formats {
            assert_eq!(format.color, blue);
        }
    }
}

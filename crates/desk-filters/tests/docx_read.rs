// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! W170 and DOC-23: Word documents opened in Desk, those that Desk writes
//! and those that Word makes, with their styles, lists, sections, notes,
//! comments, changes, fields, tables and pictures.

use std::io::{Cursor, Write};

use desk_filters::{DocxExtras, read_docx, read_docx_logged, read_odt, write_docx};
use desk_model::table::CellText;
use desk_model::{
    Alignment, ChangeKind, Direction, Document, Field, FontWeight, Frame, Length, MarginKind,
    MarginPages, MarginPlace, Object, ObjectKind, Picture, Position, Start,
};
use desk_ooxml as w;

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

/// A document written as Word and read again.
fn again(document: &Document) -> Document {
    let bytes = write_docx(document, &DocxExtras::default()).unwrap();
    read_docx(&bytes).unwrap()
}

/// The text of the paragraphs of the body.
fn texts(document: &Document) -> Vec<String> {
    document.body().iter().map(|p| p.text()).collect()
}

/// A document of Word, as Word makes it, opened in Desk.
fn opened(word: &w::WordDocument) -> (Document, desk_filters::ImportLog) {
    let bytes = w::write_docx(word).unwrap();
    read_docx_logged(&bytes).unwrap()
}

fn paragraph(content: Vec<w::Inline>) -> w::Block {
    w::Block::Paragraph(w::Paragraph {
        content,
        ..w::Paragraph::default()
    })
}

fn text(text: &str) -> w::Inline {
    w::Inline::Run(w::Run::text(w::RunProps::default(), text))
}

#[test]
fn doc_23_text_styles_and_lists_come_back() {
    let content = format!(
        r#"{HEAD}<text:p text:style-name="C">A <text:span text:style-name="B">bold</text:span> title<text:tab/>tab<text:line-break/>line</text:p>
<text:list text:style-name="L1"><text:list-item><text:p>one</text:p></text:list-item><text:list-item><text:p>two</text:p></text:list-item></text:list>
<text:p>See <text:a xlink:href="https://example.org/a?b&amp;c">the site</text:a> and <text:bookmark-start text:name="here"/>here<text:bookmark-end text:name="here"/>.</text:p>{TAIL}"#
    );
    let document = read_odt(&odt(&content)).unwrap();
    let back = again(&document);
    assert_eq!(texts(&back), texts(&document));
    let styles = back.styles();
    let first = back.body().get(0).unwrap();
    assert_eq!(
        styles
            .resolve_paragraph(first.style(), first.attrs())
            .alignment,
        Alignment::Center
    );
    let bold = first.runs().find(|r| r.text() == "bold").unwrap();
    assert_eq!(bold.attrs.weight, Some(FontWeight::new(700)));
    assert_eq!(bold.attrs.color, Some(desk_model::Rgba::rgb(0xc0, 0, 0)));
    // Both items in one list, numbered.
    let items: Vec<_> = back.body().iter().skip(1).take(2).collect();
    let lists: Vec<_> = items
        .iter()
        .map(|p| styles.resolve_paragraph(p.style(), p.attrs()).list_style)
        .collect();
    assert!(lists[0].is_some(), "{lists:?}");
    assert_eq!(lists[0], lists[1]);
    let list = styles.list(lists[0].unwrap()).unwrap();
    assert!(matches!(
        &list.levels[0].label,
        desk_model::ListLabel::Number { suffix, .. } if &**suffix == "."
    ));
    // The indents of the items, as the list had them.
    let original = document.body().get(1).unwrap();
    let was = document
        .styles()
        .resolve_paragraph(original.style(), original.attrs());
    let is = styles.resolve_paragraph(items[0].style(), items[0].attrs());
    let level = |f: &desk_model::ParaFormat, d: &Document| {
        let l = d.styles().list(f.list_style.unwrap()).unwrap().levels[0].clone();
        (f.left_indent + l.label_indent, l.text_indent)
    };
    assert_eq!(level(&is, &back), level(&was, &document));
    // The link and the bookmark.
    let last = back.body().get(3).unwrap();
    let link = last.runs().find(|r| r.text() == "the site").unwrap();
    assert_eq!(
        link.attrs.link.clone().flatten().as_deref(),
        Some("https://example.org/a?b&c")
    );
    let here = last.runs().find(|r| r.text() == "here").unwrap();
    assert_eq!(
        here.attrs.bookmark.clone().flatten().as_deref(),
        Some("here")
    );
}

#[test]
fn doc_23_notes_comments_and_changes_come_back() {
    let content = format!(
        r#"{HEAD}<text:tracked-changes>
<text:changed-region text:id="i"><text:insertion><office:change-info><dc:creator>Ana</dc:creator><dc:date>2026-11-24T13:00:00</dc:date></office:change-info></text:insertion></text:changed-region>
<text:changed-region text:id="d"><text:deletion><office:change-info><dc:creator>Bo</dc:creator><dc:date>2026-11-24T13:05:00</dc:date></office:change-info><text:p>old</text:p></text:deletion></text:changed-region>
</text:tracked-changes>
<text:p>Body<text:note text:id="ftn1" text:note-class="footnote"><text:note-citation>1</text:note-citation><text:note-body><text:p>The note</text:p></text:note-body></text:note> and <text:change-start text:change-id="i"/>new<text:change-end text:change-id="i"/> <text:change text:change-id="d"/>text.</text:p>
<text:p>Hello <office:annotation office:name="c0"><dc:creator>Ana Lima</dc:creator><dc:date>2026-11-22T09:14:00</dc:date><text:p>Look</text:p></office:annotation>world<office:annotation-end office:name="c0"/>.</text:p>{TAIL}"#
    );
    let mut document = read_odt(&odt(&content)).unwrap();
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
    let back = again(&document);
    assert_eq!(texts(&back), texts(&document));
    // The note, with its text after its mark.
    let note = back.notes().iter().next().expect("a note");
    let note_text = note.paragraphs[0].text();
    assert!(note_text.ends_with("The note"), "{note_text:?}");
    // The comment on its word, with its reply.
    let comment = back.comments().iter().next().expect("a comment");
    assert_eq!(&*comment.author, "Ana Lima");
    assert_eq!(&*comment.text, "Look");
    assert_eq!(comment.replies.len(), 1);
    assert_eq!(&*comment.replies[0].text, "Done");
    let places = back.comment_places();
    assert_eq!(places.len(), 1, "{places:?}");
    // The changes, the deleted text in its place.
    let mut kinds: Vec<_> = back
        .changes()
        .iter()
        .map(|c| (c.kind, c.author.to_string()))
        .collect();
    kinds.sort_by_key(|(_, a)| a.clone());
    assert_eq!(
        kinds,
        [
            (ChangeKind::Insertion, "Ana".to_owned()),
            (ChangeKind::Deletion, "Bo".to_owned())
        ]
    );
    let first = back.body().get(0).unwrap();
    let old = first.runs().find(|r| r.text() == "old").expect("old");
    assert!(old.attrs.change.flatten().is_some());
}

#[test]
fn doc_23_fields_tables_and_pictures_come_back() {
    let content = format!(
        r#"{HEAD}<text:p>Before</text:p>
<table:table table:name="T"><table:table-column table:number-columns-repeated="2"/><table:table-row><table:table-cell table:number-columns-spanned="2"><text:p>Both</text:p></table:table-cell><table:covered-table-cell/></table:table-row><table:table-row><table:table-cell><text:p>A</text:p></table:table-cell><table:table-cell><text:p>B</text:p></table:table-cell></table:table-row></table:table>
<text:p>After page <text:page-number text:select-page="current">1</text:page-number> of <text:page-count>1</text:page-count></text:p>{TAIL}"#
    );
    let mut document = read_odt(&odt(&content)).unwrap();
    let png = {
        let mut out = Vec::new();
        let mut encoder = png::Encoder::new(&mut out, 2, 2);
        encoder.set_color(png::ColorType::Rgb);
        encoder.set_depth(png::BitDepth::Eight);
        encoder
            .write_header()
            .unwrap()
            .write_image_data(&[255; 12])
            .unwrap();
        out
    };
    document
        .transact("Picture", |edit| {
            let start = edit.document().start();
            let mut photo = Picture::from_png(png.clone()).unwrap();
            photo.name = Some("Praia de março.png".into());
            let object = Object::new(
                edit.new_id(),
                ObjectKind::Image(photo),
                Frame::from_pt(0.0, 0.0, 72.0, 36.0),
            );
            edit.insert_object_in_text(Position::new(start.paragraph, 6), object)
                .map(|_| ())
        })
        .unwrap();
    let back = again(&document);
    // The table in its paragraph, between the others, as it was.
    assert_eq!(texts(&back), texts(&document));
    let tables: Vec<_> = back
        .objects()
        .iter()
        .filter_map(|o| match &o.kind {
            ObjectKind::Table(t) => Some(t.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(tables.len(), 1);
    let table = &tables[0];
    assert_eq!((table.rows(), table.cols()), (2, 2));
    let cell = |r, c| match &table.cell(r, c).content {
        desk_table::Content::Text(t) => t.plain(),
        other => format!("{other:?}"),
    };
    assert_eq!(cell(0, 0), "Both");
    assert_eq!(cell(1, 1), "B");
    let image = back
        .objects()
        .iter()
        .find(|o| matches!(o.kind, ObjectKind::Image(_)))
        .expect("the picture");
    assert!((image.frame.width.to_pt() - 72.0).abs() < 0.1);
    assert_eq!(image.anchor, desk_model::Anchor::InText);
    // W108, B-124 AC-61: it says the file that it came from (B-288).
    let ObjectKind::Image(photo) = &image.kind else {
        unreachable!()
    };
    assert_eq!(photo.name.as_deref(), Some("Praia de março.png"));
    // The fields of the last paragraph.
    let last = back.body().iter().last().unwrap();
    let fields: Vec<_> = last
        .runs()
        .filter_map(|r| r.attrs.field.clone().flatten())
        .collect();
    assert!(
        matches!(
            fields.as_slice(),
            [Field::PageNumber { .. }, Field::PageCount { .. }]
        ),
        "{fields:?}"
    );
}

/// A section of Word with a header of its own.
fn section(header: Option<usize>, start: w::SectionStart, first: Option<u32>) -> w::Section {
    w::Section {
        start,
        first_number: first,
        headers: header
            .map(|h| vec![(w::HeaderKind::Default, h)])
            .unwrap_or_default(),
        ..w::Section::default()
    }
}

#[test]
fn doc_23_sections_of_word_have_their_headers_and_numbers() {
    let mut word = w::WordDocument {
        headers: vec![
            vec![paragraph(vec![text("First header")])],
            vec![paragraph(vec![text("Third header")])],
        ],
        ..w::WordDocument::default()
    };
    let ends = |text_: &str, section: w::Section| {
        w::Block::Paragraph(w::Paragraph {
            content: vec![text(text_)],
            section: Some(section),
            ..w::Paragraph::default()
        })
    };
    word.body = vec![
        ends("one", section(Some(0), w::SectionStart::NextPage, None)),
        // The second names no header: it has that of the first.
        ends("two", section(None, w::SectionStart::NextPage, Some(5))),
        paragraph(vec![text("three")]),
    ];
    word.section = section(Some(1), w::SectionStart::OddPage, None);
    let (document, _) = opened(&word);
    assert_eq!(texts(&document), ["one", "two", "three"]);
    let place = MarginPlace::new(MarginKind::Header, MarginPages::Default);
    let header = |section| {
        document
            .section_headers_footers(section)
            .get(place)
            .iter()
            .map(|p| p.text())
            .collect::<Vec<_>>()
    };
    assert_eq!(header(None), ["First header"]);
    let starts: Vec<_> = document
        .body()
        .iter()
        .filter_map(|p| match p.attrs().start.clone().flatten().as_deref() {
            Some(Start::Section(s, _)) => Some((p.id(), *s)),
            _ => None,
        })
        .collect();
    assert_eq!(starts.len(), 2, "{starts:?}");
    let (second, two) = starts[0];
    assert_eq!(two.first_number, Some(5));
    assert!(!two.own_margins);
    let (third, three) = starts[1];
    assert!(three.own_margins);
    assert_eq!(three.start, desk_model::SectionStart::RightPage);
    assert_eq!(header(Some(third)), ["Third header"]);
    let _ = second;
}

#[test]
fn doc_23_lists_of_word_count_on_and_start_again() {
    let level = |format, text: &str| w::Level {
        start: 1,
        format,
        text: text.to_owned(),
        suffix: w::LevelSuffix::Tab,
        left: 720,
        hanging: 360,
        run: w::RunProps::default(),
    };
    let item = |num: u32, text_: &str| {
        w::Block::Paragraph(w::Paragraph {
            props: w::ParaProps {
                numbering: Some((num, 0)),
                ..w::ParaProps::default()
            },
            content: vec![text(text_)],
            ..w::Paragraph::default()
        })
    };
    let word = w::WordDocument {
        abstract_nums: vec![w::AbstractNum {
            name: None,
            levels: vec![level(w::NumFormat::Decimal, "%1)")],
        }],
        nums: vec![
            w::Num::default(),
            w::Num {
                abstract_num: 0,
                restarts: vec![(0, 1)],
                levels: Vec::new(),
            },
        ],
        body: vec![
            item(1, "a"),
            item(1, "b"),
            paragraph(vec![text("between")]),
            item(1, "c"),
            item(2, "again"),
        ],
        ..w::WordDocument::default()
    };
    let (document, _) = opened(&word);
    let styles = document.styles();
    let numbers: Vec<_> = document
        .body()
        .iter()
        .map(|p| {
            let f = styles.resolve_paragraph(p.style(), p.attrs());
            (f.list_style.is_some(), p.attrs().list_start.flatten())
        })
        .collect();
    assert_eq!(
        numbers,
        [
            (true, None),
            (true, None),
            (false, None),
            (true, None),
            (true, Some(1))
        ]
    );
    let list = styles
        .resolve_paragraph(
            document.body().get(0).unwrap().style(),
            document.body().get(0).unwrap().attrs(),
        )
        .list_style
        .unwrap();
    let level = &styles.list(list).unwrap().levels[0];
    assert!(matches!(
        &level.label,
        desk_model::ListLabel::Number { suffix, .. } if &**suffix == ")"
    ));
    assert!((level.label_indent.to_pt() - 18.0).abs() < 0.01);
    assert!((level.text_indent.to_pt() - 18.0).abs() < 0.01);
}

#[test]
fn doc_23_breaks_and_deleted_paragraph_marks_of_word() {
    let revision = w::Revision {
        id: 7,
        author: "Ana".to_owned(),
        date: Some("2026-11-24T13:00:00Z".to_owned()),
    };
    let word = w::WordDocument {
        body: vec![
            w::Block::Paragraph(w::Paragraph {
                content: vec![
                    text("before"),
                    w::Inline::Run(w::Run {
                        content: vec![w::RunContent::Break(w::BreakKind::Page)],
                        ..w::Run::default()
                    }),
                    text("after"),
                ],
                ..w::Paragraph::default()
            }),
            // The mark of this paragraph was deleted, with the word before
            // it: it joins the next until the deletion is accepted.
            w::Block::Paragraph(w::Paragraph {
                content: vec![
                    text("kept "),
                    w::Inline::Deleted {
                        change: revision.clone(),
                        content: vec![w::Inline::Run(w::Run::text(w::RunProps::default(), "gone"))],
                    },
                ],
                mark_change: Some((revision.clone(), false)),
                ..w::Paragraph::default()
            }),
            paragraph(vec![text("next")]),
        ],
        ..w::WordDocument::default()
    };
    let (document, _) = opened(&word);
    assert_eq!(texts(&document), ["before", "after", "kept gone", "next"]);
    let after = document.body().get(1).unwrap();
    assert_eq!(after.attrs().page_break_before, Some(true));
    // One deletion, of the word and of the break after it.
    assert_eq!(document.changes().iter().count(), 1);
    let kept = document.body().get(2).unwrap();
    let change = kept.attrs().break_change.flatten().expect("the break");
    let gone = kept.runs().find(|r| r.text() == "gone").unwrap();
    assert_eq!(gone.attrs.change.flatten(), Some(change));
}

#[test]
fn doc_23_what_desk_cannot_hold_is_logged() {
    let word = w::WordDocument {
        body: vec![paragraph(vec![
            w::Inline::Field {
                instruction: "AUTHOR".to_owned(),
                shown: vec![w::Run::text(w::RunProps::default(), "Ana")],
            },
            text(" wrote"),
        ])],
        ..w::WordDocument::default()
    };
    let (document, log) = opened(&word);
    assert_eq!(texts(&document), ["Ana wrote"]);
    assert!(
        log.entries().iter().any(|e| e.warning
            == desk_filters::log::Warning::Content(desk_filters::log::Content::Fields)),
        "{log:?}"
    );
}

#[test]
fn doc_23_a_damaged_package_is_refused() {
    assert!(read_docx(b"PK\x03\x04 not a package").is_err());
    let odt = odt(&format!("{HEAD}<text:p>x</text:p>{TAIL}"));
    assert!(read_docx(&odt).is_err());
}

#[test]
fn doc_23_a_note_that_names_itself_and_a_huge_span_are_held() {
    let reference = |id| {
        w::Inline::Run(w::Run {
            props: w::RunProps::default(),
            content: vec![w::RunContent::FootnoteReference(id)],
            former: None,
            ruby: None,
        })
    };
    let cell = |span, words: &str| w::Cell {
        span,
        content: vec![paragraph(vec![text(words)])],
        ..w::Cell::default()
    };
    let word = w::WordDocument {
        body: vec![
            paragraph(vec![text("Body"), reference(1)]),
            w::Block::Table(w::Table {
                grid: vec![1440],
                rows: vec![w::Row {
                    cells: vec![cell(u32::MAX, "Wide"), cell(u32::MAX, "Wider")],
                    ..w::Row::default()
                }],
                ..w::Table::default()
            }),
            paragraph(vec![text("After")]),
        ],
        footnotes: vec![w::Note {
            id: 1,
            content: vec![paragraph(vec![text("Again"), reference(1)])],
        }],
        ..w::WordDocument::default()
    };
    let (document, _) = opened(&word);
    assert!(
        texts(&document)
            .first()
            .is_some_and(|t| t.starts_with("Body"))
    );
    let table = document
        .objects()
        .iter()
        .find_map(|o| match &o.kind {
            ObjectKind::Table(t) => Some(t.clone()),
            _ => None,
        })
        .unwrap();
    assert!(table.cols() <= 1024, "{}", table.cols());
    assert_eq!(table.rows(), 1);
}

#[test]
fn doc_23_what_the_review_of_the_reader_found() {
    // A break in a numbered paragraph does not number the text after it.
    let level = w::Level {
        start: 1,
        format: w::NumFormat::Decimal,
        text: "%1.".to_owned(),
        suffix: w::LevelSuffix::Tab,
        left: 720,
        hanging: 360,
        run: w::RunProps::default(),
    };
    let item = |content| {
        w::Block::Paragraph(w::Paragraph {
            props: w::ParaProps {
                numbering: Some((1, 0)),
                ..w::ParaProps::default()
            },
            content,
            ..w::Paragraph::default()
        })
    };
    let revision = w::Revision {
        id: 3,
        author: "Ana".to_owned(),
        date: Some("2026-11-24T13:00:00Z".to_owned()),
    };
    let deleted = |words: &str| w::Inline::Deleted {
        change: revision.clone(),
        content: vec![w::Inline::Run(w::Run::text(w::RunProps::default(), words))],
    };
    let word = w::WordDocument {
        abstract_nums: vec![w::AbstractNum {
            name: None,
            levels: vec![level],
        }],
        nums: vec![
            w::Num::default(),
            w::Num {
                abstract_num: 0,
                restarts: Vec::new(),
                levels: Vec::new(),
            },
        ],
        body: vec![
            item(vec![
                text("Intro"),
                w::Inline::Run(w::Run {
                    content: vec![w::RunContent::Break(w::BreakKind::Page)],
                    ..w::Run::default()
                }),
                text("more"),
            ]),
            item(vec![text("Next")]),
            // A deletion that runs from one paragraph of a cell into the
            // next, by one author at one time.
            w::Block::Table(w::Table {
                grid: vec![2880],
                rows: vec![w::Row {
                    cells: vec![w::Cell {
                        span: 1,
                        content: vec![
                            w::Block::Paragraph(w::Paragraph {
                                content: vec![text("kept "), deleted("gone")],
                                mark_change: Some((revision.clone(), false)),
                                ..w::Paragraph::default()
                            }),
                            paragraph(vec![deleted("also gone"), text("stays")]),
                        ],
                        ..w::Cell::default()
                    }],
                    ..w::Row::default()
                }],
                ..w::Table::default()
            }),
        ],
        ..w::WordDocument::default()
    };
    let (document, _) = opened(&word);
    let styles = document.styles();
    let numbered: Vec<_> = document
        .body()
        .iter()
        .take(3)
        .map(|p| {
            let f = styles.resolve_paragraph(p.style(), p.attrs());
            (p.text(), f.list_style.is_some())
        })
        .collect();
    assert_eq!(
        numbered,
        [
            ("Intro".to_owned(), true),
            ("more".to_owned(), false),
            ("Next".to_owned(), true)
        ]
    );
    let table = document
        .objects()
        .iter()
        .find_map(|o| match &o.kind {
            ObjectKind::Table(t) => Some(t.clone()),
            _ => None,
        })
        .unwrap();
    let desk_table::Content::Text(cell) = &table.cell(0, 0).content else {
        panic!("{:?}", table.cell(0, 0).content);
    };
    let cell = cell.plain();
    assert!(!cell.contains("gone"), "{cell:?}");
    assert!(cell.contains("kept") && cell.contains("stays"), "{cell:?}");

    // Two tables in a row are written with a paragraph between them, as
    // Word would join them.
    let content = format!(
        r#"{HEAD}<text:p>Before</text:p>
<table:table table:name="T1"><table:table-column/><table:table-row><table:table-cell><text:p>A</text:p></table:table-cell></table:table-row></table:table>
<table:table table:name="T2"><table:table-column/><table:table-row><table:table-cell><text:p>B</text:p></table:table-cell></table:table-row></table:table>
<text:p>After</text:p>{TAIL}"#
    );
    let document = read_odt(&odt(&content)).unwrap();
    let word = w::read_docx(&write_docx(&document, &DocxExtras::default()).unwrap()).unwrap();
    let tables_together = word
        .body
        .windows(2)
        .any(|p| matches!(p, [w::Block::Table(_), w::Block::Table(_)]));
    assert!(!tables_together, "{:?}", word.body);
    assert_eq!(
        word.body
            .iter()
            .filter(|b| matches!(b, w::Block::Table(_)))
            .count(),
        2
    );
}

#[test]
fn w170_w172_text_boxes_and_shapes_go_to_word_and_come_back() {
    let head = HEAD.replace(
        "</office:automatic-styles>",
        r##"<style:style style:name="G" style:family="graphic"><style:graphic-properties draw:fill="solid" draw:fill-color="#ff0000" draw:stroke="solid" svg:stroke-color="#0000ff" svg:stroke-width="2pt"/></style:style>
<style:style style:name="N" style:family="graphic"><style:graphic-properties draw:fill="none" draw:stroke="none"/></style:style>
</office:automatic-styles>"##,
    );
    let content = format!(
        r#"{head}<text:p>Body<draw:frame draw:name="Box" draw:style-name="N" text:anchor-type="paragraph" svg:x="1in" svg:y="0.5in" svg:width="2in" svg:height="1in"><draw:text-box><text:p>Inside</text:p></draw:text-box></draw:frame><draw:ellipse draw:style-name="G" text:anchor-type="paragraph" svg:x="4in" svg:y="0.5in" svg:width="1in" svg:height="1in"><text:p>Round</text:p></draw:ellipse></text:p>{TAIL}"#
    );
    let document = read_odt(&odt(&content)).unwrap();
    let bytes = write_docx(&document, &DocxExtras::default()).unwrap();
    // Shapes of Word, not pictures.
    let body = {
        let mut zip = zip::ZipArchive::new(Cursor::new(&bytes)).unwrap();
        let mut xml = String::new();
        std::io::Read::read_to_string(&mut zip.by_name("word/document.xml").unwrap(), &mut xml)
            .unwrap();
        xml
    };
    assert!(body.contains("<wps:cNvSpPr txBox=\"1\"/>"), "{body}");
    assert!(body.contains("<a:prstGeom prst=\"ellipse\">"), "{body}");
    assert!(body.contains("<a:srgbClr val=\"FF0000\"/>"), "{body}");
    assert!(!body.contains("<pic:pic>"), "{body}");
    let back = read_docx(&bytes).unwrap();
    assert_eq!(texts(&back), vec!["Body".to_owned()]);
    let text_box = back
        .objects()
        .iter()
        .find_map(|o| match &o.kind {
            ObjectKind::TextBox(t) => Some((o.clone(), t.clone())),
            _ => None,
        })
        .expect("the text box");
    let text: Vec<String> = text_box.1.paragraphs.iter().map(|p| p.text()).collect();
    assert_eq!(text, vec!["Inside".to_owned()]);
    assert!((text_box.0.frame.width.to_pt() - 144.0).abs() < 0.1);
    // Where it was.
    let before = document
        .objects()
        .iter()
        .find(|o| matches!(o.kind, ObjectKind::TextBox(_)))
        .unwrap();
    assert!(
        (text_box.0.frame.x.to_pt() - before.frame.x.to_pt()).abs() < 0.1
            && (text_box.0.frame.y.to_pt() - before.frame.y.to_pt()).abs() < 0.1,
        "{:?} {:?}",
        text_box.0.frame,
        before.frame
    );
    assert!(text_box.0.style.fill.is_none());
    let ellipse = back
        .objects()
        .iter()
        .find(|o| matches!(o.kind, ObjectKind::Shape(desk_model::Shape::Ellipse)))
        .expect("the ellipse");
    assert_eq!(
        ellipse.style.fill,
        Some(desk_model::Fill::Color(desk_model::Rgba::rgb(255, 0, 0)))
    );
    let stroke = ellipse.style.stroke.expect("its outline");
    assert_eq!(stroke.color, desk_model::Rgba::rgb(0, 0, 255));
    assert!((stroke.width.to_pt() - 2.0).abs() < 0.01);
    let round: Vec<String> = ellipse.paragraphs().map(|p| p.text()).collect();
    assert_eq!(round, vec!["Round".to_owned()]);
}

#[test]
fn w170_shapes_as_word_makes_them_open() {
    let star = w::Drawing {
        content: w::DrawingContent::Shape(Box::new(w::Shape {
            geometry: "star5".to_owned(),
            fill: Some(w::Rgb(0x44, 0x72, 0xC4)),
            line: Some((w::Rgb(0x2F, 0x52, 0x8F), 12_700)),
            // A quarter turn clockwise.
            rotation: 5_400_000,
            insets: w::DEFAULT_INSETS,
            anchor: w::TextAnchor::Middle,
            text: vec![paragraph(vec![text("Star")])],
            ..w::Shape::default()
        })),
        size: (914_400, 914_400),
        name: "Star 1".to_owned(),
        description: String::new(),
        placement: w::Placement::Anchored {
            from: w::AnchorFrom::Page,
            offset: (914_400, 914_400),
            wrap: w::WrapKind::Square,
            behind: false,
            order: 1,
            distance: 0,
        },
    };
    // A preset that Desk has no shape for is a rectangle.
    let mut cloud = star.clone();
    if let w::DrawingContent::Shape(shape) = &mut cloud.content {
        shape.geometry = "cloud".to_owned();
        shape.rotation = 0;
        shape.text.clear();
    }
    // Corners that the shape gives.
    let mut rounded = cloud.clone();
    if let w::DrawingContent::Shape(shape) = &mut rounded.content {
        shape.geometry = "roundRect".to_owned();
        shape.adjust = vec![("adj".to_owned(), 50_000)];
    }
    let word = w::WordDocument {
        body: vec![paragraph(vec![
            text("Text"),
            w::Inline::Run(w::Run {
                props: w::RunProps::default(),
                content: vec![
                    w::RunContent::Drawing(star),
                    w::RunContent::Drawing(cloud),
                    w::RunContent::Drawing(rounded),
                ],
                former: None,
                ruby: None,
            }),
        ])],
        ..w::WordDocument::default()
    };
    let (document, _) = opened(&word);
    let shapes: Vec<&Object> = document
        .objects()
        .iter()
        .filter(|o| matches!(o.kind, ObjectKind::Shape(_)))
        .collect();
    assert_eq!(shapes.len(), 3);
    // Half the shorter side of a frame an inch tall.
    assert!(shapes.iter().any(|o| matches!(
        &o.kind,
        ObjectKind::Shape(desk_model::Shape::RoundedRectangle { radius })
            if (radius.to_pt() - 36.0).abs() < 0.1
    )));
    let star = shapes
        .iter()
        .find(|o| {
            matches!(
                o.kind,
                ObjectKind::Shape(desk_model::Shape::Star {
                    points: 5,
                    inner: 3_820
                })
            )
        })
        .expect("the star");
    // Desk turns the other way.
    assert_eq!(star.rotation, -9_000_i32.rem_euclid(36_000));
    assert!(
        (star.frame.x.to_pt() - 72.0).abs() < 0.1,
        "{:?}",
        star.frame
    );
    assert!(
        (star.frame.y.to_pt() - 72.0).abs() < 0.1,
        "{:?}",
        star.frame
    );
    let words: Vec<String> = star.paragraphs().map(|p| p.text()).collect();
    assert_eq!(words, vec!["Star".to_owned()]);
    assert!(
        shapes
            .iter()
            .any(|o| matches!(o.kind, ObjectKind::Shape(desk_model::Shape::Rectangle)))
    );
}

#[test]
fn w071_paragraphs_from_right_to_left_are_kept() {
    // Paragraphs from right to left, aligned right with the first line
    // and the indent on the right, as LibreOffice writes them: end is the
    // right, and fo:margin-left the indent at the start, on the right.
    // The second inherits its direction from a common style.
    let content = format!(r#"{HEAD}<text:p>left to right</text:p>{TAIL}"#)
        .replace(
            "</office:automatic-styles>",
            r#"<style:style style:name="R" style:family="paragraph"><style:paragraph-properties style:writing-mode="rl-tb" fo:text-align="end" fo:margin-left="0.5in" fo:text-indent="0.25in"/></style:style><style:style style:name="I" style:family="paragraph" style:parent-style-name="Hebrew"><style:paragraph-properties fo:text-align="end" fo:margin-left="0.5in" fo:text-indent="0.25in"/></style:style></office:automatic-styles>"#,
        )
        .replace(
            "<text:p>left to right</text:p>",
            "<text:p>left to right</text:p><text:p text:style-name=\"R\">\u{5e9}\u{5dc}\u{5d5}\u{5dd}</text:p><text:p text:style-name=\"I\">\u{5e9}\u{5dc}\u{5d5}\u{5dd}</text:p>",
        );
    let check = |document: &Document, from: &str| {
        let styles = document.styles();
        let resolved = |index: usize| {
            let p = document.body().get(index).unwrap();
            styles.resolve_paragraph(p.style(), p.attrs())
        };
        assert_eq!(resolved(0).direction, Direction::LeftToRight, "{from}");
        for index in [1, 2] {
            let rtl = resolved(index);
            assert_eq!(rtl.direction, Direction::RightToLeft, "{from} {index}");
            assert_eq!(rtl.alignment, Alignment::Right, "{from} {index}");
            assert_eq!(rtl.right_indent, Length::from_pt(36.0), "{from} {index}");
            assert_eq!(rtl.left_indent, Length::ZERO, "{from} {index}");
            assert_eq!(
                rtl.first_line_indent,
                Length::from_pt(18.0),
                "{from} {index}"
            );
        }
    };
    let styles = r#"<?xml version="1.0" encoding="UTF-8"?>
<office:document-styles xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:style="urn:oasis:names:tc:opendocument:xmlns:style:1.0" office:version="1.3"><office:styles><style:style style:name="Hebrew" style:family="paragraph"><style:paragraph-properties style:writing-mode="rl-tb"/></style:style></office:styles></office:document-styles>"#;
    let mut bytes = Vec::new();
    {
        let mut zip = zip::ZipWriter::new(Cursor::new(&mut bytes));
        let stored = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Stored);
        for (name, part) in [
            ("mimetype", "application/vnd.oasis.opendocument.text"),
            ("content.xml", content.as_str()),
            ("styles.xml", styles),
        ] {
            zip.start_file(name, stored).unwrap();
            zip.write_all(part.as_bytes()).unwrap();
        }
        zip.finish().unwrap();
    }
    let document = read_odt(&bytes).unwrap();
    check(&document, "ODF");
    let written = desk_filters::write_odt(&document).unwrap();
    check(&read_odt(&written).unwrap(), "ODF again");

    // Word reads left as the start of the paragraph, on the right, for its
    // alignment and its indents.
    let docx = write_docx(&document, &DocxExtras::default()).unwrap();
    let mut xml = String::new();
    {
        use std::io::Read;
        let mut zip = zip::ZipArchive::new(Cursor::new(&docx)).unwrap();
        zip.by_name("word/document.xml")
            .unwrap()
            .read_to_string(&mut xml)
            .unwrap();
    }
    assert!(xml.contains("<w:bidi/>"), "{xml}");
    assert!(xml.contains("<w:jc w:val=\"left\"/>"), "{xml}");
    assert!(xml.contains("w:left=\"720\""), "{xml}");
    check(&again(&document), "Word");
}

#[test]
fn b313_the_pin_of_an_object_goes_to_odf_and_word_and_comes_back() {
    use desk_model::{Anchor, CharAttrs, Frame, Length, Object, Pin, Shape};
    let mut editor = desk_model::Editor::new(Document::new_word_processing());
    let start = editor.document().start();
    let text = "Força de água em café e pão";
    let at = u32::try_from("Força de água".len()).unwrap();
    editor
        .edit("Objects", |edit| {
            let end = edit.insert_text(start, "One")?;
            let next = edit.split_paragraph(end)?;
            let end = edit.insert_text(next, text)?;
            let from = desk_model::Position::new(next.paragraph, "Força ".len());
            let underlined = CharAttrs {
                underline: Some(desk_model::LineStyle::Single),
                ..CharAttrs::default()
            };
            edit.set_character_attrs(from, end, &underlined)?;
            let kind = ObjectKind::Shape(Shape::Rectangle);
            let mut object =
                Object::new(edit.new_id(), kind, Frame::from_pt(90.0, 32.0, 30.0, 30.0));
            let down = Length::from_points(20);
            object.anchor = Anchor::Paragraph(next.paragraph, Pin { at, down });
            edit.add_object(object)
        })
        .unwrap();
    let document = editor.document();
    let pinned = |document: &Document| {
        let object = document.objects().iter().next().unwrap();
        let Anchor::Paragraph(paragraph, pin) = object.anchor else {
            panic!("it moves with the text: {:?}", object.anchor);
        };
        let index = document.body().index_of(paragraph).unwrap();
        (index, pin, object.frame)
    };
    let (_, _, frame) = pinned(document);
    let odt = desk_filters::write_odt(document).unwrap();
    let down = Length::from_points(20);
    assert_eq!(
        pinned(&read_odt(&odt).unwrap()),
        (1, Pin { at, down }, frame)
    );

    // Word measures it from the line that it is in.
    let bytes = write_docx(document, &DocxExtras::default()).unwrap();
    let mut zip = zip::ZipArchive::new(Cursor::new(&bytes)).unwrap();
    let mut body = String::new();
    let mut part = zip.by_name("word/document.xml").unwrap();
    std::io::Read::read_to_string(&mut part, &mut body).unwrap();
    assert!(
        body.contains("<wp:positionV relativeFrom=\"line\"><wp:posOffset>152400<"),
        "{body}"
    );
    let back = read_docx(&bytes).unwrap();
    assert_eq!(texts(&back), ["One", text]);
    let (index, pin, frame) = pinned(&back);
    assert_eq!((index, pin.at), (1, at));
    assert!((frame.y - pin.down - Length::from_points(12)).to_pt().abs() < 0.1);
}

/// W113, OBJ-11, B-124 AC-60: a balloon goes to Word as a callout that Word can change, and comes
/// back with its body and the point of its tail where they were, turned or flipped, with
/// the point on any side (B-284).
#[test]
fn b_284_the_tail_of_a_balloon_goes_to_word_and_comes_back() {
    use desk_model::Balloon;
    // The middle of the body and the point of the tail on the page.
    let places = |object: &Object| {
        let ObjectKind::Shape(shape) = &object.kind else {
            panic!("{:?}", object.kind);
        };
        let (w, h) = (object.frame.width.to_pt(), object.frame.height.to_pt());
        let balloon = Balloon::of(shape, w, h).unwrap_or_else(|| panic!("{shape:?}"));
        let (x, y, width, height) = balloon.body;
        let (sin, cos) = (f64::from(object.rotation) / 100.0).to_radians().sin_cos();
        let on_page = |(x, y): (f64, f64)| {
            let flipped = |on: bool, v: f64| if on { -v } else { v };
            let dx = flipped(object.flip_horizontal, x - w / 2.0);
            let dy = flipped(object.flip_vertical, y - h / 2.0);
            (
                object.frame.x.to_pt() + w / 2.0 + dx * cos + dy * sin,
                object.frame.y.to_pt() + h / 2.0 + dy * cos - dx * sin,
            )
        };
        let middle = on_page((x + width / 2.0, y + height / 2.0));
        [
            middle,
            on_page(balloon.tip),
            (width, height),
            (balloon.corner(), 0.0),
        ]
    };
    for (tip, radius, rotation, flips) in [
        ((20.0, 130.0), 12.0, 0, (false, false)),
        ((-60.0, 40.0), 0.0, 0, (false, false)),
        ((150.0, -30.0), 40.0, 3_000, (false, false)),
        ((130.0, 100.0), 5.0, 9_000, (true, false)),
        ((40.0, -25.0), 5.0, 31_500, (true, true)),
    ] {
        let balloon = Balloon {
            radius,
            body: (0.0, 0.0, 120.0, 80.0),
            tip,
            base: 20.0,
        };
        let ((x, y, w, h), shape) = balloon.framed();
        let mut document = Document::new_word_processing();
        document
            .transact("Balloon", |edit| {
                let frame = Frame::from_pt(200.0 + x, 300.0 + y, w, h);
                let mut object =
                    Object::new(edit.new_id(), ObjectKind::Shape(shape.clone()), frame);
                object.rotation = rotation;
                (object.flip_horizontal, object.flip_vertical) = flips;
                object.style.fill = Some(desk_model::Fill::Color(desk_model::Rgba::rgb(0, 0, 99)));
                edit.add_object(object)
            })
            .unwrap();
        let before = places(document.objects().iter().next().unwrap());
        let bytes = write_docx(&document, &DocxExtras::default()).unwrap();
        if let Some(folder) = std::env::var_os("DESK_DOCX_OUT") {
            let name = format!("balloon{rotation}{radius}.docx");
            std::fs::write(std::path::Path::new(&folder).join(name), &bytes).unwrap();
        }
        let read = read_docx(&bytes).unwrap();
        let after = places(read.objects().iter().next().expect("the balloon"));
        for (a, b) in before.into_iter().zip(after) {
            assert!(
                (a.0 - b.0).abs() < 0.1 && (a.1 - b.1).abs() < 0.1,
                "{tip:?} {rotation}: {before:?} {after:?}"
            );
        }
    }
}

/// W113, B-124 AC-60: the callouts that Word makes open with the tail where it points, an oval one as
/// the roundest balloon, and a shape flipped in Word opens flipped (B-284).
#[test]
fn b_284_the_callouts_of_word_open_with_their_tail() {
    use desk_model::Balloon;
    let open = |geometry: &str, adjust: &[(&str, i64)], (across, down): (bool, bool)| {
        let shape = w::Shape {
            geometry: geometry.to_owned(),
            adjust: adjust.iter().map(|(n, v)| ((*n).to_owned(), *v)).collect(),
            flip_horizontal: across,
            flip_vertical: down,
            ..w::Shape::default()
        };
        let drawing = w::Drawing {
            content: w::DrawingContent::Shape(Box::new(shape)),
            size: (100 * 12_700, 40 * 12_700),
            name: String::new(),
            description: String::new(),
            placement: w::Placement::Anchored {
                from: w::AnchorFrom::Page,
                offset: (200 * 12_700, 300 * 12_700),
                wrap: w::WrapKind::Square,
                behind: false,
                order: 1,
                distance: 0,
            },
        };
        let (document, _) = opened(&w::WordDocument {
            body: vec![paragraph(vec![w::Inline::Run(w::Run {
                content: vec![w::RunContent::Drawing(drawing)],
                ..w::Run::default()
            })])],
            ..w::WordDocument::default()
        });
        document.objects().iter().next().unwrap().clone()
    };
    let callout = |geometry: &str, adjust: &[(&str, i64)], flips| {
        let object = open(geometry, adjust, flips);
        let ObjectKind::Shape(shape) = &object.kind else {
            panic!("{:?}", object.kind);
        };
        let frame = object.frame;
        let balloon = Balloon::of(shape, frame.width.to_pt(), frame.height.to_pt()).unwrap();
        let (x, y) = (frame.x.to_pt(), frame.y.to_pt());
        let places = [
            x + balloon.body.0,
            y + balloon.body.1,
            x + balloon.tip.0,
            y + balloon.tip.1,
            balloon.corner(),
        ];
        assert!(!object.flip_horizontal && !object.flip_vertical);
        places.map(|v| v.round())
    };
    // The tail of a new callout of Word is below, at the left.
    let new = callout("wedgeRectCallout", &[], (false, false));
    assert_eq!(new, [200.0, 300.0, 229.0, 345.0, 0.0]);
    let flipped = callout("wedgeRoundRectCallout", &[("adj3", 25_000)], (true, true));
    assert_eq!(flipped, [200.0, 300.0, 271.0, 295.0, 10.0]);
    let set = [("adj1", 100_000), ("adj2", 0)];
    let oval = callout("wedgeEllipseCallout", &set, (false, false));
    assert_eq!(oval, [200.0, 300.0, 350.0, 320.0, 20.0]);
    // No number of a file makes a frame without end.
    let far = callout("wedgeRectCallout", &[("adj1", i64::MAX)], (false, false));
    assert_eq!(far, [200.0, 300.0, 1250.0, 345.0, 0.0]);

    let triangle = open("triangle", &[], (false, true));
    assert!(triangle.flip_vertical && !triangle.flip_horizontal);
}

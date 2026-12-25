// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Lists in the texts of the three kinds of file: those of boxes, shapes,
//! captions, headers and footers (S092, T141).

use std::sync::Arc;

use desk_filters::{
    read_odp, read_ods, read_odt, write_odp_with_thumbnail, write_ods_with_thumbnail, write_odt,
};
use desk_model::table::Content;
use desk_model::{
    Anchor, Caption, Captions, Document, Editor, Frame, Length, ListLabel, ListLevel, ListStyle,
    MarginField, MarginKind, MarginPages, MarginPlace, NumberFormat, Object, ObjectKind, Op,
    ParaAttrs, Paragraph, Picture, RichText, Run, Shape, StyleFamily, StyleId, Table, TextBox,
};
use desk_odf as odf;

fn pixel() -> Picture {
    let mut bytes = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut bytes, 1, 1);
        encoder.set_color(png::ColorType::Rgba);
        let mut writer = encoder.write_header().unwrap();
        writer.write_image_data(&[200, 20, 30, 255]).unwrap();
    }
    Picture::from_png(bytes).unwrap()
}

/// Keeps a written file for ci/validate-odf.sh, which validates it against
/// the schemas of ODF.
fn keep(name: &str, bytes: &[u8]) {
    if let Some(dir) = std::env::var_os("DESK_ODF_OUT") {
        std::fs::write(std::path::Path::new(&dir).join(name), bytes).unwrap();
    }
}

/// A part of a written file.
fn part(bytes: &[u8], name: &str) -> String {
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
    std::io::read_to_string(zip.by_name(name).unwrap()).unwrap()
}

/// The list style of a name.
fn list(document: &Document, name: &str) -> StyleId {
    let found = document.styles().by_name(StyleFamily::List, name);
    found.unwrap_or_else(|| panic!("no {name}")).id()
}

/// A text with an item of each kind that a list has.
fn text(document: &mut Document) -> Vec<Paragraph> {
    let body = document.styles().default_paragraph();
    let numbered = list(document, "Numbered");
    let first = document.styles().list(numbered).unwrap().levels[0].clone();
    let item = |name: &str| ParaAttrs {
        list_style: Some(Some(list(document, name))),
        ..ParaAttrs::default()
    };
    let own = |level: ListLevel| ParaAttrs {
        list_override: Some(Some(Arc::new(level))),
        ..item("Numbered")
    };
    let all = [
        ("one", item("Numbered")),
        (
            "under one",
            ParaAttrs {
                list_level: Some(1),
                ..item("Numbered")
            },
        ),
        // Its label is off, and its indents stay.
        (
            "beside",
            own(ListLevel {
                label: ListLabel::None,
                ..first.clone()
            }),
        ),
        (
            "tiered",
            own(ListLevel {
                label: ListLabel::Number {
                    format: NumberFormat::Decimal,
                    prefix: "".into(),
                    suffix: ".".into(),
                    tiered: true,
                },
                ..first
            }),
        ),
        ("a picture", item("Image")),
        ("a note", item("Note Taking")),
        ("plain", ParaAttrs::default()),
        // The numbers go on, and then start again.
        ("three", item("Numbered")),
        (
            "nine",
            ParaAttrs {
                list_start: Some(Some(9)),
                ..item("Numbered")
            },
        ),
        // Only the indents of a list.
        (
            "indented",
            ParaAttrs {
                list_override: Some(Some(Arc::new(ListLevel {
                    label_indent: Length::from_points(30),
                    text_indent: Length::from_points(12),
                    ..ListLevel::default()
                }))),
                ..item("None")
            },
        ),
    ];
    all.map(|(text, attrs)| {
        Paragraph::from_runs(document.new_id(), body, attrs, vec![Run::new(text)]).unwrap()
    })
    .into()
}

/// What each paragraph of a text shows of its lists.
fn shown(document: &Document, paragraphs: &[Paragraph]) -> Vec<String> {
    let styles = document.styles();
    let items = styles.list_items(paragraphs);
    let of = paragraphs.iter().zip(items);
    of.map(|(p, item)| {
        let item = item.map(|item| {
            let style = styles.get(item.style).unwrap().name().to_owned();
            (item.label, item.level, style, item.definition)
        });
        format!("{}: {item:?} {:?}", p.text(), p.attrs().list_start)
    })
    .collect()
}

/// The texts of the objects of a document, in order.
fn texts(document: &Document) -> Vec<Vec<String>> {
    fn add(document: &Document, object: &Object, out: &mut Vec<Vec<String>>) {
        if let Some(text) = object.text_box() {
            out.push(shown(document, &text.paragraphs));
        }
        if let Some(captions) = &object.captions {
            out.push(shown(document, &captions.title.paragraphs));
            out.push(shown(document, &captions.caption.paragraphs));
        }
        if let ObjectKind::Group(members) = &object.kind {
            for member in members.iter() {
                add(document, member, out);
            }
        }
        if let ObjectKind::Table(table) = &object.kind
            && let Content::Text(text) = &table.cell(1, 1).content
        {
            out.push(shown(document, &text.paragraphs()));
        }
    }
    let mut out = Vec::new();
    for object in document.objects().iter() {
        add(document, object, &mut out);
    }
    out
}

/// The document with a box, a shape with a title and a caption off, a group
/// of a box, and a table with a cell (B-317-text-of-cells AC-17), each with
/// [`text`].
fn with_lists(mut document: Document, anchor: Anchor) -> Document {
    document.add_list_styles(Some(&pixel()));
    let none = document.new_id();
    document.put_style(ListStyle::none(none, "None")).unwrap();
    let frame = |y: f64| Frame::from_pt(40.0, y, 200.0, 150.0);
    let object = |document: &mut Document, kind: ObjectKind, y: f64| {
        let mut object = Object::new(document.new_id(), kind, frame(y));
        object.anchor = anchor;
        object
    };
    let inside = |document: &mut Document| {
        let text = text(document);
        TextBox::new(text.into(), Length::from_points(4))
    };
    let first = inside(&mut document);
    let first = object(&mut document, ObjectKind::TextBox(first), 20.0);
    let shape = ObjectKind::Shape(Shape::Rectangle);
    let mut shape = object(&mut document, shape, 200.0);
    shape.text = Some(TextBox::in_shape(text(&mut document).into()));
    shape.captions = Some(Arc::new(Captions {
        title: Caption {
            shown: true,
            paragraphs: text(&mut document).into(),
        },
        caption: Caption {
            shown: false,
            paragraphs: text(&mut document).into(),
        },
        ..Captions::default()
    }));
    let member = inside(&mut document);
    let member = object(&mut document, ObjectKind::TextBox(member), 400.0);
    let group = ObjectKind::Group(vec![member].into());
    let group = object(&mut document, group, 400.0);
    let mut table = Table::new(2, 2);
    let cell = RichText::from_paragraphs(text(&mut document));
    table.set_content(1, 1, Content::Text(cell));
    let table = object(&mut document, ObjectKind::Table(Arc::new(table)), 560.0);
    let mut editor = Editor::new(document);
    editor
        .edit("Objects", |edit| {
            for object in [first, shape, group, table] {
                edit.add_object(object)?;
            }
            Ok(())
        })
        .unwrap();
    editor.document().clone()
}

#[test]
fn s092_t141_the_lists_of_every_text_come_back() {
    let sheets = Document::new_spreadsheet("Sheet", "Table");
    let sheet = sheets.sheets().unwrap()[0].id;
    let mut pages = with_lists(Document::new_word_processing(), Anchor::Page(0));
    let header = MarginPlace::new(MarginKind::Header, MarginPages::Default);
    let fields = [MarginField::Left, MarginField::Centre, MarginField::Right];
    for field in fields {
        let paragraphs = text(&mut pages);
        pages
            .apply(Op::SetHeaderFooter {
                section: None,
                place: header.with_field(field),
                paragraphs,
            })
            .unwrap();
    }
    let slides = with_lists(Document::new_presentation(), Anchor::Page(0));
    let sheets = with_lists(sheets, Anchor::Sheet(sheet));
    type Write = fn(&Document) -> Vec<u8>;
    type Read = fn(&[u8]) -> Document;
    let kinds: [(&str, Document, Write, Read); 3] = [
        (
            "filters-lists-of-boxes.odt",
            pages,
            |d| write_odt(d).unwrap(),
            |b| read_odt(b).unwrap(),
        ),
        (
            "filters-lists-of-boxes.odp",
            slides,
            |d| write_odp_with_thumbnail(d, None).unwrap(),
            |b| read_odp(b).unwrap(),
        ),
        (
            "filters-lists-of-boxes.ods",
            sheets,
            |d| write_ods_with_thumbnail(d, None).unwrap(),
            |b| read_ods(b, "Sheet", "Table").unwrap(),
        ),
    ];
    let names = |d: &Document| -> Vec<String> {
        let mut names: Vec<_> = d
            .styles()
            .iter()
            .filter(|s| s.family() == StyleFamily::List)
            .map(|s| s.name().to_owned())
            .collect();
        names.sort();
        names
    };
    for (name, document, write, read) in kinds {
        let expected = texts(&document);
        assert_eq!(expected.len(), 6, "{name}");
        assert!(expected[0][0].starts_with(r#"one: Some(("1.", 0, "Numbered""#));
        assert!(expected[0][2].starts_with(r#"beside: Some(("", 0, "Numbered""#));
        assert!(expected[0][8].starts_with(r#"nine: Some(("9.", 0, "Numbered""#));
        let bytes = write(&document);
        keep(name, &bytes);
        let once = read(&bytes);
        let twice = read(&write(&once));
        for again in [&once, &twice] {
            assert_eq!(texts(again), expected, "{name}");
            // No style is made for the items with levels of their own.
            assert_eq!(names(again), names(&document), "{name}");
            for field in fields {
                let field = header.with_field(field);
                assert_eq!(
                    shown(again, again.headers_footers().get(field)),
                    shown(&document, document.headers_footers().get(field)),
                    "{name}"
                );
            }
        }
    }
}

/// B-125 (AC-86), S092: LibreOffice shows the labels of a list on a slide only
/// by an automatic list style, so each text names a copy of its list style, and
/// reading gives it the style back.
#[test]
fn s092_the_lists_of_slides_name_copies_of_their_styles() {
    let mut document = Document::new_presentation();
    document.add_list_styles(None);
    let styles = document.styles();
    let list = styles.by_name(StyleFamily::List, "Numbered").unwrap().id();
    let levels = styles.list(list).unwrap().levels.clone();
    // One with the same levels, and the name of a copy.
    let twin = document.new_id();
    let style = ListStyle {
        id: twin,
        name: "LO1".into(),
        shortcut: None,
        levels,
    };
    document.put_style(style).unwrap();
    let normal = document.styles().default_paragraph();
    let paragraphs = [list, twin].map(|list| {
        let attrs = ParaAttrs {
            list_style: Some(Some(list)),
            ..ParaAttrs::default()
        };
        Paragraph::from_runs(document.new_id(), normal, attrs, [Run::new("item")]).unwrap()
    });
    let boxed = ObjectKind::TextBox(TextBox::new(Arc::from(paragraphs), Length::ZERO));
    let id = document.new_id();
    let mut object = Object::new(id, boxed, Frame::from_pt(20.0, 20.0, 200.0, 200.0));
    object.anchor = Anchor::Page(0);
    let mut editor = Editor::new(document);
    editor.edit("Box", |edit| edit.add_object(object)).unwrap();
    let document = editor.document();

    let bytes = write_odp_with_thumbnail(document, None).unwrap();
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(&bytes)).unwrap();
    let content = zip.by_name("content.xml").unwrap();
    let content = std::io::read_to_string(content).unwrap();
    let automatic = content.split("</office:automatic-styles>").next().unwrap();
    for list in content.split("<text:list ").skip(1) {
        let name = list.split("text:style-name=\"").nth(1).unwrap();
        let name = name.split('"').next().unwrap();
        let style = format!("<text:list-style style:name=\"{name}\"");
        assert!(automatic.contains(&style), "{name}: {automatic}");
    }
    let expected = texts(document);
    assert!(expected[0][0].contains("Numbered") && expected[0][1].contains("LO1"));
    assert_eq!(texts(&read_odp(&bytes).unwrap()), expected);
}

#[test]
fn b125_lists_an_item_with_no_label_keeps_its_indents_in_word() {
    let mut document = Document::new_word_processing();
    document.add_list_styles(Some(&pixel()));
    let none = document.new_id();
    document.put_style(ListStyle::none(none, "None")).unwrap();
    let paragraphs = text(&mut document);
    let first = document.start().paragraph;
    for (index, paragraph) in paragraphs.into_iter().enumerate() {
        document
            .apply(Op::InsertParagraph { index, paragraph })
            .unwrap();
    }
    document
        .apply(Op::RemoveParagraph { paragraph: first })
        .unwrap();
    let bytes = desk_filters::write_docx(&document, &Default::default()).unwrap();
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
    let mut body = String::new();
    let mut part = zip.by_name("word/document.xml").unwrap();
    std::io::Read::read_to_string(&mut part, &mut body).unwrap();
    let of = |text: &str| {
        let mut paragraphs = body.split("<w:p>");
        let found = paragraphs.find(|p| p.contains(&format!(">{text}<")));
        found.unwrap_or_else(|| panic!("no {text} in {body}"))
    };
    assert!(of("one").contains("<w:numPr>"));
    // 18 points, where the text of the items starts, and 30 and 12.
    for (text, left) in [("beside", 360), ("indented", 840)] {
        let paragraph = of(text);
        assert!(!paragraph.contains("<w:numPr>"), "{paragraph}");
        let indent = format!(r#"<w:ind w:left="{left}""#);
        assert!(paragraph.contains(&indent), "{paragraph}");
    }
    assert!(!of("plain").contains("<w:ind"));
}

/// The namespaces of the files below.
const NAMES: &str = r#"xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:style="urn:oasis:names:tc:opendocument:xmlns:style:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" xmlns:draw="urn:oasis:names:tc:opendocument:xmlns:drawing:1.0" xmlns:svg="urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0""#;

#[test]
fn s092_the_lists_in_a_box_of_another_program_are_read() {
    // LibreOffice Impress writes the points of a slide as nested lists
    // in a box or a shape. Their text was lost.
    let points = r#"<text:p>Points</text:p><text:list text:style-name="L1"><text:list-item><text:p>One</text:p><text:list><text:list-item><text:p>Two</text:p></text:list-item></text:list></text:list-item></text:list>"#;
    let content = format!(
        r#"<office:document-content {NAMES}><office:automatic-styles><text:list-style style:name="L1"><text:list-level-style-bullet text:level="1" text:bullet-char="●"/><text:list-level-style-bullet text:level="2" text:bullet-char="–"/></text:list-style></office:automatic-styles>
<office:body><office:presentation><draw:page draw:name="page1" draw:master-page-name="Default">
<draw:frame svg:width="10cm" svg:height="5cm" svg:x="1cm" svg:y="1cm"><draw:text-box>{points}</draw:text-box></draw:frame>
<draw:rect svg:width="10cm" svg:height="5cm" svg:x="1cm" svg:y="8cm">{points}</draw:rect>
</draw:page></office:presentation></office:body></office:document-content>"#
    );
    let source = odf::read_streams(&content, None, None).unwrap();
    let document = desk_filters::odt::import_presentation(&source).unwrap();
    let texts = texts(&document);
    assert_eq!(texts.len(), 2);
    for text in texts {
        assert_eq!(text.len(), 3);
        assert!(text[0].starts_with("Points: None"), "{text:?}");
        assert!(text[1].starts_with(r#"One: Some(("●", 0"#), "{text:?}");
        assert!(text[2].starts_with(r#"Two: Some(("–", 1"#), "{text:?}");
    }
}

#[test]
fn t141_a_list_of_a_header_takes_the_style_of_its_own_file() {
    // The automatic styles of content.xml and those of styles.xml are
    // apart, and LibreOffice names both L1.
    let style = |bullet: &str| {
        format!(
            r#"<office:automatic-styles><text:list-style style:name="L1"><text:list-level-style-bullet text:level="1" text:bullet-char="{bullet}"/></text:list-style></office:automatic-styles>"#
        )
    };
    let item = |text: &str| {
        format!(
            r#"<text:list text:style-name="L1"><text:list-item><text:p>{text}</text:p></text:list-item></text:list>"#
        )
    };
    let content = format!(
        r#"<office:document-content {NAMES}>{}<office:body><office:text>{}</office:text></office:body></office:document-content>"#,
        style("•"),
        item("body")
    );
    let styles = format!(
        r#"<office:document-styles {NAMES}>{}<office:master-styles><style:master-page style:name="Standard"><style:header>{}</style:header></style:master-page></office:master-styles></office:document-styles>"#,
        style("→"),
        item("header")
    );
    let source = odf::read_streams(&content, Some(&styles), None).unwrap();
    let document = desk_filters::odt::import(&source).unwrap();
    let body: Vec<Paragraph> = document.body().iter().cloned().collect();
    assert!(shown(&document, &body)[0].starts_with(r#"body: Some(("•", 0"#));
    let header = MarginPlace::new(MarginKind::Header, MarginPages::Default);
    let header = shown(&document, document.headers_footers().get(header));
    assert!(
        header[0].starts_with(r#"header: Some(("→", 0"#),
        "{header:?}"
    );
}

/// PXV-45: the sequences of Chinese, Japanese and Korean go through the files
/// of ODF and of Word by the names that LibreOffice and Word give them.
#[test]
fn pxv_45_the_numbers_of_east_asia_survive_odf_and_word() {
    use NumberFormat::*;
    const FORMATS: [(NumberFormat, &str, &str); 13] = [
        (LowerAlpha, "a", "lowerLetter"),
        (Circled, "①, ②, ③, ...", "decimalEnclosedCircle"),
        (Counting, "一, 二, 三, ...", "chineseCountingThousand"),
        (
            SimplifiedFormal,
            "壹, 贰, 叁, ...",
            "chineseLegalSimplified",
        ),
        (
            TraditionalFormal,
            "壹, 貳, 參, ...",
            "ideographLegalTraditional",
        ),
        (JapaneseFormal, "壱, 弐, 参, ...", "japaneseLegal"),
        (Stems, "甲, 乙, 丙, ...", "ideographTraditional"),
        (Branches, "子, 丑, 寅, ...", "ideographZodiac"),
        (Katakana, "ア, イ, ウ, ...", "aiueoFullWidth"),
        (Iroha, "イ, ロ, ハ, ...", "irohaFullWidth"),
        (Hangul, "가, 나, 다, ...", "ganada"),
        (Consonants, "ㄱ, ㄴ, ㄷ, ...", "chosung"),
        (Korean, "일, 이, 삼, ...", "koreanCounting"),
    ];
    let mut document = Document::new_word_processing();
    document.add_list_styles(None);
    let body = document.styles().default_paragraph();
    let numbered = list(&document, "Numbered");
    let first = document.styles().list(numbered).unwrap().levels[0].clone();
    let paragraphs = FORMATS.map(|(format, ..)| {
        let level = ListLevel {
            label: ListLabel::number(format, "、"),
            ..first.clone()
        };
        let attrs = ParaAttrs {
            list_style: Some(Some(numbered)),
            list_override: Some(Some(Arc::new(level))),
            list_start: Some(Some(3)),
            ..ParaAttrs::default()
        };
        Paragraph::from_runs(document.new_id(), body, attrs, vec![Run::new("text")]).unwrap()
    });
    let mut editor = Editor::new(document);
    editor
        .edit("Text", |edit| {
            for (index, paragraph) in paragraphs.into_iter().enumerate() {
                edit.apply(Op::InsertParagraph { index, paragraph })?;
            }
            Ok(())
        })
        .unwrap();
    let document = editor.document();
    let labels = |document: &Document| {
        let body: Vec<Paragraph> = document.body().iter().cloned().collect();
        let items = document.styles().list_items(&body);
        let items = items.into_iter().flatten();
        items.map(|item| item.label.to_string()).collect::<Vec<_>>()
    };
    let expected = FORMATS.map(|(format, ..)| format!("{}、", format.write(3)));
    assert_eq!(labels(document), expected);
    let odt = write_odt(document).unwrap();
    keep("pxv45-numbers.odt", &odt);
    assert_eq!(labels(&read_odt(&odt).unwrap()), expected);
    let docx = desk_filters::write_docx(document, &Default::default()).unwrap();
    keep("pxv45-numbers.docx", &docx);
    assert_eq!(labels(&desk_filters::read_docx(&docx).unwrap()), expected);
    let (content, numbering) = (part(&odt, "content.xml"), part(&docx, "word/numbering.xml"));
    for (format, odf, word) in FORMATS {
        let odf = format!("style:num-format=\"{odf}\"");
        assert!(content.contains(&odf), "{format:?}: {content}");
        let word = format!("w:numFmt w:val=\"{word}\"");
        assert!(numbering.contains(&word), "{format:?}: {numbering}");
    }
    // The numbers of pages keep theirs too, though no menu gives them one.
    for (format, ..) in FORMATS {
        editor
            .edit("Setup", |edit| {
                let mut setup = *edit.document().page_setup();
                setup.section.number_format = format;
                edit.set_page_setup(setup)
            })
            .unwrap();
        let of = |document: Document| document.page_setup().section.number_format;
        let odt = write_odt(editor.document()).unwrap();
        assert_eq!(of(read_odt(&odt).unwrap()), format);
        let docx = desk_filters::write_docx(editor.document(), &Default::default()).unwrap();
        assert_eq!(of(desk_filters::read_docx(&docx).unwrap()), format);
    }
    // One that Desk does not know counts with digits, as in LibreOffice.
    let other = content.replace("子, 丑, 寅, ...", "๑, ๒, ๓, ...");
    let source = odf::read_streams(&other, Some(&part(&odt, "styles.xml")), None).unwrap();
    let read = labels(&desk_filters::odt::import(&source).unwrap());
    assert_eq!((&*read[6], &*read[7], &*read[8]), ("丙、", "3、", "ウ、"));
}

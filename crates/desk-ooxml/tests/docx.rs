// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: MPL-2.0

//! The packages that the writer makes: their parts, each well formed, and
//! what they hold.

use std::io::{Cursor, Read};

use desk_ooxml::chart::{Fill, GradientWay, OPAQUE};
use desk_ooxml::*;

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

/// Reads an XML part to its end, which fails when it is not well formed.
fn well_formed(name: &str, xml: &str) {
    let mut reader = quick_xml::Reader::from_str(xml);
    let mut depth = 0i32;
    loop {
        match reader.read_event() {
            Ok(quick_xml::events::Event::Start(_)) => depth += 1,
            Ok(quick_xml::events::Event::End(_)) => depth -= 1,
            Ok(quick_xml::events::Event::Eof) => break,
            Ok(_) => {}
            Err(error) => panic!("{name}: {error}"),
        }
    }
    assert_eq!(depth, 0, "{name}");
}

fn text(props: RunProps, text: &str) -> Inline {
    Inline::Run(Run::text(props, text))
}

fn paragraph(content: Vec<Inline>) -> Block {
    Block::Paragraph(Paragraph {
        content,
        ..Paragraph::default()
    })
}

fn sample() -> WordDocument {
    let change = Revision {
        id: 7,
        author: "Ana".into(),
        date: Some("2026-11-28T21:06:00".into()),
    };
    let bold = RunProps {
        bold: Some(true),
        size: Some(28),
        color: Some(Rgb(0x12, 0x34, 0x56)),
        font: Some("Liberation Serif".into()),
        ..RunProps::default()
    };
    let picture = Drawing {
        content: DrawingContent::Picture {
            media: 0,
            name: Some("photo.png".into()),
        },
        size: (12_700 * 72, 12_700 * 36),
        name: "Picture 1".into(),
        description: "A dot".into(),
        placement: Placement::Inline,
    };
    let floating = Drawing {
        placement: Placement::Anchored {
            from: AnchorFrom::Page,
            offset: (12_700 * 100, 12_700 * 200),
            wrap: WrapKind::Square,
            behind: false,
            order: 2,
            distance: 12_700 * 6,
        },
        ..picture.clone()
    };
    WordDocument {
        body: vec![
            Block::Paragraph(Paragraph {
                props: ParaProps {
                    style: Some("Heading1".into()),
                    alignment: Some(Justification::Center),
                    ..ParaProps::default()
                },
                content: vec![
                    Inline::BookmarkStart {
                        id: 1,
                        name: "top".into(),
                    },
                    text(bold, "Title & <more>"),
                    Inline::BookmarkEnd { id: 1 },
                ],
                ..Paragraph::default()
            }),
            paragraph(vec![
                Inline::CommentStart(1),
                text(RunProps::default(), "Commented"),
                Inline::CommentEnd(1),
                Inline::Run(Run {
                    content: vec![RunContent::CommentReference(1)],
                    ..Run::default()
                }),
                Inline::Hyperlink {
                    target: LinkTarget::External("https://example.org/?a=1&b=2".into()),
                    content: vec![text(RunProps::default(), "a link")],
                },
                Inline::Hyperlink {
                    target: LinkTarget::Bookmark("top".into()),
                    content: vec![text(RunProps::default(), "back")],
                },
                Inline::Inserted {
                    change: change.clone(),
                    content: vec![text(RunProps::default(), "added")],
                },
                Inline::Deleted {
                    change: Revision {
                        id: 8,
                        ..change.clone()
                    },
                    content: vec![text(RunProps::default(), "gone")],
                },
                Inline::Run(Run {
                    content: vec![
                        RunContent::Tab,
                        RunContent::Break(BreakKind::Line),
                        RunContent::FootnoteReference(1),
                        RunContent::Drawing(picture.clone()),
                        RunContent::Drawing(floating),
                    ],
                    ..Run::default()
                }),
                Inline::Field {
                    instruction: "PAGE".into(),
                    shown: vec![Run::text(RunProps::default(), "1")],
                },
            ]),
            Block::Table(Table {
                grid: vec![1440, 1440],
                rows: vec![Row {
                    height: Some(400),
                    exact: false,
                    header: true,
                    cells: vec![
                        Cell {
                            width: 1440,
                            span: 1,
                            content: vec![paragraph(vec![text(RunProps::default(), "A1")])],
                            ..Cell::default()
                        },
                        Cell {
                            width: 1440,
                            span: 1,
                            shading: Some(Rgb(255, 0, 0)),
                            ..Cell::default()
                        },
                    ],
                }],
                ..Table::default()
            }),
            Block::Paragraph(Paragraph {
                props: ParaProps {
                    numbering: Some((1, 0)),
                    ..ParaProps::default()
                },
                content: vec![text(RunProps::default(), "item")],
                section: Some(Section::default()),
                ..Paragraph::default()
            }),
        ],
        section: Section {
            landscape: true,
            page: (15_840, 12_240),
            headers: vec![(HeaderKind::Default, 0)],
            footers: vec![(HeaderKind::Default, 0)],
            ..Section::default()
        },
        styles: vec![Style {
            id: "Heading1".into(),
            name: "heading 1".into(),
            kind: StyleKind::Paragraph,
            based_on: None,
            next: None,
            default: false,
            paragraph: ParaProps::default(),
            run: RunProps {
                bold: Some(true),
                ..RunProps::default()
            },
        }],
        abstract_nums: vec![AbstractNum {
            name: Some("Bullet".into()),
            levels: vec![Level {
                start: 1,
                format: NumFormat::Bullet,
                text: "•".into(),
                suffix: LevelSuffix::Tab,
                left: 720,
                hanging: 360,
                run: RunProps::default(),
            }],
        }],
        nums: vec![Num {
            abstract_num: 0,
            restarts: vec![(0, 3)],
            levels: Vec::new(),
        }],
        headers: vec![vec![paragraph(vec![Inline::Run(Run {
            content: vec![RunContent::Drawing(picture)],
            ..Run::default()
        })])]],
        footers: vec![vec![paragraph(vec![Inline::Field {
            instruction: "PAGE".into(),
            shown: vec![Run::text(RunProps::default(), "1")],
        }])]],
        footnotes: vec![Note {
            id: 1,
            content: vec![paragraph(vec![
                Inline::Run(Run {
                    content: vec![RunContent::NoteNumber],
                    ..Run::default()
                }),
                text(RunProps::default(), " A note"),
            ])],
        }],
        comments: vec![
            Comment {
                id: 1,
                author: "Ana".into(),
                initials: "A".into(),
                date: Some("not a date".into()),
                content: vec![Paragraph {
                    content: vec![text(RunProps::default(), "Check")],
                    ..Paragraph::default()
                }],
                parent: None,
            },
            Comment {
                id: 2,
                author: "Bia".into(),
                initials: "B".into(),
                date: Some("2026-11-28T21:06:00Z".into()),
                content: vec![Paragraph {
                    content: vec![text(RunProps::default(), "Done")],
                    ..Paragraph::default()
                }],
                parent: Some(1),
            },
        ],
        media: vec![Media {
            extension: "png",
            content_type: "image/png",
            data: (*b"\x89PNG").into(),
        }],
        properties: CoreProperties {
            title: "A test".into(),
            creator: "Ana".into(),
            ..CoreProperties::default()
        },
        ..WordDocument::default()
    }
}

#[test]
fn w172_every_part_is_well_formed_and_named() {
    let bytes = write_docx(&sample()).unwrap();
    let parts = parts(&bytes);
    assert_eq!(parts[0].0, "[Content_Types].xml");
    for (name, xml) in &parts {
        if name.ends_with(".xml") || name.ends_with(".rels") {
            well_formed(name, xml);
        }
    }
    let types = part(&parts, "[Content_Types].xml");
    for name in [
        "/word/document.xml",
        "/word/styles.xml",
        "/word/numbering.xml",
        "/word/footnotes.xml",
        "/word/endnotes.xml",
        "/word/comments.xml",
        "/word/commentsExtended.xml",
        "/word/header1.xml",
        "/word/footer1.xml",
        "/docProps/core.xml",
    ] {
        assert!(types.contains(&format!("PartName=\"{name}\"")), "{name}");
    }
    assert!(types.contains("Extension=\"png\""));
    let rels = part(&parts, "word/_rels/document.xml.rels");
    assert!(rels.contains("Target=\"https://example.org/?a=1&amp;b=2\" TargetMode=\"External\""));
    assert!(rels.contains("Target=\"media/image1.png\""));
    assert!(rels.contains("Target=\"header1.xml\""));
    // A header with a picture has relationships of its own.
    assert!(part(&parts, "word/_rels/header1.xml.rels").contains("media/image1.png"));
    assert!(parts.iter().any(|(n, _)| n == "word/media/image1.png"));
}

#[test]
fn w172_the_body_holds_text_changes_and_marks() {
    let parts = parts(&write_docx(&sample()).unwrap());
    let body = part(&parts, "word/document.xml");
    for expected in [
        "<w:t xml:space=\"preserve\">Title &amp; &lt;more&gt;</w:t>",
        "<w:rFonts w:ascii=\"Liberation Serif\"",
        "<w:b/><w:bCs/>",
        "<w:color w:val=\"123456\"/>",
        "<w:sz w:val=\"28\"/>",
        "<w:jc w:val=\"center\"/>",
        "<w:bookmarkStart w:id=\"1\" w:name=\"top\"/>",
        "<w:commentRangeStart w:id=\"1\"/>",
        "<w:commentReference w:id=\"1\"/>",
        "<w:hyperlink w:anchor=\"top\">",
        "<w:ins w:id=\"7\" w:author=\"Ana\" w:date=\"2026-11-28T21:06:00\">",
        "<w:delText xml:space=\"preserve\">gone</w:delText>",
        "<w:footnoteReference w:id=\"1\"/>",
        "<wp:inline",
        "<wp:anchor",
        "<wp:wrapSquare wrapText=\"bothSides\"/>",
        "<w:instrText xml:space=\"preserve\"> PAGE </w:instrText>",
        "<w:tblHeader/>",
        "<w:shd w:val=\"clear\" w:color=\"auto\" w:fill=\"FF0000\"/>",
        "<w:numPr><w:ilvl w:val=\"0\"/><w:numId w:val=\"1\"/></w:numPr>",
        "<w:pgSz w:w=\"15840\" w:h=\"12240\" w:orient=\"landscape\"/>",
        "<w:headerReference w:type=\"default\"",
    ] {
        assert!(body.contains(expected), "{expected}\n{body}");
    }
    // A cell with no text still has a paragraph.
    assert!(body.contains("</w:tcPr><w:p/></w:tc>"), "{body}");
    // The section of a paragraph is in its properties.
    assert!(
        body.contains("<w:sectPr><w:type w:val=\"nextPage\"/>"),
        "{body}"
    );
    // Drawings have identifiers of their own across the parts.
    let ids: Vec<_> = body.match_indices("<wp:docPr id=\"").collect();
    assert_eq!(ids.len(), 2);
}

#[test]
fn w172_comments_reply_and_dates_are_checked() {
    let parts = parts(&write_docx(&sample()).unwrap());
    let comments = part(&parts, "word/comments.xml");
    // A date that is not one of xsd:dateTime is left out, as Word refuses it.
    assert!(comments.contains("<w:comment w:id=\"1\" w:author=\"Ana\" w:initials=\"A\">"));
    assert!(comments.contains("w:date=\"2026-11-28T21:06:00Z\""));
    assert!(comments.contains("<w:p w14:paraId=\"00000001\">"));
    let extended = part(&parts, "word/commentsExtended.xml");
    assert!(extended.contains("w15:paraId=\"00000002\" w15:paraIdParent=\"00000001\""));
    let notes = part(&parts, "word/footnotes.xml");
    assert!(notes.contains("w:type=\"separator\" w:id=\"-1\""));
    assert!(notes.contains("<w:footnote w:id=\"1\"><w:p><w:r><w:footnoteRef/></w:r>"));
    let numbering = part(&parts, "word/numbering.xml");
    assert!(numbering.contains("<w:lvlText w:val=\"•\"/>"));
    assert!(numbering.contains("<w:startOverride w:val=\"3\"/>"));
    let settings = part(&parts, "word/settings.xml");
    assert!(settings.contains("<w:footnote w:id=\"-1\"/>"));
    assert!(settings.contains("w:val=\"15\""));
    let core = part(&parts, "docProps/core.xml");
    assert!(core.contains("<dc:title>A test</dc:title>"));
}

#[test]
fn a_document_with_nothing_is_still_a_package() {
    let parts = parts(&write_docx(&WordDocument::default()).unwrap());
    let body = part(&parts, "word/document.xml");
    assert!(body.contains("<w:body><w:sectPr>"), "{body}");
    assert!(!parts.iter().any(|(n, _)| n == "word/comments.xml"));
    assert!(!parts.iter().any(|(n, _)| n == "word/numbering.xml"));
}

#[test]
fn doc_23_what_is_written_reads_back() {
    let mut written = sample();
    let read = desk_ooxml::read_docx(&write_docx(&written).unwrap()).unwrap();
    // A date that is not one is left out.
    for c in &mut written.comments {
        c.date = c.date.take().filter(|d| d != "not a date");
    }
    // A cell with nothing holds an empty paragraph.
    for block in &mut written.body {
        if let Block::Table(t) = block {
            for cell in t.rows.iter_mut().flat_map(|r| &mut r.cells) {
                if cell.content.is_empty() {
                    cell.content.push(Block::Paragraph(Paragraph::default()));
                }
            }
        }
    }
    assert_eq!(read.styles, written.styles);
    assert_eq!(read.abstract_nums, written.abstract_nums);
    assert_eq!(read.nums, written.nums);
    assert_eq!(read.settings, written.settings);
    assert_eq!(read.properties, written.properties);
    assert_eq!(read.media, written.media);
    assert_eq!(read.comments, written.comments);
    assert_eq!(read.footnotes, written.footnotes);
    assert_eq!(read.endnotes, written.endnotes);
    assert_eq!(read.headers, written.headers);
    assert_eq!(read.footers, written.footers);
    assert_eq!(read.section, written.section);
    assert_eq!(read.defaults, written.defaults);
    for (r, w) in read.body.iter().zip(&written.body) {
        assert_eq!(r, w);
    }
    assert_eq!(read.body.len(), written.body.len());
}

#[test]
fn doc_23_a_package_that_is_not_word_is_refused() {
    assert!(desk_ooxml::read_docx(b"not a zip").is_err());
    let mut bytes = Vec::new();
    {
        let mut zip = zip::ZipWriter::new(std::io::Cursor::new(&mut bytes));
        zip.start_file(
            "word/document.xml",
            zip::write::SimpleFileOptions::default(),
        )
        .unwrap();
        std::io::Write::write_all(&mut zip, b"<html/>").unwrap();
        zip.finish().unwrap();
    }
    assert!(matches!(
        desk_ooxml::read_docx(&bytes),
        Err(desk_ooxml::OoxmlError::NotWord)
    ));
}

/// The package with one of its parts changed.
fn with_part(bytes: &[u8], name: &str, change: impl Fn(&str) -> String) -> Vec<u8> {
    let mut out = Vec::new();
    {
        let mut zip = zip::ZipWriter::new(Cursor::new(&mut out));
        for (n, data) in parts(bytes) {
            zip.start_file(n.as_str(), zip::write::SimpleFileOptions::default())
                .unwrap();
            let data = if n == name { change(&data) } else { data };
            std::io::Write::write_all(&mut zip, data.as_bytes()).unwrap();
        }
        zip.finish().unwrap();
    }
    out
}

#[test]
fn doc_23_a_picture_aligned_by_word_is_where_word_puts_it() {
    let size = (12_700 * 72, 12_700 * 36);
    let document = WordDocument {
        body: vec![paragraph(vec![Inline::Run(Run {
            content: vec![RunContent::Drawing(Drawing {
                content: DrawingContent::Picture {
                    media: 0,
                    name: Some("photo.png".into()),
                },
                size,
                name: "Picture 1".into(),
                description: String::new(),
                placement: Placement::Anchored {
                    from: AnchorFrom::Page,
                    offset: (0, 0),
                    wrap: WrapKind::Square,
                    behind: false,
                    order: 1,
                    distance: 0,
                },
            })],
            ..Run::default()
        })])],
        media: vec![Media {
            extension: "png",
            content_type: "image/png",
            data: (*b"\x89PNG").into(),
        }],
        ..WordDocument::default()
    };
    let bytes = with_part(
        &write_docx(&document).unwrap(),
        "word/document.xml",
        |xml| {
            xml.replacen(
                r#"<wp:positionH relativeFrom="page"><wp:posOffset>0</wp:posOffset>"#,
                r#"<wp:positionH relativeFrom="margin"><wp:align>center</wp:align>"#,
                1,
            )
            .replacen(
                r#"<wp:positionV relativeFrom="page"><wp:posOffset>0</wp:posOffset>"#,
                r#"<wp:positionV relativeFrom="bottomMargin"><wp:align>top</wp:align>"#,
                1,
            )
        },
    );
    let read = read_docx(&bytes).unwrap();
    let Some(Block::Paragraph(p)) = read.body.first() else {
        panic!("no paragraph");
    };
    let offset = p
        .content
        .iter()
        .find_map(|i| match i {
            Inline::Run(r) => r.content.iter().find_map(|c| match c {
                RunContent::Drawing(Drawing {
                    placement: Placement::Anchored { offset, .. },
                    ..
                }) => Some(*offset),
                _ => None,
            }),
            _ => None,
        })
        .expect("the picture");
    let (width, height) = read.section.page;
    let (_, right, bottom, left) = read.section.margins;
    let emu = |twips: i64| twips * 635;
    let (width, height) = (i64::from(width), i64::from(height));
    let (left, right, bottom) = (i64::from(left), i64::from(right), i64::from(bottom));
    assert_eq!(
        offset,
        (
            emu(left) + (emu(width - left - right) - size.0) / 2,
            emu(height - bottom)
        )
    );
}

#[test]
fn w170_w172_shapes_and_text_boxes_are_written_and_read() {
    let shape = |geometry: &str, text_box: bool, words: &str| Drawing {
        content: DrawingContent::Shape(Box::new(Shape {
            geometry: geometry.into(),
            text_box,
            rotation: 1_800_000,
            insets: DEFAULT_INSETS,
            anchor: TextAnchor::Bottom,
            text: vec![paragraph(vec![text(RunProps::default(), words)])],
            ..Shape::default()
        })),
        size: (914_400, 457_200),
        name: geometry.into(),
        description: String::new(),
        placement: Placement::Inline,
    };
    let document = WordDocument {
        body: vec![paragraph(vec![Inline::Run(Run {
            content: vec![
                RunContent::Drawing(shape("rect", true, "Boxed")),
                RunContent::Drawing(shape("ellipse", false, "Round")),
            ],
            ..Run::default()
        })])],
        ..WordDocument::default()
    };
    let written = write_docx(&document).unwrap();
    let read = read_docx(&written).unwrap();
    assert_eq!(read.body, document.body);
    // A shape that takes its fill and outline from its style and the
    // theme, as Word makes them.
    let styled = with_part(&written, "word/document.xml", |xml| {
        let style = r#"<wps:style><a:lnRef idx="2"><a:schemeClr val="accent1"><a:shade val="50000"/></a:schemeClr></a:lnRef><a:fillRef idx="1"><a:schemeClr val="accent1"/></a:fillRef><a:effectRef idx="0"><a:scrgbClr r="0" g="0" b="0"/></a:effectRef><a:fontRef idx="minor"><a:schemeClr val="lt1"/></a:fontRef></wps:style>"#;
        xml.replace("<a:noFill/>", "")
            .replace("<a:ln></a:ln>", "")
            .replace("</wps:spPr>", &format!("</wps:spPr>{style}"))
    });
    let read = read_docx(&styled).unwrap();
    let Some(Block::Paragraph(p)) = read.body.first() else {
        panic!("no paragraph");
    };
    let shapes: Vec<&Shape> = p
        .content
        .iter()
        .flat_map(|i| match i {
            Inline::Run(r) => r.content.iter().collect::<Vec<_>>(),
            _ => Vec::new(),
        })
        .filter_map(|c| match c {
            RunContent::Drawing(Drawing {
                content: DrawingContent::Shape(s),
                ..
            }) => Some(&**s),
            _ => None,
        })
        .collect();
    assert_eq!(shapes.len(), 2);
    assert_eq!(shapes[1].fill, Some(Rgb(0x44, 0x72, 0xC4)));
    assert_eq!(shapes[1].line, Some((Rgb(0x2F, 0x52, 0x8F), 12_700)));
    // A text box in the text of a shape is its text, after it.
    let nested = with_part(&written, "word/document.xml", |xml| {
        let start = xml.find("<w:drawing>").unwrap();
        let end = xml.find("</w:drawing>").unwrap() + "</w:drawing>".len();
        let inner = format!("<w:r>{}</w:r>", &xml[start..end]);
        xml.replacen("Round</w:t>", &format!("Round</w:t></w:r>{inner}<w:r>"), 1)
    });
    let read = read_docx(&nested).unwrap();
    let Some(Block::Paragraph(p)) = read.body.first() else {
        panic!("no paragraph");
    };
    let round = p
        .content
        .iter()
        .flat_map(|i| match i {
            Inline::Run(r) => r.content.clone(),
            _ => Vec::new(),
        })
        .find_map(|c| match c {
            RunContent::Drawing(Drawing {
                content: DrawingContent::Shape(s),
                ..
            }) if s.geometry == "ellipse" => Some(s),
            _ => None,
        })
        .unwrap();
    assert_eq!(round.text.len(), 2, "{:?}", round.text);
    // A geometry of its own is not a preset; the adjustments of one are
    // read.
    let free = with_part(&written, "word/document.xml", |xml| {
        xml.replacen(
            r#"<a:prstGeom prst="rect"><a:avLst/></a:prstGeom>"#,
            r#"<a:custGeom><a:pathLst/></a:custGeom>"#,
            1,
        )
        .replacen(
            r#"<a:prstGeom prst="ellipse"><a:avLst/></a:prstGeom>"#,
            r#"<a:prstGeom prst="ellipse"><a:avLst><a:gd name="adj" fmla="val 25000"/></a:avLst></a:prstGeom>"#,
            1,
        )
    });
    let read = read_docx(&free).unwrap();
    let Some(Block::Paragraph(p)) = read.body.first() else {
        panic!("no paragraph");
    };
    let shapes: Vec<Shape> = p
        .content
        .iter()
        .flat_map(|i| match i {
            Inline::Run(r) => r.content.clone(),
            _ => Vec::new(),
        })
        .filter_map(|c| match c {
            RunContent::Drawing(Drawing {
                content: DrawingContent::Shape(s),
                ..
            }) => Some(*s),
            _ => None,
        })
        .collect();
    assert_eq!(shapes[0].geometry, "");
    assert_eq!(shapes[1].adjust, vec![("adj".to_owned(), 25_000)]);
}

/// T133, S067: Word names the color of the line around letters by the theme, and says
/// apart what fills them (B-321).
#[test]
fn b_321_the_line_around_letters_of_word_is_read() {
    let read = |effects: &str| {
        let document = WordDocument {
            body: vec![paragraph(vec![text(RunProps::default(), "Outlined")])],
            ..WordDocument::default()
        };
        let bytes = with_part(
            &write_docx(&document).unwrap(),
            "word/document.xml",
            |xml| {
                let run = format!("<w:r><w:rPr>{effects}</w:rPr>");
                xml.replacen("<w:r>", &run, 1)
            },
        );
        let read = read_docx(&bytes).unwrap();
        let Some(Block::Paragraph(p)) = read.body.first() else {
            panic!("no paragraph");
        };
        let Some(Inline::Run(run)) = p.content.first() else {
            panic!("no text");
        };
        (run.props.text_line, run.props.text_fill.clone())
    };
    let line = |color, width, dash| Some(Some(TextLine { color, width, dash }));
    let theme = r#"<w14:textOutline w14:w="11112" w14:cap="flat" w14:cmpd="sng" w14:algn="ctr"><w14:solidFill><w14:schemeClr w14:val="bg1"><w14:lumMod w14:val="50000"/></w14:schemeClr></w14:solidFill><w14:prstDash w14:val="solid"/><w14:round/></w14:textOutline>"#;
    let gray = Rgb(0x80, 0x80, 0x80);
    assert_eq!(read(theme), (line(gray, 11_112, TextDash::Solid), None));
    let dots = r#"<w14:textOutline w14:w="999999999" w14:cap="rnd"><w14:solidFill><w14:srgbClr w14:val="C00000"/></w14:solidFill><w14:prstDash w14:val="sysDot"/></w14:textOutline><w14:textFill><w14:noFill/></w14:textFill>"#;
    let red = Rgb(0xC0, 0, 0);
    let wide = line(red, 20_116_800, TextDash::RoundDot);
    assert_eq!(read(dots), (wide, Some(Fill::None)));
    let none = r#"<w14:textOutline><w14:noFill/></w14:textOutline>"#;
    assert_eq!(read(none), (Some(None), None));
    assert_eq!(read("<w:outline/>"), (None, None));
    // T133, PXV-04, B-125 AC-88: letters with a gradient, whose colors say how clear they are
    // (B-370).
    let inside = |fill: &str| read(&format!("<w14:textFill>{fill}</w14:textFill>")).1;
    let gradient = |way: &str| {
        inside(&format!(
            r#"<w14:gradFill><w14:gsLst><w14:gs w14:pos="100000"><w14:srgbClr w14:val="C00000"><w14:alpha w14:val="60000"/></w14:srgbClr></w14:gs><w14:gs w14:pos="0"><w14:schemeClr w14:val="bg1"/></w14:gs></w14:gsLst>{way}</w14:gradFill>"#
        ))
    };
    let white = (Rgb(0xFF, 0xFF, 0xFF), OPAQUE);
    let stops = vec![(0, white), (OPAQUE, (red, 40_000))];
    for (way, wanted) in [
        ("", GradientWay::Line(0)),
        (
            r#"<w14:lin w14:ang="5400000" w14:scaled="0"/>"#,
            GradientWay::Line(5_400_000),
        ),
        (
            r#"<w14:path w14:path="circle"><w14:fillToRect w14:l="20000" w14:t="70000" w14:r="80000" w14:b="30000"/></w14:path>"#,
            GradientWay::Point(20_000, 70_000),
        ),
        // From a corner, as Word writes it, and from the middle.
        (
            r#"<w14:path w14:path="circle"><w14:fillToRect w14:r="100000" w14:b="100000"/></w14:path>"#,
            GradientWay::Point(0, 0),
        ),
        (
            r#"<w14:path w14:path="circle"/>"#,
            GradientWay::Point(50_000, 50_000),
        ),
    ] {
        let stops = stops.clone();
        let wanted = Fill::Gradient { stops, way: wanted };
        assert_eq!(gradient(way), Some(wanted));
    }
    let clear = r#"<w14:solidFill><w14:srgbClr w14:val="C00000"><w14:alpha w14:val="-1"/></w14:srgbClr></w14:solidFill>"#;
    assert_eq!(inside(clear), Some(Fill::Solid((red, OPAQUE))));
    assert_eq!(inside("<w14:gradFill/>"), None);
}

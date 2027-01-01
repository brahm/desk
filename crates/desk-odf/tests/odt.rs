// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: MPL-2.0

//! Reading and writing text documents.

use desk_odf::{
    Background, Border, BorderLine, Break, Color, DataKind, DataMap, DataPart, DataStyle, DateUnit,
    Family, Field, HeaderFooter, HeaderFooterStyle, LINE_BREAK, LeaderStyle, Length, Line,
    LineColor, LineHeight, ListLabel, ListLevelStyle, ListMember, ListStyle, MasterPage, Meta,
    Note, OdfError, PageLayout, Paragraph, ParagraphProperties, Properties, Span, Style,
    StyleShortcut, TabStop, TabType, TextAlign, TextDocument, TextPosition, TextProperties,
    TextSettings, TextShadow, TextTransform, TocLevel, read_odt, read_streams, write_odt,
    write_odt_with_thumbnail,
};

const CONTENT_START: &str = r#"<office:document-content
    xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0"
    xmlns:style="urn:oasis:names:tc:opendocument:xmlns:style:1.0"
    xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0"
    xmlns:draw="urn:oasis:names:tc:opendocument:xmlns:drawing:1.0"
    xmlns:fo="urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0"
    xmlns:svg="urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0">"#;

fn content(body: &str) -> String {
    format!(
        "{CONTENT_START}<office:body><office:text>{body}</office:text></office:body></office:document-content>"
    )
}

/// Keeps a written file for ci/validate-odf.sh, which validates it against
/// the ODF schemas, when `DESK_ODF_OUT` names a directory.
fn keep(name: &str, bytes: &[u8]) {
    if let Some(dir) = std::env::var_os("DESK_ODF_OUT") {
        std::fs::write(std::path::Path::new(&dir).join(name), bytes).unwrap();
    }
}

fn texts(document: &TextDocument) -> Vec<String> {
    document.body.iter().map(Paragraph::text).collect()
}

fn span(style: Option<&str>, text: &str) -> Span {
    Span {
        style: style.map(str::to_owned),
        text: text.to_owned(),
        ..Span::default()
    }
}

fn field(field: Field, text: &str) -> Span {
    Span {
        field: Some(field),
        ..span(None, text)
    }
}

/// An item of the list style Bullets.
fn item(level: u8, start: Option<u32>, first: bool, continues: bool) -> Paragraph {
    Paragraph {
        style: Some("Body".into()),
        outline_level: None,
        list: Some(ListMember {
            style: "Bullets".into(),
            level,
            start,
            style_override: None,
            first,
            continues,
            header: false,
        }),
        section: None,
        spans: vec![span(None, &format!("item at level {level}"))],
        ..Paragraph::default()
    }
}

/// Data styles with everything they can have.
fn data_styles() -> Vec<DataStyle> {
    let text = |text: &str| DataPart::Text(text.into());
    let date = |unit, long, textual, decimals| DataPart::Date {
        unit,
        long,
        textual,
        decimals,
    };
    let style = |name: &str, kind, parts| DataStyle {
        name: name.into(),
        kind,
        parts,
        ..DataStyle::default()
    };
    let number = DataPart::Number {
        decimals: Some(2),
        least_decimals: Some(1),
        least_integers: 1,
        grouping: true,
        factor: 1000.0,
        texts: vec![(4, "-".into())],
    };
    vec![
        DataStyle {
            title: Some("Amounts".into()),
            language: Some("pt".into()),
            country: Some("BR".into()),
            color: Color::parse("#ff0000"),
            maps: vec![DataMap {
                condition: "value()>=0".into(),
                style: "N2".into(),
            }],
            ..style(
                "N1",
                DataKind::Currency,
                vec![
                    DataPart::Currency("R$".into()),
                    DataPart::Fill(" ".into()),
                    text("("),
                    number.clone(),
                    text(")"),
                ],
            )
        },
        style("N2", DataKind::Percentage, vec![number, text("%")]),
        style(
            "N3",
            DataKind::Number,
            vec![DataPart::Scientific {
                decimals: Some(3),
                least_decimals: None,
                least_integers: 1,
                least_exponent: 2,
            }],
        ),
        style(
            "N4",
            DataKind::Number,
            vec![DataPart::Fraction {
                least_integers: Some(0),
                numerator: 1,
                denominator: 1,
                value: Some(4),
            }],
        ),
        style(
            "N5",
            DataKind::Date,
            vec![
                date(DateUnit::Weekday, true, false, 0),
                text(", "),
                date(DateUnit::Month, true, true, 0),
                text(" "),
                date(DateUnit::Day, false, false, 0),
                date(DateUnit::Year, true, false, 0),
                date(DateUnit::HalfOfDay, false, false, 0),
            ],
        ),
        DataStyle {
            overflows: true,
            ..style(
                "N6",
                DataKind::Time,
                vec![
                    date(DateUnit::Hours, false, false, 0),
                    text(":"),
                    date(DateUnit::Minutes, true, false, 0),
                    text(":"),
                    date(DateUnit::Seconds, true, false, 3),
                ],
            )
        },
        style(
            "N7",
            DataKind::Text,
            vec![text("a "), DataPart::TextContent],
        ),
        style("N8", DataKind::Boolean, vec![DataPart::Boolean]),
    ]
}

fn full_document() -> TextDocument {
    TextDocument {
        meta: Meta {
            title: Some("Relatório & <notas>".into()),
            subject: Some("Assunto".into()),
            description: Some("Comentários".into()),
            keywords: vec!["um".into(), "dois".into()],
            initial_creator: Some("Brahm".into()),
            creator: Some("Brahm".into()),
            generator: Some("Desk".into()),
        },
        default_style: Properties {
            paragraph: ParagraphProperties {
                widows: Some(2),
                orphans: Some(2),
                ..ParagraphProperties::default()
            },
            text: TextProperties {
                font_family: Some("Liberation Serif".into()),
                font_size: Some(Length(12.0)),
                language: Some("pt".into()),
                country: Some("BR".into()),
                ..TextProperties::default()
            },
            ..Default::default()
        },
        styles: vec![
            Style {
                name: "Body".into(),
                family: Family::Paragraph,
                next: Some("Body".into()),
                properties: Properties {
                    paragraph: ParagraphProperties {
                        align: Some(TextAlign::Justify),
                        line_height: Some(LineHeight::Percent(150.0)),
                        margin_top: Some(Length(6.0)),
                        margin_bottom: Some(Length(12.0)),
                        margin_left: Some(Length(36.0)),
                        margin_right: Some(Length(18.0)),
                        text_indent: Some(Length(-18.0)),
                        tab_stops: Some(vec![
                            TabStop {
                                position: Length(72.0),
                                ..TabStop::default()
                            },
                            TabStop {
                                position: Length(144.0),
                                kind: TabType::Char,
                                char: Some(','),
                                leader_style: LeaderStyle::Dotted,
                                leader_text: Some('.'),
                            },
                            TabStop {
                                position: Length(200.0),
                                kind: TabType::Right,
                                ..TabStop::default()
                            },
                        ]),
                        tab_stop_distance: Some(Length(35.4)),
                        ..ParagraphProperties::default()
                    },
                    text: TextProperties::default(),
                    ..Default::default()
                },
                ..Style::default()
            },
            Style {
                name: "Heading_20_1".into(),
                display_name: Some("Heading 1".into()),
                family: Family::Paragraph,
                parent: Some("Body".into()),
                next: Some("Body".into()),
                list_style: None,
                master_page: Some("Desk1".into()),
                properties: Properties {
                    paragraph: ParagraphProperties {
                        break_before: Some(Break::Page),
                        keep_with_next: Some(true),
                        keep_together: Some(true),
                        line_height_at_least: Some(Length(20.0)),
                        // No stops, over those of Body.
                        tab_stops: Some(Vec::new()),
                        ..ParagraphProperties::default()
                    },
                    text: TextProperties {
                        font_family: Some("Liberation Sans".into()),
                        font_size: Some(Length(18.0)),
                        font_weight: Some(700),
                        hyphenate: Some(false),
                        desk_hyphenate: Some(true),
                        ..TextProperties::default()
                    },
                    ..Default::default()
                },
            },
            Style {
                name: "Emphasis".into(),
                family: Family::Text,
                properties: Properties {
                    text: TextProperties {
                        italic: Some(true),
                        ..TextProperties::default()
                    },
                    ..Properties::default()
                },
                ..Style::default()
            },
        ],
        automatic_styles: vec![
            Style {
                name: "P1".into(),
                family: Family::Paragraph,
                parent: Some("Body".into()),
                properties: Properties {
                    paragraph: ParagraphProperties {
                        line_height: Some(LineHeight::Exactly(Length(14.5))),
                        line_spacing: Some(Length(3.0)),
                        background: Some(Background::Color(Color {
                            r: 255,
                            g: 255,
                            b: 117,
                        })),
                        border_top: Some(Border::Line {
                            width: Length(1.0),
                            style: BorderLine::Dashed,
                            color: Color { r: 0, g: 0, b: 0 },
                        }),
                        border_bottom: Some(Border::None),
                        padding_top: Some(Length(6.0)),
                        ..ParagraphProperties::default()
                    },
                    ..Properties::default()
                },
                ..Style::default()
            },
            Style {
                name: "T1".into(),
                family: Family::Text,
                properties: Properties {
                    text: TextProperties {
                        underline: Some(Line::Double),
                        line_through: Some(Line::Single),
                        line_through_color: Some(LineColor::Color(Color { r: 255, g: 0, b: 0 })),
                        color: Some(Color { r: 0, g: 0, b: 255 }),
                        position: Some(TextPosition::Super),
                        position_scale: Some(66.0),
                        transform: Some(TextTransform::Uppercase),
                        small_caps: Some(true),
                        letter_spacing: Some(Length(2.4)),
                        tracking: Some(200),
                        outline: Some(true),
                        shadow: Some(TextShadow::Shadow {
                            dx: Length(2.0),
                            dy: Length(3.464),
                            blur: Some(Length(3.0)),
                            color: Some(Color {
                                r: 64,
                                g: 64,
                                b: 64,
                            }),
                        }),
                        shadow_opacity: Some(45.0),
                        background: Some(Background::Transparent),
                        ..TextProperties::default()
                    },
                    ..Properties::default()
                },
                ..Style::default()
            },
            Style {
                name: "T2".into(),
                family: Family::Text,
                properties: Properties {
                    text: TextProperties {
                        position: Some(TextPosition::Percent(-15.0)),
                        line_through_color: Some(LineColor::FontColor),
                        font_size_percent: Some(80.0),
                        letter_spacing: Some(Length(0.0)),
                        shadow: Some(TextShadow::None),
                        ..TextProperties::default()
                    },
                    ..Properties::default()
                },
                ..Style::default()
            },
        ],
        page_layout: PageLayout {
            width: Some(Length(612.0)),
            height: Some(Length(792.0)),
            margin_top: Some(Length(72.0)),
            margin_bottom: Some(Length(54.0)),
            margin_left: Some(Length(90.0)),
            margin_right: Some(Length(36.0)),
            header: Some(HeaderFooterStyle {
                min_height: Some(Length(24.0)),
                spacing: Some(Length(6.0)),
            }),
            footer: Some(HeaderFooterStyle {
                min_height: Some(Length(18.0)),
                spacing: None,
            }),
            ..PageLayout::default()
        },
        body: vec![
            // A table of contents, whose entry names the page of the
            // heading by its bookmark (EST-22).
            Paragraph {
                style: Some("Body".into()),
                toc: true,
                spans: vec![
                    span(None, "Título\t"),
                    field(
                        Field::PageOf {
                            name: "toc1".into(),
                        },
                        "1",
                    ),
                ],
                ..Paragraph::default()
            },
            Paragraph {
                style: Some("Heading_20_1".into()),
                outline_level: Some(1),
                list: None,
                section: None,
                marks: vec!["toc1".into()],
                toc: false,
                spans: vec![
                    span(None, "Título"),
                    field(
                        Field::Note(Box::new(Note {
                            id: Some("ftn1".into()),
                            endnote: false,
                            label: Some("*".into()),
                            body: vec![Paragraph {
                                style: Some("Body".into()),
                                spans: vec![span(None, "Uma nota.")],
                                ..Paragraph::default()
                            }],
                        })),
                        "*",
                    ),
                ],
                ..Default::default()
            },
            Paragraph {
                style: Some("P1".into()),
                outline_level: None,
                list: None,
                section: None,
                spans: vec![
                    span(None, "  two leading spaces, a\ttab, "),
                    span(Some("T1"), "styled   three"),
                    span(None, " after a space "),
                    span(Some("Emphasis"), " and"),
                    span(Some("T2"), &format!("a{LINE_BREAK}line break")),
                    // A link and a bookmark (EST-25, EST-26), the link in
                    // the bookmark and past its end.
                    Span {
                        link: Some("https://example.org/?a=1&b=2".into()),
                        bookmark: Some("Marked".into()),
                        ..span(Some("Emphasis"), " linked")
                    },
                    Span {
                        link: Some("https://example.org/?a=1&b=2".into()),
                        ..span(None, " on")
                    },
                    Span {
                        link: Some("#Marked".into()),
                        ..span(None, " back")
                    },
                ],
                ..Paragraph::default()
            },
            Paragraph::default(),
            item(0, None, true, false),
            item(1, None, false, false),
            item(1, Some(3), false, false),
            item(0, None, false, false),
            Paragraph::default(),
            item(0, None, true, true),
        ],
        list_styles: vec![ListStyle {
            name: "Bullets".into(),
            display_name: Some("My Bullets".into()),
            levels: vec![
                ListLevelStyle {
                    level: 1,
                    label: ListLabel::Bullet('\u{2022}'),
                    space_before: Some(Length(0.0)),
                    min_label_width: Some(Length(9.0)),
                    followed_by: None,
                    relative_size: Some(150.0),
                    text: TextProperties {
                        font_size_percent: Some(150.0),
                        position: Some(TextPosition::Percent(-8.333)),
                        ..TextProperties::default()
                    },
                },
                ListLevelStyle {
                    level: 2,
                    label: ListLabel::Number {
                        format: "1".into(),
                        prefix: "(".into(),
                        suffix: ")".into(),
                        display_levels: 2,
                        start: 4,
                    },
                    space_before: Some(Length(18.0)),
                    min_label_width: Some(Length(18.0)),
                    followed_by: None,
                    relative_size: None,
                    text: TextProperties::default(),
                },
                ListLevelStyle {
                    level: 3,
                    label: ListLabel::Image {
                        href: "Pictures/bullet1.png".into(),
                        width: Some(Length(12.0)),
                        height: Some(Length(12.0)),
                        raise: Some(Length(-1.0)),
                    },
                    space_before: Some(Length(36.0)),
                    min_label_width: Some(Length(18.0)),
                    followed_by: None,
                    relative_size: Some(150.0),
                    text: TextProperties::default(),
                },
            ],
        }],
        automatic_list_styles: Vec::new(),
        data_styles: data_styles(),
        master_data_styles: data_styles(),
        common_data_styles: Vec::new(),
        pictures: vec![("Pictures/bullet1.png".into(), (*b"\x89PNG picture").into())],
        section_styles: Vec::new(),
        masters: vec![(
            "Desk1".into(),
            MasterPage {
                header: Some(HeaderFooter {
                    display: true,
                    paragraphs: vec![Paragraph {
                        style: Some("Body".into()),
                        spans: vec![span(None, "Chapter header")],
                        ..Paragraph::default()
                    }],
                    ..HeaderFooter::default()
                }),
                // The background of its pages (W098).
                background: Some(desk_odf::PageFill {
                    fill: "solid".into(),
                    color: Color::parse("#2040c0"),
                    ..desk_odf::PageFill::default()
                }),
                match_previous: true,
                ..MasterPage::default()
            },
        )],
        master: MasterPage {
            header: Some(HeaderFooter {
                display: true,
                paragraphs: vec![Paragraph {
                    style: Some("MP1".into()),
                    spans: vec![
                        span(None, "Página "),
                        field(
                            Field::PageNumber {
                                num_format: Some("i".into()),
                            },
                            "i",
                        ),
                    ],
                    ..Paragraph::default()
                }],
                // The centre and right fields (W096).
                centre: vec![Paragraph {
                    style: Some("Body".into()),
                    spans: vec![span(None, "Notas")],
                    ..Paragraph::default()
                }],
                right: vec![Paragraph {
                    style: Some("Body".into()),
                    spans: vec![span(None, "2026")],
                    ..Paragraph::default()
                }],
            }),
            header_left: Some(HeaderFooter {
                display: true,
                paragraphs: vec![Paragraph {
                    style: Some("Body".into()),
                    spans: vec![field(
                        Field::FileName {
                            display: "name-and-extension".into(),
                        },
                        "notas.odt",
                    )],
                    ..Paragraph::default()
                }],
                ..HeaderFooter::default()
            }),
            footer: Some(HeaderFooter {
                display: false,
                paragraphs: vec![Paragraph {
                    style: Some("Body".into()),
                    spans: vec![
                        field(Field::PageCount { num_format: None }, "3"),
                        span(None, " "),
                        field(
                            Field::Date {
                                pattern: Some("d/M/y".into()),
                                fixed: false,
                            },
                            "1/11/2026",
                        ),
                    ],
                    ..Paragraph::default()
                }],
                ..HeaderFooter::default()
            }),
            ..MasterPage::default()
        },
        toc_levels: vec![TocLevel {
            style: "Heading_20_1".into(),
            entry: "Body".into(),
            page_number: true,
            link: true,
        }],
        notes_configuration: vec![desk_odf::NotesConfiguration {
            class: "footnote".into(),
            num_format: Some("i".into()),
            start_numbering_at: Some("page".into()),
            footnotes_position: Some("page".into()),
        }],
        master_styles: vec![Style {
            name: "MP1".into(),
            family: Family::Paragraph,
            parent: Some("Body".into()),
            properties: Properties {
                paragraph: ParagraphProperties {
                    align: Some(TextAlign::Center),
                    ..ParagraphProperties::default()
                },
                ..Properties::default()
            },
            ..Style::default()
        }],
        tabs_relative_to_indent: None,
        text_settings: TextSettings {
            hyphenation: Some(false),
            ligatures: Some(false),
            never_hyphenate: vec!["desk".into(), "liberation".into()],
            larger_spacing: Some(true),
            links_inactive: Some(true),
            bookmark_suggestions: Some(vec!["Heading 2".into(), "Part".into()]),
            tracking_paused: true,
            note_kind: Some("section".into()),
            note_format: Some("symbols".into()),
            note_numbering: Some("page".into()),
            note_gap: Some("20pt".into()),
            header_margin: Some("18pt".into()),
            footer_margin: None,
            layout_pages: Some(3),
            guides: vec!["h 72pt".into(), "v 1in".into()],
            drop_cap_styles: Some(vec!["lines=2 weight=700".into(), "lines=5".into()]),
            chart_styles: Some(vec![r#"{"fills":[]}"#.into(), "{}".into()]),
            custom_formats: vec![r#"{"name":"kg","pattern":"0 kg"}"#.into()],
            author_colors: vec![r#"{"author":"Ana","color":"teal"}"#.into()],
            merge_source: Some("/home/ana/Letters/Clients.ods".into()),
            merge_table: Some("Clients".into()),
            merge_kind: Some("spreadsheet".into()),
            merge_populate: vec![("First Name".into(), "Nome".into())],
            merge_closest: Some(false),
        },
        style_shortcuts: vec![
            StyleShortcut {
                key: 1,
                family: Family::Paragraph,
                style: "Heading_20_1".into(),
            },
            StyleShortcut {
                key: 8,
                family: Family::Text,
                style: "Emphasis".into(),
            },
        ],
        view: desk_odf::ViewSettings {
            zoom_type: Some(3),
            zoom_factor: Some(100),
            columns: Some(2),
            outline: Some(true),
            outline_levels: Some(3),
            outline_first_line: Some(true),
            outline_thumbnails: Some(false),
            markup: Some("final".into()),
        },
        ..Default::default()
    }
}

#[test]
fn a_document_comes_back_as_it_was_written() {
    let document = full_document();
    let bytes = write_odt(&document).unwrap();
    keep("odf-full.odt", &bytes);
    let read = read_odt(&bytes).unwrap();
    assert_eq!(read, document);
}

#[test]
fn fmt_16_tab_stops_are_measured_as_the_settings_say() {
    let mut bytes = Vec::new();
    {
        let mut zip = zip::ZipWriter::new(std::io::Cursor::new(&mut bytes));
        let options = zip::write::SimpleFileOptions::default();
        zip.start_file("content.xml", options).unwrap();
        std::io::Write::write_all(&mut zip, content("<text:p>a</text:p>").as_bytes()).unwrap();
        zip.start_file("settings.xml", options).unwrap();
        std::io::Write::write_all(
            &mut zip,
            br#"<office:document-settings
                xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0"
                xmlns:config="urn:oasis:names:tc:opendocument:xmlns:config:1.0">
              <office:settings><config:config-item-set config:name="ooo:configuration-settings">
                <config:config-item config:name="TabsRelativeToIndent" config:type="boolean">false</config:config-item>
              </config:config-item-set></office:settings></office:document-settings>"#,
        )
        .unwrap();
        zip.finish().unwrap();
    }
    assert_eq!(
        read_odt(&bytes).unwrap().tabs_relative_to_indent,
        Some(false)
    );
    // Without settings, LibreOffice measures them from the indent.
    assert_eq!(
        read_odt(&write_odt(&full_document()).unwrap())
            .unwrap()
            .tabs_relative_to_indent,
        None
    );
}

#[test]
fn doc_09_a_preview_goes_in_the_package_and_its_manifest() {
    let png = b"\x89PNG\r\n\x1a\n not really";
    let bytes = write_odt_with_thumbnail(&full_document(), Some(png)).unwrap();
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(&bytes)).unwrap();
    let mut stored = Vec::new();
    std::io::Read::read_to_end(
        &mut archive.by_name(desk_odf::THUMBNAIL).unwrap(),
        &mut stored,
    )
    .unwrap();
    assert_eq!(stored, png);
    let mut manifest = String::new();
    std::io::Read::read_to_string(
        &mut archive.by_name("META-INF/manifest.xml").unwrap(),
        &mut manifest,
    )
    .unwrap();
    assert!(
        manifest.contains(
            r#"manifest:full-path="Thumbnails/thumbnail.png" manifest:media-type="image/png""#
        ),
        "{manifest}"
    );
    assert_eq!(read_odt(&bytes).unwrap(), full_document());
}

#[test]
fn doc_13_a_template_is_a_package_of_its_own_media_type() {
    let png = b"\x89PNG\r\n\x1a\n not really";
    let bytes = desk_odf::write_ott_with_thumbnail(&full_document(), Some(png)).unwrap();
    assert!(desk_odf::is_template(&bytes));
    assert!(!desk_odf::is_template(
        &write_odt(&full_document()).unwrap()
    ));
    assert!(!desk_odf::is_template(b"not a package"));
    // The media type first, then the manifest says it too.
    assert_eq!(&bytes[30..38], b"mimetype");
    assert!(bytes[38..].starts_with(desk_odf::TEMPLATE_MEDIA_TYPE.as_bytes()));
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(&bytes)).unwrap();
    let mut manifest = String::new();
    std::io::Read::read_to_string(
        &mut archive.by_name("META-INF/manifest.xml").unwrap(),
        &mut manifest,
    )
    .unwrap();
    assert!(
        manifest.contains(&format!(
            r#"manifest:media-type="{}""#,
            desk_odf::TEMPLATE_MEDIA_TYPE
        )),
        "{manifest}"
    );
    // It reads as the document it was made from, with its preview.
    assert_eq!(read_odt(&bytes).unwrap(), full_document());
    assert_eq!(desk_odf::thumbnail(&bytes).as_deref(), Some(&png[..]));
    let path = std::env::temp_dir().join(format!("desk-odf-{}-template.ott", std::process::id()));
    std::fs::write(&path, &bytes).unwrap();
    assert_eq!(desk_odf::thumbnail_at(&path).as_deref(), Some(&png[..]));
    std::fs::remove_file(&path).unwrap();
    assert_eq!(
        desk_odf::thumbnail(&write_odt(&full_document()).unwrap()),
        None
    );
}

#[test]
fn the_package_starts_with_the_media_type_stored() {
    let bytes = write_odt(&TextDocument::default()).unwrap();
    // The local header of the first entry, then its name and its content.
    assert_eq!(&bytes[..4], b"PK\x03\x04");
    assert_eq!(&bytes[30..38], b"mimetype");
    assert_eq!(
        &bytes[38..38 + 39],
        b"application/vnd.oasis.opendocument.text"
    );
}

#[test]
fn white_space_collapses_as_odf_says() {
    let document = read_streams(
        &content(
            "<text:p>  one \n  two<text:span> three </text:span> four<text:s text:c=\"3\"/>five</text:p>\
             <text:p><text:s/>six<text:tab/>seven<text:line-break/>eight</text:p>",
        ),
        None,
        None,
    )
    .unwrap();
    assert_eq!(
        texts(&document),
        [
            "one two three four   five".to_owned(),
            format!(" six\tseven{LINE_BREAK}eight")
        ]
    );
}

/// B-125-text-panes AC-58: LibreOffice names the look of a link in the link.
#[test]
fn est_25_a_link_gives_its_style_to_its_text() {
    let link = "<text:p>See <text:a xlink:href=\"https://a.org\" \
                text:style-name=\"Internet_20_link\">the <text:span \
                text:style-name=\"T1\">site</text:span></text:a></text:p>";
    let document = read_streams(&content(link), None, None).unwrap();
    let spans = &document.body[0].spans;
    let styles: Vec<_> = spans.iter().map(|s| s.style.as_deref()).collect();
    assert_eq!(styles, [None, Some("Internet_20_link"), Some("T1")]);
}

#[test]
fn lists_sections_and_tables_give_their_paragraphs() {
    let document = read_streams(
        &content(
            "<text:h text:outline-level=\"2\">Heading</text:h>\
             <text:list><text:list-item><text:p>item</text:p></text:list-item></text:list>\
             <text:section><text:p>in a section</text:p></text:section>\
             <text:p>with <text:a>a link</text:a><text:note><text:note-body><text:p>note</text:p></text:note-body></text:note>\
             <draw:frame><draw:text-box><text:p>frame</text:p></draw:text-box></draw:frame>.</text:p>",
        ),
        None,
        None,
    )
    .unwrap();
    assert_eq!(
        texts(&document),
        ["Heading", "item", "in a section", "with a link."]
    );
    assert_eq!(document.body[0].outline_level, Some(2));
}

#[test]
fn font_names_resolve_through_the_declarations() {
    let document = read_streams(
        &format!(
            "{CONTENT_START}<office:font-face-decls><style:font-face style:name=\"F1\" svg:font-family=\"&apos;Times New Roman&apos;\"/></office:font-face-decls>\
             <office:automatic-styles>\
             <style:style style:name=\"T1\" style:family=\"text\"><style:text-properties style:font-name=\"F1\"/></style:style>\
             <style:style style:name=\"T2\" style:family=\"text\"><style:text-properties fo:font-family=\"Courier\" fo:font-weight=\"600\" fo:font-style=\"oblique\"/></style:style>\
             </office:automatic-styles><office:body><office:text/></office:body></office:document-content>"
        ),
        None,
        None,
    )
    .unwrap();
    let t1 = &document.style(Family::Text, "T1").unwrap().properties.text;
    assert_eq!(t1.font_family.as_deref(), Some("Times New Roman"));
    let t2 = &document.style(Family::Text, "T2").unwrap().properties.text;
    assert_eq!(t2.font_family.as_deref(), Some("Courier"));
    assert_eq!(t2.font_weight, Some(600));
    assert_eq!(t2.italic, Some(true));
}

#[test]
fn font_families_are_css_lists() {
    let document = read_streams(
        &format!(
            "{CONTENT_START}<office:automatic-styles>\
             <style:style style:name=\"T1\" style:family=\"text\"><style:text-properties fo:font-family=\"&quot;Gill Sans&quot;, serif\"/></style:style>\
             <style:style style:name=\"T2\" style:family=\"text\"><style:text-properties fo:font-family=\" Gill   Sans , serif\"/></style:style>\
             <style:style style:name=\"T3\" style:family=\"text\"><style:text-properties fo:font-family=\"'O\\'Neil, Bold'\"/></style:style>\
             </office:automatic-styles><office:body><office:text/></office:body></office:document-content>"
        ),
        None,
        None,
    )
    .unwrap();
    let family = |name| {
        document
            .style(Family::Text, name)
            .unwrap()
            .properties
            .text
            .font_family
            .clone()
    };
    assert_eq!(family("T1").as_deref(), Some("Gill Sans"));
    assert_eq!(family("T2").as_deref(), Some("Gill Sans"));
    assert_eq!(family("T3").as_deref(), Some("O'Neil, Bold"));

    // Found by the fuzzer: a quote in a family name was written unescaped.
    let mut written = TextDocument::default();
    written.automatic_styles.push(Style {
        name: "T1".into(),
        display_name: None,
        family: Family::Text,
        parent: None,
        next: None,
        list_style: None,
        master_page: None,
        properties: Properties {
            text: TextProperties {
                font_family: Some("O'Neil \\ Sans".into()),
                ..TextProperties::default()
            },
            ..Properties::default()
        },
    });
    let read = read_odt(&write_odt(&written).unwrap()).unwrap();
    assert_eq!(read.automatic_styles, written.automatic_styles);
}

#[test]
fn fmt_03_fmt_20_fmt_21_effects_read_as_other_programs_write_them() {
    let document = read_streams(
        &format!(
            "{CONTENT_START}<office:automatic-styles>\
             <style:style style:name=\"P1\" style:family=\"paragraph\">\
             <style:paragraph-properties fo:border=\"0.06pt solid #000080\" fo:padding=\"0.2cm\" fo:border-left=\"none\" fo:background-color=\"transparent\"/>\
             <style:text-properties fo:text-shadow=\"#808080 1pt 1pt\" fo:letter-spacing=\"-0.5pt\" style:text-outline=\"false\" fo:background-color=\"#ffff00\"/>\
             </style:style>\
             <style:style style:name=\"P2\" style:family=\"paragraph\">\
             <style:paragraph-properties fo:border-bottom=\"thin dotted\"/>\
             <style:text-properties fo:text-shadow=\"1pt\"/>\
             </style:style>\
             </office:automatic-styles><office:body><office:text/></office:body></office:document-content>"
        ),
        None,
        None,
    )
    .unwrap();
    let p1 = &document.style(Family::Paragraph, "P1").unwrap().properties;
    let line = Border::Line {
        width: Length(0.06),
        style: BorderLine::Solid,
        color: Color { r: 0, g: 0, b: 128 },
    };
    assert_eq!(p1.paragraph.border_top, Some(line));
    assert_eq!(p1.paragraph.border_right, Some(line));
    assert_eq!(p1.paragraph.border_left, Some(Border::None));
    assert!((p1.paragraph.padding_bottom.unwrap().0 - 5.669).abs() < 0.01);
    assert_eq!(p1.paragraph.background, Some(Background::Transparent));
    assert_eq!(
        p1.text.shadow,
        Some(TextShadow::Shadow {
            dx: Length(1.0),
            dy: Length(1.0),
            blur: None,
            color: Some(Color {
                r: 128,
                g: 128,
                b: 128
            }),
        })
    );
    assert_eq!(p1.text.letter_spacing, Some(Length(-0.5)));
    assert_eq!(p1.text.outline, Some(false));
    let p2 = &document.style(Family::Paragraph, "P2").unwrap().properties;
    assert_eq!(
        p2.paragraph.border_bottom,
        Some(Border::Line {
            width: Length(0.75),
            style: BorderLine::Dotted,
            color: Color { r: 0, g: 0, b: 0 },
        })
    );
    // A shadow with one length does not parse.
    assert_eq!(p2.text.shadow, None);
}

#[test]
fn hostile_input_is_refused_cleanly() {
    assert!(matches!(read_odt(b"not a zip"), Err(OdfError::Zip(_))));

    let deep = format!(
        "{CONTENT_START}<office:body><office:text>{}{}</office:text></office:body></office:document-content>",
        "<text:span>".repeat(1000),
        "</text:span>".repeat(1000)
    );
    assert!(matches!(
        read_streams(&deep, None, None),
        Err(OdfError::Malformed(_))
    ));
    assert!(read_streams("<office:document-content", None, None).is_err());
    assert!(read_streams(&content("<text:p>&unknown;</text:p>"), None, None).is_err());
    assert!(matches!(
        read_streams("<x/>", None, None),
        Err(OdfError::Malformed(_))
    ));

    // A huge space count is capped.
    let document = read_streams(
        &content("<text:p><text:s text:c=\"999999999\"/></text:p>"),
        None,
        None,
    )
    .unwrap();
    assert_eq!(document.body[0].text().len(), 1024);
}

#[test]
fn a_spreadsheet_is_not_a_text_document() {
    use std::io::Write;
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    zip.start_file("mimetype", zip::write::SimpleFileOptions::default())
        .unwrap();
    zip.write_all(b"application/vnd.oasis.opendocument.spreadsheet")
        .unwrap();
    let bytes = zip.finish().unwrap().into_inner();
    assert!(matches!(read_odt(&bytes), Err(OdfError::WrongType(_))));

    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    zip.start_file("mimetype", zip::write::SimpleFileOptions::default())
        .unwrap();
    zip.write_all(desk_odf::MEDIA_TYPE.as_bytes()).unwrap();
    let bytes = zip.finish().unwrap().into_inner();
    assert!(matches!(
        read_odt(&bytes),
        Err(OdfError::Missing("content.xml"))
    ));
}

/// Found by the fuzzer: a scale with a position that does not parse was
/// kept, and then lost on writing.
#[test]
fn a_text_position_that_does_not_parse_is_dropped_whole() {
    let document = read_streams(
        &format!(
            "{CONTENT_START}<office:automatic-styles>\
             <style:style style:name=\"T1\" style:family=\"text\"><style:text-properties style:text-position=\"high 58%\"/></style:style>\
             </office:automatic-styles><office:body><office:text/></office:body></office:document-content>"
        ),
        None,
        None,
    )
    .unwrap();
    let text = &document.style(Family::Text, "T1").unwrap().properties.text;
    assert_eq!((text.position, text.position_scale), (None, None));
}

#[test]
fn est_07_est_16_sections_and_mirrored_pages_are_written_and_read_again() {
    let columns = desk_odf::Columns {
        count: 2,
        gap: Some(Length(12.0)),
        columns: vec![
            desk_odf::Column {
                rel_width: 600,
                start_indent: Length(0.0),
                end_indent: Length(6.0),
            },
            desk_odf::Column {
                rel_width: 400,
                start_indent: Length(6.0),
                end_indent: Length(0.0),
            },
        ],
    };
    let section_styles = vec![
        desk_odf::SectionStyle {
            name: "Sect1".into(),
            margin_left: Some(Length(20.0)),
            columns: Some(columns),
            space_before: Some(Length(12.0)),
            new_page: Some(false),
            ..desk_odf::SectionStyle::default()
        },
        desk_odf::SectionStyle {
            name: "Sect2".into(),
            section_start: Some(desk_odf::SectionStart::Right),
            first_page_different: Some(true),
            ..desk_odf::SectionStyle::default()
        },
    ];
    let text = |t: &str, section: Option<&str>| Paragraph {
        section: section.map(str::to_owned),
        spans: vec![span(None, t)],
        ..Paragraph::default()
    };
    let body = vec![
        text("Before", None),
        text("Columns", Some("Sect1")),
        text("More", None),
        text("Chapter", Some("Sect2")),
    ];
    let automatic = Style {
        name: "P1".into(),
        display_name: None,
        family: Family::Paragraph,
        parent: None,
        next: None,
        list_style: None,
        master_page: None,
        properties: Properties {
            paragraph: ParagraphProperties {
                break_before: Some(Break::Page),
                page_number: Some(Some(5)),
                ..ParagraphProperties::default()
            },
            ..Properties::default()
        },
    };
    let document = TextDocument {
        page_layout: PageLayout {
            mirrored: Some(true),
            ..PageLayout::default()
        },
        section_styles,
        body,
        automatic_styles: vec![automatic],
        ..TextDocument::default()
    };
    let read = read_odt(&write_odt(&document).unwrap()).unwrap();
    assert_eq!(read.page_layout.mirrored, Some(true));
    assert_eq!(read.section_styles, document.section_styles);
    let sections: Vec<Option<&str>> = read.body.iter().map(|p| p.section.as_deref()).collect();
    assert_eq!(sections, [None, Some("Sect1"), None, Some("Sect2")]);
    assert_eq!(
        read.automatic_styles[0].properties.paragraph.page_number,
        Some(Some(5))
    );
}

#[test]
fn est_16_a_paragraph_after_a_section_goes_back_to_the_pages() {
    let content = format!(
        r#"{CONTENT_START}<office:body><office:text>
<text:section text:name="A" text:style-name="S1"><text:p>In</text:p>
<text:section text:name="B" text:style-name="S2"><text:p>Inner</text:p></text:section>
<text:p>Outer again</text:p></text:section><text:p>Out</text:p>
</office:text></office:body></office:document-content>"#
    );
    let read = read_streams(&content, None, None).unwrap();
    let sections: Vec<Option<&str>> = read.body.iter().map(|p| p.section.as_deref()).collect();
    assert_eq!(sections, [Some("S1"), Some("S2"), Some("S1"), Some("")]);
}

#[test]
fn tables_that_repeat_rows_without_end_are_read_within_bounds() {
    // Each table repeats a row of 1,024 cells 10,000 times. The limits
    // of rows and columns held for each table, so a few hundred bytes
    // cloned ten million cells per table (review RV, batch 1). The
    // document as a whole now reads at most MAX_DOCUMENT_CELLS.
    let table = r#"<table:table xmlns:table="urn:oasis:names:tc:opendocument:xmlns:table:1.0"><table:table-column/><table:table-row table:number-rows-repeated="10000"><table:table-cell table:number-columns-repeated="1024"><text:p>x</text:p></table:table-cell></table:table-row></table:table>"#;
    let document = read_streams(&content(&table.repeat(20)), None, None).unwrap();
    let cells: usize = document
        .body
        .iter()
        .flat_map(|p| p.objects())
        .filter_map(|o| match &o.kind {
            desk_odf::DrawKind::Table(t) => {
                Some(t.rows.iter().map(|r| r.cells.len()).sum::<usize>())
            }
            _ => None,
        })
        .sum();
    assert!(cells <= desk_odf::MAX_DOCUMENT_CELLS, "{cells}");
    assert!(cells > 0);
    // The count starts again with the next document.
    let again = read_streams(&content(table), None, None).unwrap();
    assert!(again.body.iter().any(|p| p.objects().next().is_some()));
}

/// The cells, and the bytes of their text, of the tables of a document.
fn table_size(document: &desk_odf::TextDocument) -> (usize, usize) {
    document
        .body
        .iter()
        .flat_map(|p| p.objects())
        .filter_map(|o| match &o.kind {
            desk_odf::DrawKind::Table(t) => Some(t),
            _ => None,
        })
        .flat_map(|t| &t.rows)
        .flat_map(|r| &r.cells)
        .fold((0, 0), |(cells, bytes), c| {
            let text: usize = c.paragraphs.iter().map(|p| p.text().len()).sum();
            (cells + 1, bytes + text)
        })
}

#[test]
fn rows_filled_to_the_widest_are_counted() {
    // A row of 1,024 cells and a row of one cell repeated 10,000 times:
    // the second was counted as one cell a copy, then filled to 1,024
    // (review of batch 1).
    let table = r#"<table:table xmlns:table="urn:oasis:names:tc:opendocument:xmlns:table:1.0"><table:table-row><table:table-cell table:number-columns-repeated="1024"><text:p>x</text:p></table:table-cell></table:table-row><table:table-row table:number-rows-repeated="10000"><table:table-cell><text:p>y</text:p></table:table-cell></table:table-row></table:table>"#;
    let document = read_streams(&content(&table.repeat(20)), None, None).unwrap();
    let (cells, _) = table_size(&document);
    assert!(cells <= desk_odf::MAX_DOCUMENT_CELLS, "{cells}");
    assert!(cells > 0);
}

#[test]
fn cells_repeated_with_much_text_are_counted_by_their_weight() {
    // One cell of 256 KB of text, repeated across a row repeated many
    // times: the count of cells held, and each copy cloned the text
    // (review of batch 1).
    let text = "x".repeat(256 << 10);
    let table = format!(
        r#"<table:table xmlns:table="urn:oasis:names:tc:opendocument:xmlns:table:1.0"><table:table-row table:number-rows-repeated="10000"><table:table-cell table:number-columns-repeated="100"><text:p>{text}</text:p></table:table-cell></table:table-row></table:table>"#
    );
    let document = read_streams(&content(&table), None, None).unwrap();
    let (cells, bytes) = table_size(&document);
    assert!(bytes <= desk_odf::MAX_DOCUMENT_BYTES, "{bytes}");
    assert!(cells > 0);
}

#[test]
fn mal_07_a_merge_field_of_libreoffice_shows_its_column_without_data() {
    let document = read_streams(
        &content(
            r#"<text:p>Dear <text:database-display text:table-name="Clients" text:table-type="table" text:column-name="First Name" text:database-name="Addresses">&lt;First Name&gt;</text:database-display> <text:database-display text:table-name="Clients" text:table-type="table" text:column-name="City" text:database-name="Addresses">Lisboa</text:database-display></text:p>"#,
        ),
        None,
        None,
    )
    .unwrap();
    let fields: Vec<_> = document.body[0]
        .spans
        .iter()
        .filter_map(|s| s.field.clone())
        .collect();
    assert_eq!(
        fields,
        [
            Field::Database {
                database: "Addresses".into(),
                table: "Clients".into(),
                column: "First Name".into(),
                sender: false,
                single_line: false,
                filled: false,
                datum: None,
            },
            Field::Database {
                database: "Addresses".into(),
                table: "Clients".into(),
                column: "City".into(),
                sender: false,
                single_line: false,
                filled: true,
                datum: None,
            },
        ]
    );
}

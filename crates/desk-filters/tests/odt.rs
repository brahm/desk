// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! ODT to and from the model, named by the IDs of the parity matrix. A
//! document written and read again must describe the same text with the
//! same styles and formats.

use desk_filters::odt::{export, import};
use desk_filters::read_odt;
use desk_model::FontWeight;
use desk_model::{
    Alignment, Baseline, BorderSides, BorderStyle, Capitalization, CharAttrs, CharacterStyle,
    Document, FontFeature, FontFeatures, LINE_BREAK, Language, Length, Ligatures, LineColor,
    LineSpacing, LineStyle, Metadata, NO_BREAK_SPACE, Op, PageSetup, ParaAttrs, ParaBorder,
    Paragraph, ParagraphSpacing, ParagraphStyle, Rgba, Run, Shadow, Style, TextSettings,
};
use desk_odf as odf;

/// Keeps a written file for ci/validate-odf.sh, which validates it against
/// the ODF schemas, when `DESK_ODF_OUT` names a directory.
fn keep(name: &str, bytes: &[u8]) {
    if let Some(dir) = std::env::var_os("DESK_ODF_OUT") {
        std::fs::write(std::path::Path::new(&dir).join(name), bytes).unwrap();
    }
}

/// The document with all that it holds on its first page: the objects, and
/// the text of the body in a text box.
fn on_one_page(document: &Document) -> Document {
    use desk_model::{Anchor, Editor, Frame, Object, ObjectKind, TextBox};
    let mut document = document.clone();
    document.set_locked(false);
    let mut editor = Editor::new(document);
    editor
        .edit("Place", |edit| {
            let body = edit.document().body().clone();
            let marks = |p: &Paragraph| p.text().contains(desk_model::FIELD_CHARACTER);
            let text: Vec<Paragraph> = body
                .iter()
                .filter(|p| !marks(p))
                .map(|p| {
                    let id = edit.new_id();
                    let runs = p.runs().cloned();
                    Paragraph::from_runs(id, p.style(), p.attrs().clone(), runs).unwrap()
                })
                .collect();
            let (inside, placed): (Vec<Object>, Vec<Object>) = edit
                .document()
                .objects()
                .iter()
                .cloned()
                .partition(|o| o.anchor == Anchor::InText);
            let held: Vec<_> = edit.document().objects_in_texts_of(&placed);
            for object in inside.iter().filter(|o| !held.contains(o)) {
                edit.remove_object(object.id)?;
            }
            for mut object in placed {
                object.anchor = Anchor::Page(0);
                // Only a text document tracks changes and has page templates.
                object.moved = None;
                object.template_object = None;
                edit.replace_object(object)?;
            }
            if !text.is_empty() {
                let mut object = Object::new(
                    edit.new_id(),
                    ObjectKind::TextBox(TextBox::new(text.into(), Length::ZERO)),
                    Frame::from_pt(10.0, 10.0, 400.0, 400.0),
                );
                object.anchor = Anchor::Page(0);
                edit.add_object(object)?;
            }
            Ok(())
        })
        .unwrap();
    editor.document().clone()
}

/// The objects of a document, whole, without the numbers of identifiers,
/// which each file gives anew. On a sheet, which has no comments yet
/// (B-169), a table has the size of its cells.
fn whole(document: &Document, sheet: bool) -> Vec<String> {
    let mut number = 0;
    let mut unnumbered = |shown: String| {
        let mut out = String::new();
        let mut rest = shown.as_str();
        while let Some(at) = rest.find("NodeId(") {
            let (before, after) = rest.split_at(at + "NodeId(".len());
            out.push_str(before);
            rest = &after[after.find(')').unwrap()..];
        }
        number += 1;
        format!("{number}: {out}{rest}")
    };
    document
        .objects()
        .iter()
        .map(|object| {
            let mut object = object.clone();
            object.anchor = desk_model::Anchor::Page(0);
            if sheet {
                object.comments = desk_model::CommentIds::none();
            }
            if let desk_model::ObjectKind::Table(table) = &mut object.kind {
                let table = std::sync::Arc::make_mut(table);
                table.follows = table.follows.map(|_| std::num::NonZeroU64::MIN);
                for ((row, column), _) in table.comments() {
                    let id = std::num::NonZeroU64::MIN;
                    table.cell_mut(row, column).comment = (!sheet).then_some(id);
                }
                for ((row, column), _) in table.cell_objects() {
                    let held = &mut table.cell_mut(row, column).objects;
                    *held = vec![std::num::NonZeroU64::MIN; held.len()].into();
                }
                if sheet {
                    let height = (0..table.rows()).map(|r| table.height(r)).sum::<u32>();
                    object.frame.width = Length::from_pt(f64::from(table.total_width()) / 1000.0);
                    object.frame.height = Length::from_pt(f64::from(height) / 1000.0);
                }
            }
            unnumbered(format!("{object:?}"))
        })
        .collect()
}

/// Writes a document as ODT, once all that it holds came back from a slide
/// and from a sheet as it does from a page: what a test of this file
/// checks in a text document holds in the three (T188, T193, S188, S193).
#[track_caller]
fn write_odt(document: &Document) -> Result<Vec<u8>, desk_filters::FilterError> {
    let page = on_one_page(document);
    let text = read_odt(&desk_filters::write_odt(&page)?)?;
    let slides = page.clone().into_presentation(&[(String::new(), false)]);
    let slides = desk_filters::write_odp_with_thumbnail(&slides, None)?;
    let slides = desk_filters::read_odp(&slides)?;
    assert_eq!(whole(&slides, false), whole(&text, false), "on a slide");
    let sheets = page.into_spreadsheet(&["Sheet".to_owned()], "Sheet");
    let sheets = desk_filters::write_ods_with_thumbnail(&sheets, None)?;
    let sheets = desk_filters::read_ods(&sheets, "Sheet", "Table")?;
    assert_eq!(whole(&sheets, true), whole(&text, true), "on a sheet");
    desk_filters::write_odt(document)
}

/// Everything a reader of the document sees: the styles by name, and each
/// paragraph's style name, resolved format and runs.
fn describe(document: &Document) -> String {
    let styles = document.styles();
    let name = |id| styles.get(id).map(|s: &Style| s.name().to_owned());
    let mut out = String::new();
    // List styles by name, since their identifiers change.
    let attrs = |attrs: &desk_model::ParaAttrs| {
        let list = attrs.list_style.map(|l| l.and_then(name));
        let attrs = desk_model::ParaAttrs {
            list_style: None,
            ..attrs.clone()
        };
        format!("{attrs:?} list {list:?}")
    };
    let resolved = |format: desk_model::ParaFormat| {
        let list = format.list_style.and_then(name);
        let format = desk_model::ParaFormat {
            list_style: None,
            ..format
        };
        format!("{format:?} list {list:?}")
    };
    let mut all: Vec<String> = styles
        .iter()
        .map(|style| match style {
            Style::Paragraph(p) => format!(
                "paragraph style {:?} parent {:?} next {:?} key {:?} {} {:?}",
                p.name,
                p.parent.and_then(name),
                p.next.and_then(name),
                p.shortcut,
                attrs(&p.paragraph),
                p.character
            ),
            Style::List(l) => format!(
                "list style {:?} key {:?} {:?}",
                l.name, l.shortcut, l.levels
            ),
            Style::Character(c) => format!(
                "character style {:?} parent {:?} key {:?} {:?}",
                c.name,
                c.parent.and_then(name),
                c.shortcut,
                c.character
            ),
        })
        .collect();
    all.sort();
    for line in all {
        out.push_str(&line);
        out.push('\n');
    }
    out.push_str(&format!("default {:?}\n", name(styles.default_paragraph())));
    for paragraph in document.body().iter() {
        out.push_str(&format!(
            "paragraph {:?} {}\n",
            name(paragraph.style()),
            resolved(styles.resolve_paragraph(paragraph.style(), paragraph.attrs()))
        ));
        for run in paragraph.runs() {
            out.push_str(&format!(
                "  run {:?} style {:?} {:?}\n",
                run.text(),
                run.style.and_then(name),
                styles.resolve_character(paragraph.style(), run.style, &run.attrs)
            ));
        }
    }
    out.push_str(&format!(
        "{:?}\n{:?}\n{:?}\n",
        document.page_setup(),
        document.metadata(),
        document.text_settings()
    ));
    out
}

fn sample() -> Document {
    let mut document = Document::new_word_processing();
    let body = document.styles().default_paragraph();
    let heading = document.new_id();
    let quote = document.new_id();
    let emphasis = document.new_id();
    let strong = document.new_id();

    let mut base = ParagraphStyle::new(body, "Corpo do texto");
    base.paragraph = ParaAttrs {
        space_after: Some(Length::from_points(6)),
        widow_control: Some(true),
        ..ParaAttrs::default()
    };
    base.character = CharAttrs {
        font_family: Some("Liberation Serif".into()),
        font_size: Some(Length::from_points(11)),
        language: Some(Language::new("pt-BR")),
        ..CharAttrs::default()
    };
    document.put_style(base).unwrap();
    document
        .put_style(ParagraphStyle {
            id: heading,
            name: "Título 1".into(),
            shortcut: Some(1),
            parent: Some(body),
            next: Some(body),
            paragraph: ParaAttrs {
                page_break_before: Some(true),
                keep_with_next: Some(true),
                keep_lines_together: Some(true),
                alignment: Some(Alignment::Center),
                line_spacing: Some(LineSpacing::AtLeast(Length::from_points(20))),
                space_before: Some(Length::from_pt(14.5)),
                ..ParaAttrs::default()
            },
            character: CharAttrs {
                font_family: Some("Liberation Sans".into()),
                font_size: Some(Length::from_points(18)),
                weight: Some(FontWeight::BOLD),
                capitalization: Some(Capitalization::SmallCaps),
                ligatures: Some(Ligatures::None),
                font_features: Some(FontFeatures::new(FontFeature::new("onum", 1))),
                tracking: Some(50),
                ..CharAttrs::default()
            },
        })
        .unwrap();
    document
        .put_style(ParagraphStyle {
            id: quote,
            name: "Quote".into(),
            shortcut: None,
            parent: Some(body),
            next: None,
            paragraph: ParaAttrs {
                left_indent: Some(Length::from_points(36)),
                right_indent: Some(Length::from_points(36)),
                first_line_indent: Some(Length::from_points(-12)),
                line_spacing: Some(LineSpacing::Multiple { percent: 150 }),
                alignment: Some(Alignment::Justify),
                ..ParaAttrs::default()
            },
            character: CharAttrs {
                italic: Some(true),
                ..CharAttrs::default()
            },
        })
        .unwrap();
    document
        .put_style(CharacterStyle {
            id: emphasis,
            name: "Ênfase".into(),
            shortcut: Some(8),
            parent: None,
            character: CharAttrs {
                italic: Some(true),
                color: Some(Rgba::rgb(0x80, 0, 0x20)),
                ..CharAttrs::default()
            },
        })
        .unwrap();
    document
        .put_style(CharacterStyle {
            id: strong,
            name: "Strong Emphasis".into(),
            shortcut: None,
            parent: Some(emphasis),
            character: CharAttrs {
                weight: Some(FontWeight::BOLD),
                ..CharAttrs::default()
            },
        })
        .unwrap();

    let paragraphs = [
        (heading, ParaAttrs::default(), vec![Run::new("Capítulo um")]),
        (
            body,
            ParaAttrs {
                line_spacing: Some(LineSpacing::Exactly(Length::from_points(15))),
                ..ParaAttrs::default()
            },
            vec![
                Run::new("  Two leading spaces,\ta tab, "),
                Run::with_attrs(
                    "struck  red",
                    None,
                    CharAttrs {
                        strikethrough: Some(LineStyle::Double),
                        strikethrough_color: Some(LineColor::Custom(Rgba::rgb(255, 0, 0))),
                        underline: Some(LineStyle::Single),
                        underline_color: Some(LineColor::Custom(Rgba::rgb(0, 0, 255))),
                        ..CharAttrs::default()
                    },
                ),
                Run::new(" "),
                Run::with_attrs(
                    "ultralight",
                    None,
                    CharAttrs {
                        weight: Some(FontWeight::THIN),
                        ..CharAttrs::default()
                    },
                ),
                Run::new(" x"),
                Run::with_attrs(
                    "2",
                    None,
                    CharAttrs {
                        baseline: Some(Baseline::Superscript),
                        ..CharAttrs::default()
                    },
                ),
                Run::new(" and H"),
                Run::with_attrs(
                    "2",
                    None,
                    CharAttrs {
                        baseline: Some(Baseline::Subscript),
                        ..CharAttrs::default()
                    },
                ),
                Run::new(&format!("O{LINE_BREAK}new line, 10{NO_BREAK_SPACE}km, ")),
                Run::with_attrs("emphasis", Some(emphasis), CharAttrs::default()),
                Run::new(" and "),
                Run::with_attrs(
                    "strong caps",
                    Some(strong),
                    CharAttrs {
                        capitalization: Some(Capitalization::AllCaps),
                        font_size: Some(Length::from_pt(13.5)),
                        ..CharAttrs::default()
                    },
                ),
                Run::with_attrs(
                    " title case in English",
                    None,
                    CharAttrs {
                        capitalization: Some(Capitalization::Title),
                        language: Some(Language::new("en-US")),
                        ..CharAttrs::default()
                    },
                ),
                // Start Case is fo:text-transform="capitalize"; Title Case
                // adds desk:title-case (PXV-05).
                Run::with_attrs(
                    " and start case",
                    None,
                    CharAttrs {
                        capitalization: Some(Capitalization::Start),
                        ..CharAttrs::default()
                    },
                ),
            ],
        ),
        (
            quote,
            ParaAttrs {
                line_spacing: Some(LineSpacing::Between(Length::from_points(4))),
                widow_control: Some(false),
                background: Some(Some(Rgba::rgb(255, 255, 117))),
                border: Some(ParaBorder {
                    sides: BorderSides::AROUND,
                    width: Length::from_points(2),
                    color: Rgba::rgb(0, 0, 128),
                    style: BorderStyle::Dashed,
                    offset: Length::from_points(6),
                    // Kept in desk:border-rounded (FMT-21).
                    rounded: true,
                }),
                ..ParaAttrs::default()
            },
            vec![
                Run::new("A quote, "),
                Run::with_attrs(
                    "shadowed and outlined",
                    None,
                    CharAttrs {
                        // Kept in desk:text-outline (FMT-04).
                        outline: Some(Some(desk_model::TextOutline {
                            style: BorderStyle::Dashed,
                            color: desk_model::LineColor::Custom(Rgba::rgb(200, 0, 0)),
                            width: Some(Length::from_pt(2.5)),
                            filled: true,
                        })),
                        shadow: Some(Some(Shadow {
                            angle: 300,
                            offset: Length::from_points(4),
                            blur: Length::from_points(3),
                            // Kept in desk:shadow-opacity (FMT-03).
                            opacity: 45,
                            color: Rgba::rgb(0x40, 0x40, 0x40),
                        })),
                        tracking: Some(-50),
                        background: Some(Some(Rgba::rgb(0xc0, 0xff, 0xc0))),
                        ..CharAttrs::default()
                    },
                ),
                Run::with_attrs(
                    " with rules",
                    None,
                    CharAttrs {
                        outline: Some(None),
                        ligatures: Some(Ligatures::All),
                        font_family: Some("Liberation Serif".into()),
                        background: Some(None),
                        shadow: Some(None),
                        ..CharAttrs::default()
                    },
                ),
            ],
        ),
        (body, ParaAttrs::default(), vec![]),
    ];
    let first = document.body().get(0).unwrap().id();
    for (index, (style, attrs, runs)) in paragraphs.into_iter().enumerate() {
        let id = document.new_id();
        let paragraph = Paragraph::from_runs(id, style, attrs, runs).unwrap();
        document
            .apply(Op::InsertParagraph {
                index: index + 1,
                paragraph,
            })
            .unwrap();
    }
    document
        .apply(Op::RemoveParagraph { paragraph: first })
        .unwrap();
    document
        .apply(Op::SetPageSetup {
            page: PageSetup::letter().rotated(),
        })
        .unwrap();
    document
        .apply(Op::SetMetadata {
            metadata: Metadata {
                title: "Relatório anual".into(),
                author: "Brahm".into(),
                comments: "Notas & observações".into(),
                keywords: vec!["desk".into(), "odt".into()],
            },
        })
        .unwrap();
    document
        .apply(Op::SetTextSettings {
            settings: TextSettings {
                hyphenation: false,
                ligatures: false,
                never_hyphenate: ["desk".to_owned(), "odt".to_owned()].into(),
                spacing: ParagraphSpacing::Larger,
                notes: Default::default(),
                toc: Default::default(),
                links_inactive: true,
                bookmark_suggestions: None,
                guides: Vec::new(),
                // The first of the library deleted, and one saved
                // after the others (PXV-06).
                drop_cap_styles: desk_model::DropCapStyle::library()[1..]
                    .iter()
                    .copied()
                    .chain([desk_model::DropCapStyle {
                        cap: desk_model::DropCap {
                            lines: 5,
                            characters: 2,
                            distance: Length::from_points(3),
                            background: Some(desk_model::DropCapShape {
                                fill: Rgba::rgb(10, 120, 200),
                                border_width: Length::from_points(1),
                                border_style: desk_model::BorderStyle::Dashed,
                                border_color: Rgba::rgb(200, 0, 0),
                                scale: 60,
                                radius: 100,
                            }),
                            ..desk_model::DropCap::default()
                        },
                        weight: desk_model::FontWeight::BLACK,
                        color: Rgba::rgb(255, 255, 0),
                    }])
                    .collect(),
                // The gray style deleted, and one of a gradient, a texture
                // and bold text saved after the others (W080).
                chart_styles: {
                    use desk_model::chart::{Chart, ChartKind, ChartLook, SeriesFill, Texture};
                    let mut styles = desk_model::ChartStyle::library();
                    styles.remove(2);
                    let mut chart = Chart::new(ChartKind::Column);
                    chart.styles_mut()[0].fill = SeriesFill::Gradient(
                        desk_model::table::Rgba::rgb(1, 2, 3),
                        desk_model::table::Rgba::rgb(200, 100, 50),
                    );
                    chart.styles_mut()[1].fill = SeriesFill::Texture(Texture::Wood);
                    chart.styles_mut()[1].shadow = true;
                    // The picture of a style is in the file too (T127).
                    chart.background = Some(desk_model::table::CellFill::Image {
                        picture: desk_model::Picture::from_png(pixel_png()).unwrap(),
                        mode: desk_model::ImageFill::Tile(100),
                        tint: None,
                    });
                    chart.text.font = "Avenir Next".into();
                    chart.text.bold = true;
                    chart.corner_radius = 15;
                    styles.push(desk_model::ChartStyle {
                        name: "Harvest".into(),
                        look: ChartLook::of_shown(&chart),
                    });
                    styles
                },
                // Two custom formats, a number in kilograms and a date
                // (PXV-18).
                custom_formats: vec![
                    desk_model::table::CustomFormat {
                        name: "Kilograms".into(),
                        pattern: "#,##0.0 \"kg\"".into(),
                    },
                    desk_model::table::CustomFormat {
                        name: "Day".into(),
                        pattern: "dd/MM".into(),
                    },
                ],
                // An author who chose teal (W150).
                author_colors: vec![("Ana".into(), desk_model::AuthorColor::Teal)],
                // Tracking paused (W148).
                tracking: desk_model::Tracking::Paused,
                // A table of a spreadsheet as the source of the merge
                // fields (W105).
                merge_source: Some(desk_model::MergeSource::Spreadsheet {
                    file: "/home/ana/Clients.ods".into(),
                    table: Some("2026".into()),
                }),
                // A merge field filled from a column of another name, and
                // no closest match (B-080).
                merge_populate: vec![("First Name".into(), "Nome".into())],
                merge_closest: false,
            },
        })
        .unwrap();
    document
}

#[test]
fn a_document_written_and_read_again_is_the_same() {
    let document = sample();
    let bytes = write_odt(&document).unwrap();
    keep("filters-sample.odt", &bytes);
    let read = read_odt(&bytes).unwrap();
    assert_eq!(describe(&read), describe(&document));
    // And once more, from what was read.
    let again = read_odt(&write_odt(&read).unwrap()).unwrap();
    assert_eq!(describe(&again), describe(&document));
}

#[test]
fn doc_19_est_02_est_03_information_and_pages_are_kept() {
    let read = read_odt(&write_odt(&sample()).unwrap()).unwrap();
    assert_eq!(read.metadata().title, "Relatório anual");
    assert_eq!(read.metadata().keywords, ["desk", "odt"]);
    assert!(read.page_setup().is_landscape());
    assert_eq!(read.page_setup().width, Length::from_points(792));
}

#[test]
fn the_default_style_is_written_as_standard() {
    let exported = export(&sample());
    let standard = exported
        .styles
        .iter()
        .find(|s| s.name == "Standard")
        .unwrap();
    assert_eq!(standard.display_name.as_deref(), Some("Corpo do texto"));
    assert!(standard.parent.is_none());
    let heading = exported
        .styles
        .iter()
        .find(|s| s.display_name.as_deref() == Some("Título 1"))
        .unwrap();
    assert_eq!(heading.name, "T_ed_tulo_20_1");
    assert_eq!(heading.parent.as_deref(), Some("Standard"));
    // One automatic style per distinct direct format.
    let paragraphs = exported
        .automatic_styles
        .iter()
        .filter(|s| s.family == odf::Family::Paragraph)
        .count();
    assert_eq!(paragraphs, 2);
}

/// A file as another program writes it: a default style, `Standard`, a
/// common style, and automatic styles over them.
fn foreign() -> odf::TextDocument {
    odf::TextDocument {
        default_style: odf::Properties {
            text: odf::TextProperties {
                font_family: Some("Liberation Serif".into()),
                font_size: Some(odf::Length(12.0)),
                ..odf::TextProperties::default()
            },
            ..odf::Properties::default()
        },
        styles: vec![
            odf::Style {
                name: "Standard".into(),
                family: odf::Family::Paragraph,
                ..odf::Style::default()
            },
            odf::Style {
                name: "Text_20_body".into(),
                display_name: Some("Text body".into()),
                family: odf::Family::Paragraph,
                parent: Some("Standard".into()),
                properties: odf::Properties {
                    paragraph: odf::ParagraphProperties {
                        margin_bottom: Some(odf::Length(7.0)),
                        line_height: Some(odf::LineHeight::Percent(115.0)),
                        ..odf::ParagraphProperties::default()
                    },
                    ..odf::Properties::default()
                },
                ..odf::Style::default()
            },
            // A cycle, which is broken when reading.
            odf::Style {
                name: "A".into(),
                family: odf::Family::Text,
                parent: Some("B".into()),
                ..odf::Style::default()
            },
            odf::Style {
                name: "B".into(),
                family: odf::Family::Text,
                parent: Some("A".into()),
                ..odf::Style::default()
            },
        ],
        automatic_styles: vec![
            odf::Style {
                name: "P1".into(),
                family: odf::Family::Paragraph,
                parent: Some("Text_20_body".into()),
                properties: odf::Properties {
                    paragraph: odf::ParagraphProperties {
                        align: Some(odf::TextAlign::End),
                        ..odf::ParagraphProperties::default()
                    },
                    text: odf::TextProperties {
                        font_weight: Some(700),
                        ..odf::TextProperties::default()
                    },
                    ..Default::default()
                },
                ..odf::Style::default()
            },
            odf::Style {
                name: "T1".into(),
                family: odf::Family::Text,
                properties: odf::Properties {
                    text: odf::TextProperties {
                        position: Some(odf::TextPosition::Percent(33.0)),
                        position_scale: Some(58.0),
                        color: Some(odf::Color { r: 0, g: 128, b: 0 }),
                        ..odf::TextProperties::default()
                    },
                    ..odf::Properties::default()
                },
                ..odf::Style::default()
            },
        ],
        body: vec![
            odf::Paragraph {
                style: Some("P1".into()),
                outline_level: None,
                list: None,
                section: None,
                marks: Vec::new(),
                toc: false,
                spans: vec![
                    odf::Span {
                        style: None,
                        text: "bold, right".into(),
                        ..odf::Span::default()
                    },
                    odf::Span {
                        style: Some("T1".into()),
                        text: "raised".into(),
                        ..odf::Span::default()
                    },
                    odf::Span {
                        style: Some("missing".into()),
                        text: " unknown style".into(),
                        ..odf::Span::default()
                    },
                ],
                ..Default::default()
            },
            odf::Paragraph {
                style: Some("A".into()),
                outline_level: Some(1),
                list: None,
                section: None,
                marks: Vec::new(),
                toc: false,
                spans: vec![],
                ..Default::default()
            },
        ],
        ..odf::TextDocument::default()
    }
}

#[test]
fn fmt_files_from_other_programs_map_to_styles_and_direct_formatting() {
    let document = import(&foreign()).unwrap();
    keep("filters-foreign.odt", &write_odt(&document).unwrap());
    let styles = document.styles();
    let default = styles.default_paragraph();
    assert_eq!(styles.get(default).unwrap().name(), "Standard");
    let paragraph = document.body().get(0).unwrap();
    assert_eq!(styles.get(paragraph.style()).unwrap().name(), "Text body");
    // FMT-12 from the automatic style, FMT-14 and FMT-15 from the common one.
    let format = styles.resolve_paragraph(paragraph.style(), paragraph.attrs());
    assert_eq!(format.alignment, Alignment::Right);
    assert_eq!(format.line_spacing, LineSpacing::Multiple { percent: 115 });
    assert_eq!(format.space_after, Length::from_points(7));
    let runs: Vec<_> = paragraph.runs().collect();
    assert_eq!(runs.len(), 3);
    let resolve = |run: &Run| styles.resolve_character(paragraph.style(), run.style, &run.attrs);
    // FMT-01 from the paragraph's automatic style, on every run.
    assert!(runs.iter().all(|r| resolve(r).weight.is_bold()));
    assert_eq!(&*resolve(runs[0]).font_family, "Liberation Serif");
    // FMT-06 and FMT-11.
    assert_eq!(resolve(runs[1]).baseline, Baseline::Superscript);
    assert_eq!(resolve(runs[1]).color, Rgba::rgb(0, 128, 0));
    assert_eq!(resolve(runs[2]).baseline, Baseline::Normal);
    // A paragraph naming a text style gets the default paragraph style.
    let second = document.body().get(1).unwrap();
    assert_eq!(second.style(), default);
    // Both styles of the cycle exist, one of them without its parent.
    let a = styles
        .by_name(desk_model::StyleFamily::Character, "A")
        .unwrap();
    let b = styles
        .by_name(desk_model::StyleFamily::Character, "B")
        .unwrap();
    assert!(a.parent().is_none() || b.parent().is_none());
}

#[test]
fn pxv_05_capitalize_of_other_programs_is_start_case() {
    // LibreOffice writes fo:text-transform="capitalize", which capitalizes
    // every word: Start Case. Desk adds desk:title-case for Title Case.
    let mut odf = foreign();
    for (name, title) in [("Capitalized", None), ("Titled", Some(true))] {
        odf.styles.push(odf::Style {
            name: name.into(),
            family: odf::Family::Text,
            properties: odf::Properties {
                text: odf::TextProperties {
                    transform: Some(odf::TextTransform::Capitalize),
                    title_case: title,
                    ..odf::TextProperties::default()
                },
                ..odf::Properties::default()
            },
            ..odf::Style::default()
        });
    }
    let document = import(&odf).unwrap();
    let styles = document.styles();
    let capitalization = |name: &str| {
        let id = styles
            .by_name(desk_model::StyleFamily::Character, name)
            .unwrap()
            .id();
        styles.character(id).unwrap().character.capitalization
    };
    assert_eq!(capitalization("Capitalized"), Some(Capitalization::Start));
    assert_eq!(capitalization("Titled"), Some(Capitalization::Title));
}

#[test]
fn an_empty_file_gives_one_empty_paragraph() {
    let document = import(&odf::TextDocument::default()).unwrap();
    assert_eq!(document.body().len(), 1);
    // A file without a header or a footer has none to show.
    assert_eq!(
        document.page_setup(),
        &PageSetup {
            headers: false,
            footers: false,
            ..PageSetup::a4()
        }
    );
}

/// Found by the fuzzer: without a `Standard` style, a style named like the
/// default took its name, and the next round trip renamed it.
#[test]
fn a_style_named_like_the_default_keeps_one_name() {
    let source = odf::TextDocument {
        styles: vec![odf::Style {
            name: "Body".into(),
            display_name: None,
            family: odf::Family::Paragraph,
            parent: None,
            next: None,
            list_style: None,
            master_page: None,
            properties: odf::Properties::default(),
        }],
        ..odf::TextDocument::default()
    };
    let document = import(&source).unwrap();
    let mut names: Vec<_> = document
        .styles()
        .iter()
        .map(|s| s.name().to_owned())
        .collect();
    names.sort();
    assert_eq!(names, ["Body", "Body 2"]);
    let again = import(&export(&document)).unwrap();
    assert_eq!(describe(&again), describe(&document));
}

/// Found by the fuzzer: a carriage return in a style name came back as a
/// space.
#[test]
fn control_characters_in_style_names_are_kept() {
    let source = odf::TextDocument {
        styles: vec![odf::Style {
            name: "a".into(),
            display_name: Some("a\rb\tc\nd".into()),
            family: odf::Family::Paragraph,
            parent: None,
            next: None,
            list_style: None,
            master_page: None,
            properties: odf::Properties::default(),
        }],
        ..odf::TextDocument::default()
    };
    let document = import(&source).unwrap();
    let again = read_odt(&write_odt(&document).unwrap()).unwrap();
    assert_eq!(describe(&again), describe(&document));
    assert!(describe(&again).contains(r#""a\rb\tc\nd""#));
}

/// B-125-text-panes AC-7: the fine outline of ODF is written as such, and
/// another one says what ODF has no place for.
#[test]
fn fmt_04_the_line_of_an_outline_is_kept() {
    use desk_model::{LineColor, TextOutline};
    let blue = LineColor::Custom(Rgba::rgb(0, 0, 200));
    for (outline, standard, own) in [
        (None, "false", None),
        (Some(TextOutline::HOLLOW), "true", None),
        (
            Some(TextOutline::default()),
            "false",
            Some("1pt solid #000000 filled"),
        ),
        (
            Some(TextOutline {
                color: blue,
                style: BorderStyle::Dotted,
                ..TextOutline::HOLLOW
            }),
            "true",
            Some("auto dotted #0000c8 hollow"),
        ),
    ] {
        let mut document = Document::new_word_processing();
        document
            .transact("Outline", |edit| {
                let start = edit.document().start();
                let end = edit.insert_text(start, "Text")?;
                let attrs = CharAttrs {
                    outline: Some(outline),
                    ..CharAttrs::default()
                };
                edit.set_character_attrs(start, end, &attrs)
            })
            .unwrap();
        let bytes = write_odt(&document).unwrap();
        let content = part_of(&bytes, "content.xml");
        assert!(content.contains(&format!(r#"style:text-outline="{standard}""#)));
        match own {
            Some(own) => assert!(
                content.contains(&format!(r#"desk:text-outline="{own}""#)),
                "{content}"
            ),
            None => assert!(!content.contains("desk:text-outline")),
        }
        let read = read_odt(&bytes).unwrap();
        let run = read.body().get(0).unwrap().runs().next().unwrap();
        assert_eq!(run.attrs.outline.flatten(), outline);
    }
}

#[test]
fn fmt_22_languages_of_styles_and_runs_are_kept() {
    let mut document = Document::new_word_processing();
    let body = document.styles().default_paragraph();
    let runs = ["pt-BR", "en-US", "sr-Latn-RS", "de", "und"].map(|tag| {
        Run::with_attrs(
            tag,
            None,
            CharAttrs {
                language: Some(Language::new(tag)),
                ..CharAttrs::default()
            },
        )
    });
    let paragraph =
        Paragraph::from_runs(document.new_id(), body, ParaAttrs::default(), runs.to_vec()).unwrap();
    let first = document.body().get(0).unwrap().id();
    document
        .apply(Op::InsertParagraph {
            index: 1,
            paragraph,
        })
        .unwrap();
    document
        .apply(Op::RemoveParagraph { paragraph: first })
        .unwrap();

    let bytes = write_odt(&document).unwrap();
    keep("filters-languages.odt", &bytes);
    let read = read_odt(&bytes).unwrap();
    let paragraph = read.body().get(0).unwrap();
    let tags: Vec<String> = paragraph
        .runs()
        .map(|run| {
            read.styles()
                .resolve_character(paragraph.style(), run.style, &run.attrs)
                .language
                .tag()
                .to_owned()
        })
        .collect();
    assert_eq!(tags, ["pt-BR", "en-US", "sr-Latn-RS", "de", "und"]);

    // ODF splits a tag into a language, a script and a country.
    let odt = odf::read_odt(&bytes).unwrap();
    let serbian = odt
        .automatic_styles
        .iter()
        .map(|style| &style.properties.text)
        .find(|text| text.language.as_deref() == Some("sr"))
        .unwrap();
    assert_eq!(serbian.script.as_deref(), Some("Latn"));
    assert_eq!(serbian.country.as_deref(), Some("RS"));
}

#[test]
fn fmt_16_tab_stops_move_between_the_indent_and_the_edge_of_the_text() {
    let stop = |position| odf::TabStop {
        position: odf::Length(position),
        ..odf::TabStop::default()
    };
    let body = odf::Style {
        name: "Standard".into(),
        properties: odf::Properties {
            paragraph: odf::ParagraphProperties {
                margin_left: Some(odf::Length(36.0)),
                tab_stops: Some(vec![stop(72.0)]),
                ..odf::ParagraphProperties::default()
            },
            ..odf::Properties::default()
        },
        ..odf::Style::default()
    };
    let indented = odf::Style {
        name: "P1".into(),
        parent: Some("Standard".into()),
        properties: odf::Properties {
            paragraph: odf::ParagraphProperties {
                margin_left: Some(odf::Length(72.0)),
                ..odf::ParagraphProperties::default()
            },
            ..odf::Properties::default()
        },
        ..odf::Style::default()
    };
    let paragraph = |style: &str| odf::Paragraph {
        style: Some(style.into()),
        ..odf::Paragraph::default()
    };
    let source = odf::TextDocument {
        styles: vec![body],
        automatic_styles: vec![indented],
        body: vec![paragraph("Standard"), paragraph("P1")],
        ..odf::TextDocument::default()
    };
    let positions = |document: &Document| -> Vec<Vec<f64>> {
        let styles = document.styles();
        document
            .body()
            .iter()
            .map(|p| {
                let format = styles.resolve_paragraph(p.style(), p.attrs());
                format
                    .tab_stops
                    .stops()
                    .iter()
                    .map(|s| s.position.to_pt())
                    .collect()
            })
            .collect()
    };
    // LibreOffice measures from the indent, the model from the edge.
    let document = import(&source).unwrap();
    assert_eq!(positions(&document), [vec![108.0], vec![144.0]]);
    // Unless the settings say otherwise.
    let absolute = import(&odf::TextDocument {
        tabs_relative_to_indent: Some(false),
        ..source.clone()
    })
    .unwrap();
    assert_eq!(positions(&absolute), [vec![72.0], vec![72.0]]);

    // Written from the indent again, with the stops of the indented
    // paragraph said where its indent changes.
    let written = export(&document);
    let stops = |style: &odf::Style| {
        style
            .properties
            .paragraph
            .tab_stops
            .as_ref()
            .map(|s| s.iter().map(|s| s.position.0).collect::<Vec<_>>())
    };
    assert_eq!(stops(&written.styles[0]), Some(vec![72.0]));
    assert_eq!(stops(&written.automatic_styles[0]), Some(vec![72.0]));
    let again = import(&written).unwrap();
    assert_eq!(describe(&again), describe(&document));
}

#[test]
fn fmt_16_tab_stops_keep_their_alignment_leader_and_separator() {
    use desk_model::{TabAlignment, TabLeader, TabStop, TabStops};
    let mut document = Document::new_word_processing();
    let default = document.styles().default_paragraph();
    let mut body = ParagraphStyle::new(default, "Body");
    body.paragraph.tab_stops = Some(TabStops::new([
        TabStop::left(Length::from_points(36)),
        TabStop {
            alignment: TabAlignment::Center,
            leader: TabLeader::Dots,
            ..TabStop::left(Length::from_points(100))
        },
        TabStop {
            alignment: TabAlignment::Right,
            leader: TabLeader::Line,
            ..TabStop::left(Length::from_points(200))
        },
        TabStop {
            alignment: TabAlignment::Decimal,
            leader: TabLeader::Dashes,
            decimal: ',',
            ..TabStop::left(Length::from_points(300))
        },
        TabStop {
            leader: TabLeader::Arrows,
            ..TabStop::left(Length::from_points(400))
        },
    ]));
    body.paragraph.default_tab_interval = Some(Length::from_pt(35.43307));
    document.put_style(body).unwrap();
    let bytes = write_odt(&document).unwrap();
    keep("tabs.odt", &bytes);
    let read = read_odt(&bytes).unwrap();
    assert_eq!(describe(&read), describe(&document));
}

#[test]
fn fmt_08_fmt_09_features_of_a_font_name_become_ligatures_and_features() {
    let mut source = odf::TextDocument::default();
    source.styles.push(odf::Style {
        name: "Standard".into(),
        family: odf::Family::Paragraph,
        properties: odf::Properties {
            text: odf::TextProperties {
                font_family: Some("Linux Libertine G:liga=0&smcp&ss02=3".into()),
                font_size: Some(odf::Length(10.0)),
                letter_spacing: Some(odf::Length(1.0)),
                ..odf::TextProperties::default()
            },
            ..odf::Properties::default()
        },
        ..odf::Style::default()
    });
    let document = import(&source).unwrap();
    let styles = document.styles();
    let format = styles.resolve_character(styles.default_paragraph(), None, &CharAttrs::default());
    assert_eq!(&*format.font_family, "Linux Libertine G");
    assert_eq!(format.ligatures, Ligatures::None);
    assert_eq!(format.font_features.get("smcp"), Some(1));
    assert_eq!(format.font_features.get("ss02"), Some(3));
    // A point of spacing at 10 points is a tracking of 10%.
    assert_eq!(format.tracking, 100);
    // And back, as LibreOffice reads it.
    let written = export(&document);
    let standard = written
        .styles
        .iter()
        .find(|s| s.name == "Standard")
        .unwrap();
    assert_eq!(
        standard.properties.text.font_family.as_deref(),
        Some("Linux Libertine G:liga=0&clig=0&smcp&ss02=3")
    );
}

/// The labels of the paragraphs, empty for those outside a list.
fn labels(document: &Document) -> Vec<String> {
    document
        .styles()
        .list_items(document.body().iter())
        .into_iter()
        .map(|item| item.map(|i| i.label).unwrap_or_default())
        .collect()
}

#[test]
fn lst_02_05_lists_are_kept() {
    use desk_model::{Editor, ListLabel, ListStyle, NumberFormat, Position};
    let mut editor = Editor::new(Document::new_word_processing());
    let start = editor.document().start();
    editor
        .edit("Lists", |edit| {
            edit.insert_text(start, "a\nb\nc\nd\ntext\ne\nf\ng\nh")?;
            let at = |edit: &desk_model::Edit, i: usize| {
                Position::new(edit.document().body().get(i).unwrap().id(), 0)
            };
            let legal = edit.list_style_or_add("Legal", ListStyle::legal)?;
            let bullet = edit.list_style_or_add("Bullet", ListStyle::bullet)?;
            let (a, d) = (at(edit, 0), at(edit, 3));
            edit.set_list_style(a, d, Some(legal))?;
            let (b, c) = (at(edit, 1), at(edit, 2));
            edit.change_list_level(b, c, 1, false)?;
            edit.change_list_level(c, c, 1, false)?;
            // Bullets of more than one character, in color, large and
            // raised, after a list that goes on.
            let mut level = edit.document().styles().list(bullet).unwrap().levels[0].clone();
            level.label = ListLabel::bullet("->");
            level.size = 150;
            level.color = Some(Rgba::rgb(200, 0, 0));
            level.raise = Length::from_points(2);
            edit.set_list_level(bullet, 0, level)?;
            let (e, f) = (at(edit, 5), at(edit, 6));
            edit.set_list_style(e, f, Some(bullet))?;
            // The legal list goes on after the bullets, then starts again.
            let (g, h) = (at(edit, 7), at(edit, 8));
            edit.set_list_style(g, h, Some(legal))?;
            edit.set_list_start(h.paragraph, Some(5))?;
            // A paragraph style with a list, and a paragraph with it out
            // of the list.
            let id = edit.new_id();
            let mut style = ParagraphStyle::new(id, "Numbered");
            style.parent = Some(edit.document().styles().default_paragraph());
            style.paragraph.list_style = Some(Some(legal));
            edit.apply(Op::PutStyle {
                style: style.into(),
            })?;
            let text = at(edit, 4);
            edit.set_paragraph_style(text, text, id)?;
            edit.set_list_style(text, text, None)?;
            // Roman numbers from 3.
            let mut level = edit.document().styles().list(legal).unwrap().levels[3].clone();
            level.label = ListLabel::Number {
                format: NumberFormat::LowerRoman,
                prefix: "(".into(),
                suffix: ")".into(),
                tiered: false,
            };
            level.start = 3;
            edit.set_list_level(legal, 3, level)?;
            // A label of 18 points whatever the size of the text (LST-03).
            let mut level = edit.document().styles().list(bullet).unwrap().levels[1].clone();
            level.size = 150;
            level.scale_with_text = false;
            edit.set_list_level(bullet, 1, level)?;
            // An item with a bullet of its own over its list style.
            let f = at(edit, 6);
            edit.change_list_items(f, f, |level| level.label = ListLabel::bullet("*"))
        })
        .unwrap();
    let document = editor.document().clone();
    assert_eq!(
        labels(&document),
        ["1.", "1.1.", "1.1.1.", "2.", "", "->", "*", "3.", "5."]
    );
    let bytes = write_odt(&document).unwrap();
    keep("filters-lists.odt", &bytes);
    let read = read_odt(&bytes).unwrap();
    assert_eq!(labels(&read), labels(&document));
    assert_eq!(describe(&read), describe(&document));
    let again = read_odt(&write_odt(&read).unwrap()).unwrap();
    assert_eq!(describe(&again), describe(&document));
}

#[test]
fn lst_lists_of_pages_are_kept_in_odt() {
    let fixtures =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../corpus/fixtures/pages");
    for name in [
        "lst-02-levels",
        "lst-03-bullets",
        "lst-04-numbered",
        "lst-05-tiered",
    ] {
        let document =
            desk_filters::read_pages_at(&fixtures.join(format!("{name}.pages"))).unwrap();
        let bytes = write_odt(&document).unwrap();
        keep(&format!("filters-{name}.odt"), &bytes);
        let read = read_odt(&bytes).unwrap();
        assert_eq!(labels(&read), labels(&document), "{name}");
        let items = |d: &Document| -> Vec<_> {
            d.styles()
                .list_items(d.body().iter())
                .into_iter()
                .map(|i| i.map(|i| (i.level, i.definition)))
                .collect()
        };
        assert_eq!(items(&read), items(&document), "{name}");
    }
}

#[test]
fn lst_lists_from_other_programs_are_read() {
    // As LibreOffice writes a list formatted directly: an automatic list
    // style with the label alignment mode, nested lists and a header.
    let content = r#"<?xml version="1.0" encoding="UTF-8"?>
<office:document-content xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:style="urn:oasis:names:tc:opendocument:xmlns:style:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" xmlns:fo="urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0" office:version="1.3">
<office:automatic-styles>
<text:list-style style:name="L1">
<text:list-level-style-number text:level="1" style:num-suffix="." style:num-format="1">
<style:list-level-properties text:list-level-position-and-space-mode="label-alignment">
<style:list-level-label-alignment text:label-followed-by="listtab" text:list-tab-stop-position="0.5in" fo:text-indent="-0.25in" fo:margin-left="0.5in"/>
</style:list-level-properties>
</text:list-level-style-number>
<text:list-level-style-bullet text:level="2" text:bullet-char="◦">
<style:list-level-properties text:space-before="0.5in" text:min-label-width="0.25in"/>
</text:list-level-style-bullet>
</text:list-style>
</office:automatic-styles>
<office:body><office:text>
<text:list text:style-name="L1">
<text:list-item><text:p>one</text:p>
<text:list><text:list-item><text:p>sub</text:p></text:list-item></text:list>
</text:list-item>
<text:list-header><text:p>header</text:p></text:list-header>
<text:list-item><text:p>two</text:p></text:list-item>
</text:list>
<text:p>after</text:p>
</office:text></office:body>
</office:document-content>"#;
    let source = odf::read_streams(content, None, None).unwrap();
    let document = import(&source).unwrap();
    assert_eq!(labels(&document), ["1.", "\u{25e6}", "", "2.", ""]);
    let items = document.styles().list_items(document.body().iter());
    let first = items[0].as_ref().unwrap();
    assert_eq!(first.definition.label_indent, Length::from_points(18));
    assert_eq!(first.definition.text_indent, Length::from_points(18));
    assert_eq!(items[1].as_ref().unwrap().level, 1);
    // The header stays in its list, without a number, its text where the
    // text of the items starts; it is written back as a header, in the
    // same list (B-052).
    let header = items[2].as_ref().unwrap();
    assert_eq!((header.level, header.number), (0, None));
    assert_eq!(header.definition.text_indent, Length::from_points(18));
    let written = export(&document);
    let lists: Vec<_> = written.body.iter().map(|p| p.list.clone()).collect();
    let header = lists[2].as_ref().unwrap();
    assert!(header.header && !header.first);
    assert_eq!(header.style, lists[3].as_ref().unwrap().style);
    assert!(!lists[3].as_ref().unwrap().header);
    let again = read_odt(&write_odt(&document).unwrap()).unwrap();
    assert_eq!(labels(&again), ["1.", "\u{25e6}", "", "2.", ""]);
    assert!(again.body().get(2).unwrap().attrs().list_header == Some(true));
}

#[test]
fn lst_lists_in_notes_are_kept() {
    // A footnote of LibreOffice whose text is a numbered list with a
    // header (B-075, B-052).
    let content = r#"<?xml version="1.0" encoding="UTF-8"?>
<office:document-content xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:style="urn:oasis:names:tc:opendocument:xmlns:style:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" xmlns:fo="urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0" office:version="1.3">
<office:automatic-styles>
<text:list-style style:name="L1">
<text:list-level-style-number text:level="1" style:num-suffix=")" style:num-format="a">
<style:list-level-properties text:list-level-position-and-space-mode="label-alignment">
<style:list-level-label-alignment text:label-followed-by="listtab" text:list-tab-stop-position="0.5in" fo:text-indent="-0.25in" fo:margin-left="0.5in"/>
</style:list-level-properties>
</text:list-level-style-number>
</text:list-style>
</office:automatic-styles>
<office:body><office:text>
<text:p>Text<text:note text:id="ftn1" text:note-class="footnote"><text:note-citation>1</text:note-citation><text:note-body>
<text:p>The note.</text:p>
<text:list text:style-name="L1">
<text:list-header><text:p>Two cases:</text:p></text:list-header>
<text:list-item><text:p>one</text:p></text:list-item>
<text:list-item><text:p>two</text:p></text:list-item>
</text:list>
<text:p>Then:</text:p>
<text:list text:style-name="L1">
<text:list-item><text:p>three</text:p></text:list-item>
</text:list>
</text:note-body></text:note> after.</text:p>
</office:text></office:body>
</office:document-content>"#;
    let source = odf::read_streams(content, None, None).unwrap();
    let labels_of_note = |document: &Document| -> Vec<String> {
        let note = document.notes().iter().next().expect("the note is read");
        document
            .styles()
            .list_items(note.paragraphs.iter())
            .into_iter()
            .map(|item| item.map_or("-".into(), |i| i.label))
            .collect()
    };
    let document = import(&source).unwrap();
    // A list after another of its style starts again, as in the body.
    let labels = ["-", "", "a)", "b)", "-", "a)"];
    assert_eq!(labels_of_note(&document), labels);
    let again = read_odt(&write_odt(&document).unwrap()).unwrap();
    assert_eq!(labels_of_note(&again), labels);
}

/// What a note, a header and a text box say of their hyphenation is kept, as
/// that of the body is.
#[test]
fn hyphenation_is_kept_out_of_the_body() {
    use desk_model::{
        FIELD_CHARACTER, Field, Frame, MarginKind, MarginPages, MarginPlace, Note, Object,
        ObjectKind, TextBox,
    };
    let mut document = Document::new_word_processing();
    let body = document.styles().default_paragraph();
    let written = |document: &mut Document, runs| {
        let attrs = ParaAttrs {
            hyphenate: Some(false),
            ..ParaAttrs::default()
        };
        Paragraph::from_runs(document.new_id(), body, attrs, runs).unwrap()
    };
    let place = MarginPlace::new(MarginKind::Header, MarginPages::Default);
    let paragraphs = vec![written(&mut document, vec![Run::new("Header")])];
    document
        .apply(Op::SetHeaderFooter {
            section: None,
            place,
            paragraphs,
        })
        .unwrap();
    let id = document.new_id();
    let mark = Run::with_attrs(
        &FIELD_CHARACTER.to_string(),
        None,
        CharAttrs {
            field: Some(Some(Field::NoteMark { note: id })),
            ..CharAttrs::default()
        },
    );
    let paragraphs = vec![written(&mut document, vec![mark.clone(), Run::new("Note")])].into();
    let note = Note {
        id,
        mark: None,
        paragraphs,
    };
    document
        .apply(Op::SetNote {
            id,
            note: Some(note),
        })
        .unwrap();
    let marked = written(&mut document, vec![Run::new("Body"), mark]);
    document
        .apply(Op::InsertParagraph {
            index: 0,
            paragraph: marked,
        })
        .unwrap();
    let text = TextBox::new(
        vec![written(&mut document, vec![Run::new("Box")])].into(),
        Length::ZERO,
    );
    let object = Object::new(
        document.new_id(),
        ObjectKind::TextBox(text),
        Frame::from_pt(0.0, 0.0, 90.0, 40.0),
    );
    document
        .apply(Op::InsertObject { index: 0, object })
        .unwrap();
    let hyphenated = |document: &Document| {
        let object = document.objects().iter().next().unwrap();
        [
            document.body().get(0).unwrap(),
            &document.notes().iter().next().unwrap().paragraphs[0],
            &document.headers_footers().get(place)[0],
            &object.text_box().unwrap().paragraphs[0],
        ]
        .map(|p| p.attrs().hyphenate)
    };
    let again = read_odt(&write_odt(&document).unwrap()).unwrap();
    assert_eq!(hyphenated(&again), [Some(false); 4]);
}

#[test]
fn lst_a_label_followed_by_a_space_or_nothing_is_kept() {
    // As LibreOffice writes a list whose label is followed by a space, or
    // by nothing, which Pages 15.4 lays out otherwise than after a tab
    // (step 19k of W1).
    let content = r#"<?xml version="1.0" encoding="UTF-8"?>
<office:document-content xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:style="urn:oasis:names:tc:opendocument:xmlns:style:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" xmlns:fo="urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0" office:version="1.3">
<office:automatic-styles>
<text:list-style style:name="L1">
<text:list-level-style-number text:level="1" style:num-suffix="." style:num-format="1">
<style:list-level-properties text:list-level-position-and-space-mode="label-alignment">
<style:list-level-label-alignment text:label-followed-by="space" fo:text-indent="-0.25in" fo:margin-left="0.5in"/>
</style:list-level-properties>
</text:list-level-style-number>
<text:list-level-style-bullet text:level="2" text:bullet-char="-">
<style:list-level-properties text:list-level-position-and-space-mode="label-alignment">
<style:list-level-label-alignment text:label-followed-by="nothing" fo:text-indent="-0.25in" fo:margin-left="0.75in"/>
</style:list-level-properties>
</text:list-level-style-bullet>
</text:list-style>
</office:automatic-styles>
<office:body><office:text>
<text:list text:style-name="L1">
<text:list-item><text:p>one</text:p>
<text:list><text:list-item><text:p>sub</text:p></text:list-item></text:list>
</text:list-item>
</text:list>
</office:text></office:body>
</office:document-content>"#;
    let source = odf::read_streams(content, None, None).unwrap();
    let document = import(&source).unwrap();
    let follows = |d: &Document| -> Vec<_> {
        d.styles()
            .list_items(d.body().iter())
            .into_iter()
            .flatten()
            .map(|i| {
                (
                    i.definition.followed_by,
                    i.definition.label_indent,
                    i.definition.text_indent,
                )
            })
            .collect()
    };
    let read = follows(&document);
    assert_eq!(
        read,
        [
            (
                desk_model::LabelFollow::Space,
                Length::from_points(18),
                Length::from_points(18)
            ),
            (
                desk_model::LabelFollow::Nothing,
                Length::from_points(36),
                Length::from_points(18)
            ),
        ]
    );
    let again = read_odt(&write_odt(&document).unwrap()).unwrap();
    assert_eq!(follows(&again), read);
}

#[test]
fn txt_09_hyphenation_of_styles_and_paragraphs_is_kept() {
    let mut document = Document::new_word_processing();
    let body = document.styles().default_paragraph();
    let hyphenated = document.new_id();
    let mut style = ParagraphStyle::new(hyphenated, "Hyphenated");
    style.parent = Some(body);
    style.paragraph.hyphenate = Some(true);
    document.put_style(style).unwrap();
    let first = document.body().get(0).unwrap().id();
    for (index, (style, attrs)) in [
        (hyphenated, ParaAttrs::default()),
        (
            hyphenated,
            ParaAttrs {
                hyphenate: Some(false),
                ..ParaAttrs::default()
            },
        ),
        (
            body,
            ParaAttrs {
                hyphenate: Some(true),
                ..ParaAttrs::default()
            },
        ),
        (body, ParaAttrs::default()),
    ]
    .into_iter()
    .enumerate()
    {
        let paragraph =
            Paragraph::from_runs(document.new_id(), style, attrs, vec![Run::new("Text")]).unwrap();
        document
            .apply(Op::InsertParagraph {
                index: index + 1,
                paragraph,
            })
            .unwrap();
    }
    document
        .apply(Op::RemoveParagraph { paragraph: first })
        .unwrap();

    let bytes = write_odt(&document).unwrap();
    keep("filters-hyphenation.odt", &bytes);
    let read = read_odt(&bytes).unwrap();
    let hyphenate: Vec<bool> = read
        .body()
        .iter()
        .map(|p| {
            read.styles()
                .resolve_paragraph(p.style(), p.attrs())
                .hyphenate
        })
        .collect();
    assert_eq!(hyphenate, [true, false, true, false]);

    // In a document that is not hyphenated, other programs read that no
    // paragraph is, and Desk what each allows.
    let mut settings = document.text_settings().clone();
    settings.hyphenation = false;
    document.apply(Op::SetTextSettings { settings }).unwrap();
    let bytes = write_odt(&document).unwrap();
    keep("filters-hyphenation-off.odt", &bytes);
    let odf = odf::read_odt(&bytes).unwrap();
    assert!(
        odf.styles
            .iter()
            .chain(&odf.automatic_styles)
            .all(|s| s.properties.text.hyphenate != Some(true))
    );
    let read = read_odt(&bytes).unwrap();
    assert!(!read.text_settings().hyphenation);
    let again: Vec<bool> = read
        .body()
        .iter()
        .map(|p| {
            read.styles()
                .resolve_paragraph(p.style(), p.attrs())
                .hyphenate
        })
        .collect();
    assert_eq!(again, hyphenate);
}

#[test]
fn fmt_10_tracking_keeps_its_part_of_the_size_under_another_size() {
    // A style tracks its text by 10%, and a run of it twice the size: the
    // tracking stays 10% of each size, though ODF writes the spacing of
    // the style in points.
    let mut document = Document::new_word_processing();
    let body = document.styles().default_paragraph();
    let tracked = document.new_id();
    let mut style = ParagraphStyle::new(tracked, "Tracked");
    style.parent = Some(body);
    style.character.tracking = Some(100);
    document.put_style(style).unwrap();
    let first = document.body().get(0).unwrap().id();
    let paragraph = Paragraph::from_runs(
        document.new_id(),
        tracked,
        ParaAttrs::default(),
        vec![
            Run::new("Small "),
            Run::with_attrs(
                "large",
                None,
                CharAttrs {
                    font_size: Some(Length::from_points(24)),
                    ..CharAttrs::default()
                },
            ),
            Run::with_attrs(
                " odd",
                None,
                CharAttrs {
                    font_size: Some(Length::from_pt(9.7)),
                    tracking: Some(33),
                    ..CharAttrs::default()
                },
            ),
        ],
    )
    .unwrap();
    document
        .apply(Op::InsertParagraph {
            index: 1,
            paragraph,
        })
        .unwrap();
    document
        .apply(Op::RemoveParagraph { paragraph: first })
        .unwrap();
    let read = read_odt(&write_odt(&document).unwrap()).unwrap();
    let paragraph = read.body().get(0).unwrap();
    for run in paragraph.runs() {
        let format = read
            .styles()
            .resolve_character(paragraph.style(), run.style, &run.attrs);
        let expected = if run.text() == " odd" { 33 } else { 100 };
        assert_eq!(format.tracking, expected, "{}", run.text());
    }
}

#[test]
fn fmt_15_documents_of_other_programs_add_the_spaces_between_paragraphs() {
    let foreign = odf::TextDocument::default();
    let document = import(&foreign).unwrap();
    assert_eq!(document.text_settings().spacing, ParagraphSpacing::Sum);
    // Desk says it takes the larger, so its documents keep that.
    let mine = Document::new_word_processing();
    let read = read_odt(&write_odt(&mine).unwrap()).unwrap();
    assert_eq!(read.text_settings().spacing, ParagraphSpacing::Larger);
}

/// The page setup and, for each paragraph, its column break and the
/// section or layout it starts.
fn structure(document: &Document) -> (PageSetup, Vec<(bool, Option<desk_model::Start>, bool)>) {
    let styles = document.styles();
    let paragraphs = document
        .body()
        .iter()
        .map(|p| {
            let format = styles.resolve_paragraph(p.style(), p.attrs());
            (
                format.column_break_before,
                format.start.as_deref().copied(),
                format.page_break_before,
            )
        })
        .collect();
    (*document.page_setup(), paragraphs)
}

/// Whether columns are the same, within a ten-thousandth of their width.
fn same_columns(a: &desk_model::Columns, b: &desk_model::Columns, name: &str) {
    assert_eq!((a.count, a.equal), (b.count, b.equal), "{name}");
    for (s, t) in a.spans(1000.0).iter().zip(b.spans(1000.0)) {
        assert!(
            (s.0 - t.0).abs() < 0.1 && (s.1 - t.1).abs() < 0.1,
            "{name}: {a:?} {b:?}"
        );
    }
}

#[test]
fn est_07_to_est_18_layouts_sections_and_facing_pages_are_kept() {
    let fixtures =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../corpus/fixtures/pages");
    for name in [
        "est-07-08-columns.pages",
        "est-09-10-layouts.pages",
        "est-11-facing-pages.pages",
        "est-16-18-sections.pages",
    ] {
        let document = desk_filters::read_pages_at(&fixtures.join(name)).unwrap();
        let bytes = write_odt(&document).unwrap();
        keep(&name.replace(".pages", ".odt"), &bytes);
        let read = read_odt(&bytes).unwrap();
        let (setup, paragraphs) = structure(&document);
        let (read_setup, read_paragraphs) = structure(&read);
        assert_eq!(
            PageSetup {
                layout: setup.layout,
                ..read_setup
            },
            setup,
            "{name}"
        );
        same_columns(&read_setup.layout.columns, &setup.layout.columns, name);
        // Columns come back within a millionth of the width.
        for (a, b) in read_paragraphs.iter().zip(&paragraphs) {
            assert_eq!((a.0, a.2), (b.0, b.2), "{name}");
            match (a.1, b.1) {
                (Some(x), Some(y)) => {
                    let (lx, ly) = (x.layout(), y.layout());
                    same_columns(&lx.columns, &ly.columns, name);
                    assert_eq!(
                        (
                            lx.before,
                            lx.after,
                            lx.left,
                            lx.right,
                            lx.new_page,
                            lx.balanced
                        ),
                        (
                            ly.before,
                            ly.after,
                            ly.left,
                            ly.right,
                            ly.new_page,
                            ly.balanced
                        ),
                        "{name}"
                    );
                    assert_eq!(
                        matches!(x, desk_model::Start::Section(..)),
                        matches!(y, desk_model::Start::Section(..)),
                        "{name}"
                    );
                    if let (desk_model::Start::Section(s, _), desk_model::Start::Section(t, _)) =
                        (x, y)
                    {
                        assert_eq!(s, t, "{name}");
                    }
                }
                (x, y) => assert_eq!(x, y, "{name}"),
            }
        }
        assert_eq!(read_paragraphs.len(), paragraphs.len(), "{name}");
    }
}

#[test]
fn est_07_est_18_columns_and_page_numbers_of_other_programs_are_read() {
    let content = r#"<office:document-content
    xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0"
    xmlns:style="urn:oasis:names:tc:opendocument:xmlns:style:1.0"
    xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0"
    xmlns:fo="urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0">
<office:automatic-styles>
<style:style style:name="P1" style:family="paragraph"><style:paragraph-properties fo:break-before="page" style:page-number="7"/></style:style>
<style:style style:name="S1" style:family="section"><style:section-properties><style:columns fo:column-count="2" fo:column-gap="0.5in"/></style:section-properties></style:style>
</office:automatic-styles>
<office:body><office:text>
<text:p>One</text:p>
<text:section text:name="A" text:style-name="S1"><text:p>Two</text:p></text:section>
<text:p>Three</text:p>
<text:p text:style-name="P1">Four</text:p>
</office:text></office:body></office:document-content>"#;
    let document = import(&odf::read_streams(content, None, None).unwrap()).unwrap();
    let (_, paragraphs) = structure(&document);
    let starts: Vec<Option<desk_model::Start>> = paragraphs.iter().map(|p| p.1).collect();
    assert_eq!(starts[0], None);
    let Some(desk_model::Start::Layout(two)) = starts[1] else {
        panic!("{starts:?}");
    };
    assert_eq!(two.columns.count, 2);
    // Columns of ODF end at the same height unless told not to (PXV-12).
    assert!(two.balanced);
    assert_eq!(
        starts[2],
        Some(desk_model::Start::Layout(desk_model::Layout::default()))
    );
    let Some(desk_model::Start::Section(section, _)) = starts[3] else {
        panic!("{starts:?}");
    };
    assert_eq!(section.first_number, Some(7));
}

#[test]
fn pxv_12_columns_of_selected_text_are_kept() {
    use desk_model::Columns;
    let mut document = Document::new_word_processing();
    let first = document.body().get(0).unwrap().id();
    document
        .transact("Text", |edit| {
            edit.insert_text(desk_model::Position::new(first, 0), "a\nb\nc\nd")?;
            let two = Columns::equal(2, Columns::DEFAULT_GAP);
            edit.set_columns_between(1, 1, two)?;
            edit.set_columns_between(3, 3, two)
        })
        .unwrap();
    let read = read_odt(&write_odt(&document).unwrap()).unwrap();
    let balanced = |d: &Document| -> Vec<(usize, bool)> {
        (0..d.body().len())
            .map(|i| d.layout_at(i))
            .map(|(_, l)| (usize::from(l.columns.count), l.balanced))
            .collect()
    };
    assert_eq!(
        balanced(&document),
        [(1, false), (2, true), (1, false), (2, false)]
    );
    assert_eq!(balanced(&read), balanced(&document));
}

#[test]
fn est_13_est_14_notes_are_kept() {
    use desk_model::{FIELD_CHARACTER, Field, Note, NoteFormat, NoteKind, NoteNumbering};
    let mut document = Document::new_word_processing();
    let body = document.styles().default_paragraph();
    let first = document.body().get(0).unwrap().id();
    let marked = |note| CharAttrs {
        field: Some(Some(Field::NoteMark { note })),
        baseline: Some(Baseline::Superscript),
        ..CharAttrs::default()
    };
    let mark = FIELD_CHARACTER.to_string();
    let numbered = document.new_id();
    let own = document.new_id();
    for (note, own_mark, text) in [
        (numbered, None, "A numbered note."),
        (own, Some("**"), "A note with a mark of its own."),
    ] {
        let id = document.new_id();
        let paragraph = Paragraph::from_runs(
            id,
            body,
            ParaAttrs::default(),
            vec![Run::with_attrs(&mark, None, marked(note)), Run::new(text)],
        )
        .unwrap();
        document
            .apply(Op::SetNote {
                id: note,
                note: Some(Note {
                    id: note,
                    mark: own_mark.map(Into::into),
                    paragraphs: vec![paragraph].into(),
                }),
            })
            .unwrap();
    }
    let id = document.new_id();
    let paragraph = Paragraph::from_runs(
        id,
        body,
        ParaAttrs::default(),
        vec![
            Run::new("Two notes"),
            Run::with_attrs(&mark, None, marked(numbered)),
            Run::new(" here"),
            Run::with_attrs(&mark, None, marked(own)),
        ],
    )
    .unwrap();
    document
        .apply(Op::InsertParagraph {
            index: 1,
            paragraph,
        })
        .unwrap();
    document
        .apply(Op::RemoveParagraph { paragraph: first })
        .unwrap();
    let mut settings = document.text_settings().clone();
    settings.notes.kind = NoteKind::SectionEndnotes;
    settings.notes.format = NoteFormat::Symbols;
    settings.notes.numbering = NoteNumbering::Page;
    settings.notes.gap = Length::from_points(20);
    document.apply(Op::SetTextSettings { settings }).unwrap();

    let bytes = write_odt(&document).unwrap();
    keep("filters-notes.odt", &bytes);
    let read = read_odt(&bytes).unwrap();
    assert_eq!(read.text_settings().notes, document.text_settings().notes);
    // The body refers to each note where it did, and each note keeps its
    // text, after its mark, and its mark of its own.
    let refs: Vec<_> = read
        .body()
        .get(0)
        .unwrap()
        .runs()
        .filter_map(|r| match &r.attrs.field {
            Some(Some(Field::NoteMark { note })) => Some(*note),
            _ => None,
        })
        .collect();
    assert_eq!(refs.len(), 2);
    assert_eq!(
        read.body()
            .get(0)
            .unwrap()
            .text()
            .replace(FIELD_CHARACTER, ""),
        "Two notes here"
    );
    let notes: Vec<_> = refs
        .iter()
        .map(|id| read.notes().get(*id).unwrap())
        .collect();
    assert_eq!(notes[0].mark, None);
    assert_eq!(notes[1].mark.as_deref(), Some("**"));
    for (note, text) in notes
        .iter()
        .zip(["A numbered note.", "A note with a mark of its own."])
    {
        let paragraph = &note.paragraphs[0];
        let runs: Vec<_> = paragraph.runs().collect();
        assert_eq!(
            runs[0].attrs.field,
            Some(Some(Field::NoteMark { note: note.id }))
        );
        assert_eq!(paragraph.text().replace(FIELD_CHARACTER, ""), text);
    }
}

#[test]
fn est_22_to_est_26_tables_of_contents_links_and_bookmarks_are_kept() {
    use desk_model::{Editor, FIELD_CHARACTER, Field, Position, TocLevel, TocSettings};
    let mut editor = Editor::new(Document::new_word_processing());
    let start = editor.document().start();
    editor
        .edit("Setup", |edit| {
            let mut ids = vec![start.paragraph];
            let mut at = edit.insert_text(start, "Chapter one")?;
            for text in ["See the site or the chapter", "Chapter two"] {
                at = edit.split_paragraph(at)?;
                ids.push(at.paragraph);
                at = edit.insert_text(at, text)?;
            }
            let heading = edit.new_paragraph_style("Heading", start, start, false)?;
            let entry = edit.new_paragraph_style("TOC Heading", start, start, false)?;
            for &id in [ids[0], ids[2]].iter() {
                edit.set_paragraph_style(Position::new(id, 0), Position::new(id, 0), heading)?;
            }
            let link = |url: &str| CharAttrs {
                link: Some(Some(url.into())),
                ..CharAttrs::default()
            };
            edit.set_character_attrs(
                Position::new(ids[1], 8),
                Position::new(ids[1], 12),
                &link("https://example.com/"),
            )?;
            edit.set_character_attrs(
                Position::new(ids[1], 20),
                Position::new(ids[1], 27),
                &link("#Two"),
            )?;
            edit.set_character_attrs(
                Position::new(ids[2], 0),
                Position::new(ids[2], 11),
                &CharAttrs {
                    bookmark: Some(Some("Two".into())),
                    ..CharAttrs::default()
                },
            )?;
            let mut settings = edit.document().text_settings().clone();
            settings.toc = TocSettings {
                levels: vec![TocLevel {
                    style: heading,
                    entry,
                    page_number: true,
                }],
                page_links: true,
            };
            settings.links_inactive = true;
            edit.set_text_settings(settings)?;
            edit.insert_table_of_contents(0, desk_model::TocScope::Document)
        })
        .unwrap();
    let document = editor.document();

    let bytes = write_odt(document).unwrap();
    keep("filters-toc.odt", &bytes);
    let read = read_odt(&bytes).unwrap();
    assert!(read.text_settings().links_inactive);
    let name = |d: &Document, id| d.styles().get(id).unwrap().name().to_owned();
    let levels: Vec<_> = read
        .text_settings()
        .toc
        .levels
        .iter()
        .map(|l| (name(&read, l.style), name(&read, l.entry), l.page_number))
        .collect();
    assert_eq!(
        levels,
        [("Heading".to_owned(), "TOC Heading".to_owned(), true)]
    );
    let body: Vec<_> = read.body().iter().collect();
    assert_eq!(body.len(), 5);
    // The entries keep their text, and their page fields the headings
    // they list.
    for (entry, (target, text)) in body[..2]
        .iter()
        .zip([(2, "Chapter one"), (4, "Chapter two")])
    {
        assert_eq!(
            entry.attrs().toc_entry.flatten().unwrap().target,
            Some(body[target].id())
        );
        assert_eq!(entry.text(), format!("{text}\t{FIELD_CHARACTER}"));
        let field = entry.runs().find_map(|r| r.attrs.field.clone().flatten());
        assert_eq!(
            field,
            Some(Field::PageOf {
                paragraph: body[target].id()
            })
        );
    }
    let attrs = |p: &Paragraph, text: &str| -> CharAttrs {
        let at = p.text().find(text).unwrap();
        p.format_at(at + 1).1
    };
    assert_eq!(
        attrs(body[3], "site").link.flatten().as_deref(),
        Some("https://example.com/")
    );
    assert_eq!(
        attrs(body[3], "chapter").link.flatten().as_deref(),
        Some("#Two")
    );
    assert_eq!(attrs(body[3], "See").link, None);
    assert_eq!(
        attrs(body[4], "Chapter").bookmark.flatten().as_deref(),
        Some("Two")
    );
}

#[test]
fn est_12_est_16_est_27_sections_keep_their_headers_and_fields_their_formats() {
    use desk_model::{
        Editor, FIELD_CHARACTER, Field, MarginKind, MarginPages, MarginPlace, NumberFormat,
        Position, Section, Start,
    };
    let mut editor = Editor::new(Document::new_word_processing());
    let start = editor.document().start();
    let header = MarginPlace::new(MarginKind::Header, MarginPages::Default);
    let second = editor
        .edit("Setup", |edit| {
            let at = edit.insert_text(start, "One")?;
            let at = edit.split_paragraph(at)?;
            edit.insert_text(at, "Two")?;
            let mut setup = *edit.document().page_setup();
            setup.headers = true;
            edit.set_page_setup(setup)?;
            let body = edit.document().styles().default_paragraph();
            let field = |field| {
                Run::with_attrs(
                    &FIELD_CHARACTER.to_string(),
                    None,
                    CharAttrs {
                        field: Some(Some(field)),
                        ..CharAttrs::default()
                    },
                )
            };
            let first = Paragraph::from_runs(
                edit.new_id(),
                body,
                ParaAttrs::default(),
                [
                    Run::new("Page "),
                    field(Field::PageNumber {
                        format: NumberFormat::LowerRoman,
                    }),
                    Run::new(" "),
                    field(Field::DateTime {
                        pattern: "y".into(),
                        shown: "2026".into(),
                        update: true,
                    }),
                    Run::new(" "),
                    field(Field::FileName {
                        shown: "Notes".into(),
                        path: false,
                        extension: false,
                    }),
                ],
            )?;
            edit.set_header_footer(header, vec![first])?;
            edit.set_paragraph_attrs(
                Position::new(at.paragraph, 0),
                Position::new(at.paragraph, 0),
                &ParaAttrs {
                    start: Some(Some(std::sync::Arc::new(Start::Section(
                        Section {
                            own_margins: true,
                            ..Section::default()
                        },
                        desk_model::Layout::default(),
                    )))),
                    ..ParaAttrs::default()
                },
            )?;
            let own = Paragraph::from_runs(
                edit.new_id(),
                body,
                ParaAttrs::default(),
                [Run::new("Chapter two")],
            )?;
            edit.set_section_header_footer(Some(at.paragraph), header, vec![own])?;
            Ok(at.paragraph)
        })
        .unwrap();
    let document = editor.document();
    assert_eq!(document.headers_section(1), Some(second));

    let bytes = write_odt(document).unwrap();
    keep("filters-section-headers.odt", &bytes);
    let read = read_odt(&bytes).unwrap();
    let second = read.body().get(1).unwrap().id();
    assert_eq!(read.headers_section(1), Some(second));
    assert_eq!(read.headers_section(0), None);
    assert_eq!(
        read.section_headers_footers(Some(second)).get(header)[0].text(),
        "Chapter two"
    );
    let fields: Vec<Field> = read.headers_footers().get(header)[0]
        .runs()
        .filter_map(|r| r.attrs.field.clone().flatten())
        .collect();
    assert_eq!(
        fields,
        [
            Field::PageNumber {
                format: NumberFormat::LowerRoman
            },
            Field::DateTime {
                pattern: "y".into(),
                shown: "2026".into(),
                update: true,
            },
            Field::FileName {
                shown: "Notes".into(),
                path: false,
                extension: false,
            },
        ]
    );
}

#[test]
fn est_13_notes_follow_the_configuration_of_other_apps() {
    use desk_model::{NoteFormat, NoteNumbering};
    let source = odf::TextDocument {
        notes_configuration: vec![odf::NotesConfiguration {
            class: "footnote".into(),
            num_format: Some("i".into()),
            start_numbering_at: Some("page".into()),
            footnotes_position: Some("page".into()),
        }],
        ..odf::TextDocument::default()
    };
    let document = import(&source).unwrap();
    let notes = document.text_settings().notes;
    assert_eq!(notes.format, NoteFormat::Roman);
    assert_eq!(notes.numbering, NoteNumbering::Page);
    // And Desk writes it for them.
    let out = export(&document);
    let footnotes = out
        .notes_configuration
        .iter()
        .find(|c| c.class == "footnote")
        .unwrap();
    assert_eq!(footnotes.num_format.as_deref(), Some("i"));
    assert_eq!(footnotes.start_numbering_at.as_deref(), Some("page"));
}

#[test]
fn est_12_the_header_margin_is_kept_while_headers_are_off() {
    use desk_model::{Editor, Length};
    let mut editor = Editor::new(desk_model::Document::new_word_processing());
    editor
        .edit("Margins", |edit| {
            let mut setup = *edit.document().page_setup();
            setup.headers = false;
            setup.footers = false;
            setup.header_margin = Length::from_points(20);
            setup.footer_margin = Length::from_points(50);
            edit.set_page_setup(setup)
        })
        .unwrap();
    let read = read_odt(&write_odt(editor.document()).unwrap()).unwrap();
    let setup = read.page_setup();
    assert!(!setup.headers && !setup.footers);
    assert_eq!(setup.header_margin, Length::from_points(20));
    assert_eq!(setup.footer_margin, Length::from_points(50));
    assert_eq!(setup.margin_top, editor.document().page_setup().margin_top);
}

#[test]
fn int_08_doc_16_the_view_is_kept_in_the_settings() {
    let mut document = Document::new_word_processing();
    assert_eq!(
        read_odt(&write_odt(&document).unwrap()).unwrap().view(),
        None
    );
    for view in [
        desk_model::ViewSettings {
            zoom: desk_model::ViewZoom::Percent(150),
            two_pages: true,
            outline: false,
            outline_options: desk_model::OutlineOptions::default(),
            markup: desk_model::Markup::Markup,
        },
        desk_model::ViewSettings {
            zoom: desk_model::ViewZoom::FitWidth,
            two_pages: false,
            outline: true,
            // What the outline shows, which is also what it prints
            // (TXT-14).
            outline_options: desk_model::OutlineOptions {
                levels: Some(2),
                first_line: true,
                thumbnails: true,
            },
            // How tracked changes show (W148, REV-04).
            markup: desk_model::Markup::WithoutDeletions,
        },
        desk_model::ViewSettings {
            zoom: desk_model::ViewZoom::FitPage,
            two_pages: false,
            outline: false,
            outline_options: desk_model::OutlineOptions::default(),
            markup: desk_model::Markup::Final,
        },
    ] {
        document.set_view(Some(view));
        let bytes = write_odt(&document).unwrap();
        // With the items of LibreOffice: 3 is the width of the page.
        let odf = export(&document).view;
        if view.zoom == desk_model::ViewZoom::FitWidth {
            assert_eq!(odf.zoom_type, Some(3));
        }
        assert_eq!(odf.columns, Some(if view.two_pages { 2 } else { 1 }));
        assert_eq!(read_odt(&bytes).unwrap().view(), Some(view));
    }
}

/// A PNG of one pixel.
fn pixel_png() -> Vec<u8> {
    let mut bytes = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut bytes, 1, 1);
        encoder.set_color(png::ColorType::Rgba);
        let mut writer = encoder.write_header().unwrap();
        writer.write_image_data(&[10, 20, 30, 255]).unwrap();
    }
    bytes
}

/// A document with objects of every kind, fixed on pages and moving with
/// paragraphs.
fn with_objects() -> Document {
    use desk_model::{
        Anchor, Fill, Frame, Object, ObjectKind, Picture, Shape, Stroke, TextBox, Wrap,
    };
    use std::sync::Arc;
    let mut editor = desk_model::Editor::new(Document::new_word_processing());
    let start = editor.document().start();
    editor
        .edit("Objects", |edit| {
            let at = edit.insert_text(start, "First")?;
            let at = edit.split_paragraph(at)?;
            let second = at.paragraph;
            edit.insert_text(at, "Second")?;
            let style = edit.document().styles().default_paragraph();
            let mut square = Object::new(
                edit.new_id(),
                ObjectKind::Shape(Shape::RoundedRectangle {
                    radius: Length::from_points(5),
                }),
                Frame::from_pt(100.0, 200.0, 50.0, 30.0),
            );
            square.anchor = Anchor::Page(1);
            square.rotation = 3000;
            square.flip_horizontal = true;
            square.locked = true;
            square.wrap = Wrap::Left;
            square.wrap_margin = Length::from_points(6);
            square.wrap_threshold = 30;
            square.contour = square.shape_contour();
            square.style.fill = Some(Fill::Color(Rgba::rgb(200, 10, 20)));
            square.style.stroke = Some(Stroke {
                style: BorderStyle::Dashed,
                ..Stroke::new(Rgba::rgb(0, 0, 255), Length::from_points(2))
            });
            square.style.shadow = Some(desk_model::ObjectShadow {
                color: Rgba::rgb(0, 80, 0),
                opacity: 50,
                ..desk_model::ObjectShadow::default()
            });
            square.style.opacity = 80;
            square.style.reflection = Some(35);
            edit.add_object(square)?;
            let mut ellipse = Object::new(
                edit.new_id(),
                ObjectKind::Shape(Shape::Ellipse),
                Frame::from_pt(90.0, 12.0, 40.0, 40.0),
            );
            ellipse.anchor = Anchor::Paragraph(second, desk_model::Pin::START);
            ellipse.wrap = Wrap::Behind;
            // The contact shadow of Pages 15.4, seen from 30 degrees
            // (B-098).
            ellipse.style.shadow = Some(desk_model::ObjectShadow {
                kind: desk_model::ShadowKind::Contact { perspective: 3000 },
                ..desk_model::ObjectShadow::default()
            });
            ellipse.style.fill = Some(Fill::Gradient {
                from: Rgba::rgb(255, 200, 0),
                to: Rgba::rgb(0, 0, 120),
                angle: 4500,
            });
            let typed = Paragraph::from_runs(
                edit.new_id(),
                style,
                ParaAttrs::default(),
                [Run::new("In an oval")],
            )?;
            let mut inside = TextBox::in_shape(Arc::from([typed]));
            inside.columns = desk_model::Columns::equal(2, 40_000);
            inside.vertical = desk_model::VerticalAlignment::Bottom;
            inside.inset = Length::from_points(2);
            ellipse.text = Some(inside);
            edit.add_object(ellipse)?;
            let mut line = Object::new(
                edit.new_id(),
                ObjectKind::Shape(Shape::Line { rising: true }),
                Frame::from_pt(10.0, 20.0, 100.0, 50.0),
            );
            line.style.stroke = Some(Stroke {
                start: desk_model::LineEnd::Circle,
                end: desk_model::LineEnd::Arrow,
                ..Stroke::new(Rgba::BLACK, Length::from_points(1))
            });
            line.wrap = Wrap::Through;
            edit.add_object(line)?;
            // A line drawn right to left keeps its start the start
            // (OBJ-29): it is flipped across, and ODF says so by the
            // order of its points.
            let mut back = Object::new(
                edit.new_id(),
                ObjectKind::Shape(Shape::Line { rising: false }),
                Frame::from_pt(10.0, 90.0, 80.0, 30.0),
            );
            back.flip_horizontal = true;
            back.style.shadow = Some(desk_model::ObjectShadow {
                kind: desk_model::ShadowKind::Curved { curvature: -40 },
                ..desk_model::ObjectShadow::default()
            });
            back.style.stroke = Some(Stroke {
                end: desk_model::LineEnd::Arrow,
                ..Stroke::new(Rgba::BLACK, Length::from_points(1))
            });
            edit.add_object(back)?;
            let mut tiled = Object::new(
                edit.new_id(),
                ObjectKind::Shape(Shape::Ellipse),
                Frame::from_pt(200.0, 20.0, 60.0, 40.0),
            );
            tiled.style.fill = Some(Fill::Image {
                picture: Picture::from_png(pixel_png()).unwrap(),
                mode: desk_model::ImageFill::ScaleToFit,
                // A tint at 40 percent (OBJ-42).
                tint: Some(Rgba {
                    a: 102,
                    ..Rgba::rgb(0, 128, 0)
                }),
            });
            edit.add_object(tiled)?;
            let bold = CharAttrs {
                weight: Some(FontWeight::BOLD),
                ..CharAttrs::default()
            };
            let paragraph = Paragraph::from_runs(
                edit.new_id(),
                style,
                ParaAttrs {
                    alignment: Some(Alignment::Center),
                    ..ParaAttrs::default()
                },
                [Run::new("In a "), Run::with_attrs("box", None, bold)],
            )?;
            let mut text_box = TextBox::new(Arc::from([paragraph]), Length::from_points(4));
            text_box.vertical = desk_model::VerticalAlignment::Middle;
            // One column 40 points wide and one of 63, 9 apart.
            text_box.columns = desk_model::Columns {
                equal: false,
                ..desk_model::Columns::equal(2, 0)
            };
            text_box.columns.widths[..2].copy_from_slice(&[357_143, 562_500]);
            text_box.columns.gaps[0] = 80_357;
            let mut text = Object::new(
                edit.new_id(),
                ObjectKind::TextBox(text_box),
                Frame::from_pt(300.0, 400.0, 120.0, 60.0),
            );
            text.wrap = Wrap::AboveAndBelow;
            let first_box = text.id;
            edit.add_object(text)?;
            let style = edit.document().styles().default_paragraph();
            let empty = Paragraph::new(edit.new_id(), style);
            let linked = Object::new(
                edit.new_id(),
                ObjectKind::TextBox(TextBox::new(Arc::from([empty]), Length::from_points(4))),
                Frame::from_pt(300.0, 500.0, 120.0, 60.0),
            );
            let linked_id = linked.id;
            edit.add_object(linked)?;
            edit.link_text_box(first_box, linked_id)?;
            // A box alone in a thread of Pages (W091).
            let style = edit.document().styles().default_paragraph();
            let empty = Paragraph::new(edit.new_id(), style);
            let alone = Object::new(
                edit.new_id(),
                ObjectKind::TextBox(TextBox::new(Arc::from([empty]), Length::from_points(4))),
                Frame::from_pt(300.0, 600.0, 120.0, 60.0),
            );
            let alone_id = alone.id;
            edit.add_object(alone)?;
            edit.start_text_box_thread(alone_id)?;
            let mut picture = Picture::from_png(pixel_png()).unwrap();
            picture.name = Some("praia do sul.jpg".into());
            let mut image = Object::new(
                edit.new_id(),
                ObjectKind::Image(picture),
                Frame::from_pt(50.0, 600.0, 80.0, 80.0),
            );
            image.wrap = Wrap::Largest;
            image.contour = Some(Arc::from([(0, 0), (10_000, 0), (5_000, 10_000)]));
            // A second part apart, written as a path (B-047).
            image.contour_parts =
                Arc::from([Arc::from([(6_000, 6_000), (9_000, 6_000), (9_000, 9_000)])]);
            image.picture = desk_model::PictureSettings {
                mask: Some(Frame::from_pt(-10.0, -20.0, 120.0, 100.0)),
                mask_shape: None,
                alpha: Arc::from([
                    desk_model::AlphaSeed {
                        x: 0,
                        y: 0,
                        tolerance: 25,
                    },
                    desk_model::AlphaSeed {
                        x: 10_000,
                        y: 5_000,
                        tolerance: 40,
                    },
                ]),
                alpha_kept: Some(Arc::from([
                    Arc::from([(0, 0), (10_000, 0), (10_000, 10_000), (0, 10_000)]),
                    Arc::from([(2_000, 2_000), (4_000, 2_000), (3_000, 4_000)]),
                ])),
                adjust: desk_model::Adjustments {
                    brightness: 10,
                    contrast: -20,
                    saturation: 30,
                    exposure: -5,
                    temperature: 40,
                    tint: -50,
                    sharpness: 25,
                    black: 12,
                    white: 240,
                    middle: 103,
                    highlights: 35,
                    shadows: 45,
                    denoise: 15,
                    enhance: Some((20, 5)),
                },
                description: Some(Arc::from("A cropped picture")),
            };
            edit.add_object(image)?;
            let mut triangle = Object::new(
                edit.new_id(),
                ObjectKind::Shape(Shape::triangle()),
                Frame::from_pt(100.0, 5.0, 20.0, 20.0),
            );
            let style = edit.document().styles().default_paragraph();
            let typed =
                Paragraph::from_runs(edit.new_id(), style, ParaAttrs::default(), [Run::new("Up")])?;
            triangle.text = Some(TextBox::in_shape(Arc::from([typed])));
            let circle = Object::new(
                edit.new_id(),
                ObjectKind::Shape(Shape::Ellipse),
                Frame::from_pt(130.0, 5.0, 20.0, 20.0),
            );
            let mut group = Object::new(
                edit.new_id(),
                ObjectKind::Group(Arc::from([triangle, circle])),
                Frame::from_pt(100.0, 5.0, 50.0, 20.0),
            );
            group.anchor = Anchor::Paragraph(second, desk_model::Pin::START);
            edit.add_object(group)
        })
        .unwrap();
    editor.document().clone()
}

/// The objects of a document without their identifiers, with the
/// paragraphs they move with by index and the text of text boxes.
fn objects(document: &Document) -> Vec<String> {
    let index = |id| {
        document
            .body()
            .iter()
            .position(|p| p.id() == id)
            .or_else(|| document.objects().index_of(id).map(|i| 1000 + i))
    };
    fn strip(
        o: &desk_model::Object,
        index: &dyn Fn(desk_model::NodeId) -> Option<usize>,
    ) -> String {
        let mut o = o.clone();
        let anchor = match o.anchor {
            desk_model::Anchor::Paragraph(id, pin) => format!("paragraph {:?} {pin:?}", index(id)),
            desk_model::Anchor::Page(page) => format!("page {page}"),
            desk_model::Anchor::InText => "in the text".to_owned(),
            desk_model::Anchor::Master(..) => "on the master".to_owned(),
            desk_model::Anchor::Sheet(_) => "on a sheet".to_owned(),
        };
        // The columns to a tenth of a point.
        let columns = |t: &desk_model::TextBox| {
            let spans = t.columns.spans(100.0);
            let spans = spans.iter().map(|&(x, w)| (x.round(), w.round()));
            format!("{:?} {}", spans.collect::<Vec<_>>(), t.columns.equal)
        };
        let kind = match &o.kind {
            desk_model::ObjectKind::TextBox(t) => format!(
                "text {:?} inset {:?} {:?} columns {} next {:?}",
                t.paragraphs.iter().map(|p| p.text()).collect::<Vec<_>>(),
                t.inset,
                t.vertical,
                columns(t),
                t.next.map(index),
            ),
            desk_model::ObjectKind::Group(g) => {
                format!(
                    "group {:?}",
                    g.iter().map(|o| strip(o, index)).collect::<Vec<_>>()
                )
            }
            other => format!("{other:?}"),
        };
        let text = o.text.take().map(|t| {
            format!(
                "with text {:?} inset {:?} {:?} columns {}",
                t.paragraphs.iter().map(|p| p.text()).collect::<Vec<_>>(),
                t.inset,
                t.vertical,
                columns(&t),
            )
        });
        let kind = format!("{kind} {text:?}");
        o.id = desk_model::NodeId::new(1).unwrap();
        o.kind = desk_model::ObjectKind::Shape(desk_model::Shape::Rectangle);
        o.anchor = desk_model::Anchor::Page(0);
        // Positions to a hundredth of a point, as ODF writes thousandths.
        let round = |l: Length| Length::from_pt((l.to_pt() * 100.0).round() / 100.0);
        o.frame = desk_model::Frame {
            x: round(o.frame.x),
            y: round(o.frame.y),
            width: round(o.frame.width),
            height: round(o.frame.height),
        };
        format!("{kind} {anchor} {o:?}")
    }
    document
        .objects()
        .iter()
        .map(|o| strip(o, &index))
        .collect()
}

#[test]
fn obj_01_obj_08_obj_13_obj_17_objects_are_kept_in_odt() {
    let document = with_objects();
    let bytes = write_odt(&document).unwrap();
    keep("obj-objects.odt", &bytes);
    let read = read_odt(&bytes).unwrap();
    assert_eq!(objects(&read), objects(&document));
    // The formatting of the text of a text box is kept.
    let Some(text) = read.objects().iter().find_map(|o| match &o.kind {
        desk_model::ObjectKind::TextBox(text) => Some(text),
        _ => None,
    }) else {
        panic!("a text box");
    };
    let paragraph = &text.paragraphs[0];
    assert_eq!(paragraph.attrs().alignment, Some(Alignment::Center));
    assert_eq!(
        paragraph.runs().last().unwrap().attrs.weight,
        Some(FontWeight::BOLD)
    );
}

#[test]
fn obj_08_shapes_of_other_programs_are_read() {
    let content = r##"<?xml version="1.0" encoding="UTF-8"?>
<office:document-content xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0"
  xmlns:style="urn:oasis:names:tc:opendocument:xmlns:style:1.0"
  xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0"
  xmlns:draw="urn:oasis:names:tc:opendocument:xmlns:drawing:1.0"
  xmlns:fo="urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0"
  xmlns:svg="urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0" office:version="1.3">
 <office:automatic-styles>
  <style:style style:name="gr1" style:family="graphic">
   <style:graphic-properties draw:fill="solid" draw:fill-color="#729fcf" svg:stroke-color="#3465a4"
     style:wrap="dynamic" style:horizontal-rel="paragraph"/>
  </style:style>
 </office:automatic-styles>
 <office:body><office:text>
  <text:p>Text<draw:custom-shape text:anchor-type="paragraph" draw:z-index="0" draw:style-name="gr1"
     svg:width="2cm" svg:height="1cm" svg:x="1cm" svg:y="0.5cm"
     draw:transform="rotate (1.5707963267949) translate (1cm 3cm)">
    <text:p>Peak</text:p>
    <draw:enhanced-geometry draw:type="isosceles-triangle"/>
   </draw:custom-shape></text:p>
 </office:text></office:body>
</office:document-content>"##;
    let source = odf::read_streams(content, None, None).unwrap();
    let document = import(&source).unwrap();
    let object = document.objects().iter().next().unwrap();
    assert_eq!(
        object.kind,
        desk_model::ObjectKind::Shape(desk_model::Shape::triangle())
    );
    assert_eq!(
        object.anchor,
        desk_model::Anchor::Paragraph(document.body().get(0).unwrap().id(), desk_model::Pin::START)
    );
    assert_eq!(object.rotation, 9000);
    // Its text is in its middle.
    let text = object.text_box().unwrap();
    assert_eq!(text.paragraphs[0].text(), "Peak");
    assert_eq!(text.vertical, desk_model::VerticalAlignment::Middle);
    assert_eq!(document.body().get(0).unwrap().text(), "Text");
    assert_eq!(
        object.style.fill,
        Some(desk_model::Fill::Color(Rgba::rgb(0x72, 0x9f, 0xcf)))
    );
    assert_eq!(
        object.style.stroke.unwrap().color,
        Rgba::rgb(0x34, 0x65, 0xa4)
    );
    // Turned a quarter about its corner at (1cm, 3cm) from the margin,
    // its center is a centimeter right and below.
    let cm = 72.0 / 2.54;
    let margin = document.page_setup().margin_left.to_pt();
    let center_x = object.frame.x.to_pt() + 1.0 * cm;
    let center_y = object.frame.y.to_pt() + 0.5 * cm;
    assert!((center_x - (margin + 1.5 * cm)).abs() < 0.01, "{center_x}");
    assert!((center_y - 2.0 * cm).abs() < 0.01, "{center_y}");
    let _ = export(&document);
}

#[test]
fn obj_35_obj_37_obj_41_effects_of_other_programs_are_read() {
    let ns = r#"xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0"
  xmlns:style="urn:oasis:names:tc:opendocument:xmlns:style:1.0"
  xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0"
  xmlns:draw="urn:oasis:names:tc:opendocument:xmlns:drawing:1.0"
  xmlns:svg="urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0"
  xmlns:loext="urn:org:documentfoundation:names:experimental:office:xmlns:loext:1.0"
  office:version="1.3""#;
    let styles = format!(
        r##"<office:document-styles {ns}><office:styles>
  <draw:gradient draw:name="Sunrise" draw:style="linear" draw:start-color="#ff0000"
    draw:end-color="#0000ff" draw:angle="90deg" draw:border="0%"/>
  <draw:marker draw:name="Line_20_Arrow" svg:viewBox="0 0 10 10" svg:d="M0 0h10v10z"/>
  <draw:marker draw:name="Circle" svg:viewBox="0 0 10 10" svg:d="M0 0h10v10z"/>
 </office:styles></office:document-styles>"##
    );
    let content = format!(
        r##"<office:document-content {ns}>
 <office:automatic-styles>
  <style:style style:name="gr1" style:family="graphic">
   <style:graphic-properties draw:fill="gradient" draw:fill-gradient-name="Sunrise"
     draw:shadow="visible" draw:shadow-offset-x="3pt" draw:shadow-offset-y="-3pt"
     draw:shadow-color="#808080" draw:shadow-opacity="40%" loext:shadow-blur="2pt"/>
  </style:style>
  <style:style style:name="gr2" style:family="graphic">
   <style:graphic-properties draw:stroke="solid" draw:marker-start="Circle"
     draw:marker-end="Line_20_Arrow"/>
  </style:style>
 </office:automatic-styles>
 <office:body><office:text>
  <text:p>Text<draw:rect text:anchor-type="paragraph" draw:style-name="gr1"
     svg:width="2cm" svg:height="1cm" svg:x="1cm" svg:y="0.5cm"/><draw:line
     text:anchor-type="paragraph" draw:style-name="gr2"
     svg:x1="0cm" svg:y1="0cm" svg:x2="2cm" svg:y2="1cm"/></text:p>
 </office:text></office:body>
</office:document-content>"##
    );
    let source = odf::read_streams(&content, Some(&styles), None).unwrap();
    let document = import(&source).unwrap();
    let mut objects = document.objects().iter();
    let rect = objects.next().unwrap();
    // ODF turns a gradient from going down; at a quarter, it goes right.
    assert_eq!(
        rect.style.fill,
        Some(desk_model::Fill::Gradient {
            from: Rgba::rgb(255, 0, 0),
            to: Rgba::rgb(0, 0, 255),
            angle: 0,
        })
    );
    let shadow = rect.style.shadow.unwrap();
    assert_eq!(shadow.color, Rgba::rgb(0x80, 0x80, 0x80));
    assert_eq!(shadow.opacity, 40);
    assert_eq!(shadow.angle, 4500);
    assert_eq!(shadow.offset, Length::from_pt(4.2));
    assert_eq!(shadow.blur, Length::from_points(2));
    let line = objects.next().unwrap().style.stroke.unwrap();
    assert_eq!(line.start, desk_model::LineEnd::Circle);
    assert_eq!(line.end, desk_model::LineEnd::OpenArrow);
}

/// AC-9 of docs/specs/B-124-shapes-and-lines.md.
#[test]
fn obj_35_s103_t162_the_ends_and_the_patterns_of_a_line_are_kept_in_odt() {
    use desk_model::{Frame, LineEnd, Object, ObjectKind, Shape, Stroke};
    let mut editor = desk_model::Editor::new(Document::new_word_processing());
    editor
        .edit("Lines", |edit| {
            for (i, end) in LineEnd::ALL.into_iter().enumerate() {
                let mut line = Object::new(
                    edit.new_id(),
                    ObjectKind::Shape(Shape::Line { rising: false }),
                    Frame::from_pt(100.0, 100.0 + 30.0 * i as f64, 200.0, 0.0),
                );
                line.style.stroke = Some(Stroke {
                    end,
                    start: LineEnd::ALL[(i + 3) % LineEnd::ALL.len()],
                    style: BorderStyle::ALL[i % BorderStyle::ALL.len()],
                    ..Stroke::new(Rgba::BLACK, Length::from_points(3))
                });
                line.anchor = desk_model::Anchor::Page(0);
                edit.add_object(line)?;
            }
            Ok(())
        })
        .unwrap();
    let strokes = |document: &Document| -> Vec<Stroke> {
        let objects = document.objects().iter();
        objects.map(|o| o.style.stroke.unwrap()).collect()
    };
    let sent = strokes(editor.document());
    let bytes = write_odt(editor.document()).unwrap();
    keep("lines.odt", &bytes);
    assert_eq!(strokes(&read_odt(&bytes).unwrap()), sent);
    let mut file = export(editor.document());
    // The four plain patterns are the dashes of ODF, so they are kept by a
    // program that keeps nothing of Desk.
    assert_eq!(file.stroke_dashes.len(), 4);
    for style in &mut file.automatic_styles {
        style.properties.graphic.stroke_style = None;
    }
    let plain: Vec<Stroke> = sent
        .into_iter()
        .map(|s| Stroke {
            style: match s.style {
                BorderStyle::Artistic(_) => BorderStyle::Solid,
                style => style,
            },
            ..s
        })
        .collect();
    assert_eq!(strokes(&import(&file).unwrap()), plain);
}

/// The dashes and the markers that LibreOffice names, on lines 2 points
/// wide.
#[test]
fn obj_35_the_lines_of_other_programs_look_alike() {
    use desk_model::LineEnd;
    let read = |dash: &str, marker: &str| {
        let styles = format!(
            r##"<?xml version="1.0" encoding="UTF-8"?>
<office:document-styles xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0"
  xmlns:draw="urn:oasis:names:tc:opendocument:xmlns:drawing:1.0" office:version="1.3">
 <office:styles><draw:stroke-dash draw:name="Dash" draw:dots1="1" {dash}/></office:styles>
</office:document-styles>"##
        );
        let content = format!(
            r##"<?xml version="1.0" encoding="UTF-8"?>
<office:document-content xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0"
  xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0"
  xmlns:style="urn:oasis:names:tc:opendocument:xmlns:style:1.0"
  xmlns:draw="urn:oasis:names:tc:opendocument:xmlns:drawing:1.0"
  xmlns:svg="urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0" office:version="1.3">
 <office:automatic-styles><style:style style:name="gr" style:family="graphic">
  <style:graphic-properties draw:stroke="dash" draw:stroke-dash="Dash" svg:stroke-width="2pt"
    draw:marker-end="{marker}"/></style:style></office:automatic-styles>
 <office:body><office:text><text:p><draw:line text:anchor-type="paragraph" draw:style-name="gr"
   svg:x1="0cm" svg:y1="0cm" svg:x2="2cm" svg:y2="1cm"/></text:p></office:text></office:body>
</office:document-content>"##
        );
        let source = odf::read_streams(&content, Some(&styles), None).unwrap();
        let document = import(&source).unwrap();
        let stroke = document.objects().iter().next().unwrap().style.stroke;
        stroke.unwrap()
    };
    let gap = r#"draw:distance="100%""#;
    for (dash, style) in [
        (r#"draw:style="rect""#, BorderStyle::Dotted),
        (r#"draw:style="round""#, BorderStyle::RoundDots),
        (
            r#"draw:style="round" draw:dots1-length="1%""#,
            BorderStyle::RoundDots,
        ),
        (r#"draw:dots1-length="300%""#, BorderStyle::Dashed),
        (r#"draw:dots1-length="0.4cm""#, BorderStyle::LongDashed),
        (r#"draw:dots1-length="4pt""#, BorderStyle::Dashed),
    ] {
        assert_eq!(read(&format!("{dash} {gap}"), "").style, style, "{dash}");
    }
    for (marker, end) in [
        ("Arrow", LineEnd::Arrow),
        ("Arrow_20_short", LineEnd::Arrow),
        ("Arrow_20_concave", LineEnd::NotchedArrow),
        ("Reversed_20_Arrow", LineEnd::ReversedArrow),
        ("Line_20_Arrow", LineEnd::OpenArrow),
        ("Triangle_20_unfilled", LineEnd::OpenArrow),
        ("Square_20_45", LineEnd::Diamond),
        ("Diamond", LineEnd::Diamond),
        ("Square_20_unfilled", LineEnd::OpenSquare),
        ("Circle_20_unfilled", LineEnd::OpenCircle),
        ("Dimension_20_Lines", LineEnd::Bar),
    ] {
        assert_eq!(read("", marker).end, end, "{marker}");
    }
}

#[test]
fn obj_01_objects_in_the_text_are_kept_in_odt() {
    use desk_model::{FIELD_CHARACTER, Frame, Object, Picture, Position, Shape};
    let mut editor = desk_model::Editor::new(Document::new_word_processing());
    let start = editor.document().start();
    let (image, oval) = editor
        .edit("Inline", |edit| {
            let at = edit.insert_text(start, "ab cd")?;
            let image = Object::new(
                edit.new_id(),
                desk_model::ObjectKind::Image(Picture::from_png(pixel_png()).unwrap()),
                Frame::from_pt(0.0, 0.0, 40.0, 30.0),
            );
            let oval = Object::new(
                edit.new_id(),
                Shape::Ellipse.into(),
                Frame::from_pt(0.0, 0.0, 20.0, 10.0),
            );
            let (i, o) = (image.id, oval.id);
            edit.insert_object_in_text(at, oval)?;
            edit.insert_object_in_text(Position::new(at.paragraph, 2), image)?;
            Ok((i, o))
        })
        .unwrap();
    let document = editor.document().clone();
    let bytes = write_odt(&document).unwrap();
    keep("obj-inline.odt", &bytes);
    let exported = export(&document);
    let inline: Vec<&odf::DrawObject> = exported.body[0]
        .spans
        .iter()
        .filter_map(|s| match &s.field {
            Some(odf::Field::Object(o)) => Some(o.as_ref()),
            _ => None,
        })
        .collect();
    assert_eq!(inline.len(), 2);
    assert!(
        inline
            .iter()
            .all(|o| o.anchor.as_deref() == Some("as-char") && o.name.is_none())
    );
    assert!(exported.body[0].frames.is_empty());
    let read = read_odt(&bytes).unwrap();
    let paragraph = read.body().get(0).unwrap();
    let mark = FIELD_CHARACTER;
    assert_eq!(paragraph.text(), format!("ab{mark} cd{mark}"));
    let marks = read.object_marks();
    assert_eq!(marks.len(), 2);
    let mut by_offset: Vec<(usize, &desk_model::Object)> = marks
        .iter()
        .map(|(id, at)| (at.offset, read.objects().get(*id).unwrap()))
        .collect();
    by_offset.sort_by_key(|(offset, _)| *offset);
    let original = |id| document.objects().get(id).unwrap();
    for ((_, read), id) in by_offset.iter().zip([image, oval]) {
        assert_eq!(read.anchor, desk_model::Anchor::InText);
        assert_eq!(read.kind, original(id).kind);
        assert_eq!(read.frame, original(id).frame);
    }
}

#[test]
fn obj_01_objects_in_the_text_of_other_programs_are_read() {
    let content = r##"<?xml version="1.0" encoding="UTF-8"?>
<office:document-content xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0"
  xmlns:style="urn:oasis:names:tc:opendocument:xmlns:style:1.0"
  xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0"
  xmlns:draw="urn:oasis:names:tc:opendocument:xmlns:drawing:1.0"
  xmlns:svg="urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0" office:version="1.3">
 <office:body><office:text>
  <text:p>One <text:span><draw:rect text:anchor-type="as-char" svg:width="1in" svg:height="0.5in"/></text:span> two<draw:frame text:anchor-type="as-char" svg:width="1in" svg:height="1in"><draw:image xlink:href="Pictures/missing.png" xmlns:xlink="http://www.w3.org/1999/xlink"/></draw:frame></text:p>
 </office:text></office:body>
</office:document-content>"##;
    let source = odf::read_streams(content, None, None).unwrap();
    let document = import(&source).unwrap();
    // The picture that is not in the package is left out, mark and all.
    assert_eq!(document.objects().len(), 1);
    let object = document.objects().iter().next().unwrap();
    assert_eq!(object.anchor, desk_model::Anchor::InText);
    assert_eq!(object.frame.width, Length::from_points(72));
    let paragraph = document.body().get(0).unwrap();
    assert_eq!(
        paragraph.text(),
        format!("One {} two", desk_model::FIELD_CHARACTER)
    );
    assert_eq!(document.object_mark(object.id).map(|p| p.offset), Some(4));
}

/// A PDF of one page of `width` by `height` points, filled in one color.
fn one_page_pdf(width: u32, height: u32) -> Vec<u8> {
    let content = format!("0 0.5 0 rg 0 0 {width} {height} re f");
    let objects = [
        "<< /Type /Catalog /Pages 2 0 R >>".to_owned(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_owned(),
        format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {width} {height}] /Contents 4 0 R >>"),
        format!(
            "<< /Length {} >>\nstream\n{content}\nendstream",
            content.len()
        ),
    ];
    let mut pdf = b"%PDF-1.4\n".to_vec();
    let mut offsets = Vec::new();
    for (i, object) in objects.iter().enumerate() {
        offsets.push(pdf.len());
        pdf.extend_from_slice(format!("{} 0 obj\n{object}\nendobj\n", i + 1).as_bytes());
    }
    let xref = pdf.len();
    pdf.extend_from_slice(
        format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1).as_bytes(),
    );
    for offset in offsets {
        pdf.extend_from_slice(format!("{offset:010} 00000 n \n").as_bytes());
    }
    pdf.extend_from_slice(
        format!(
            "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n",
            objects.len() + 1
        )
        .as_bytes(),
    );
    pdf
}

#[test]
fn obj_01_jpeg_and_pdf_pictures_keep_their_format_in_odt() {
    use desk_model::{Frame, Object, ObjectKind, Picture, PictureFormat};
    // SOI, an APP0 of four bytes, then SOF0 of 17 by 9 pixels.
    let mut jpeg = vec![0xFF, 0xD8, 0xFF, 0xE0, 0x00, 0x04, 0, 0];
    jpeg.extend_from_slice(&[0xFF, 0xC0, 0x00, 0x11, 8, 0, 9, 0, 17, 3]);
    let jpeg = Picture::from_jpeg(jpeg).unwrap();
    let pdf = desk_filters::picture::picture_within(one_page_pdf(30, 20), 256).unwrap();
    assert_eq!(pdf.format(), PictureFormat::Pdf);
    assert_eq!((pdf.width(), pdf.height()), (30, 20));
    let mut editor = desk_model::Editor::new(Document::new_word_processing());
    editor
        .edit("Pictures", |edit| {
            for (picture, x) in [(jpeg.clone(), 0.0), (pdf.clone(), 100.0)] {
                let id = edit.new_id();
                edit.add_object(Object::new(
                    id,
                    ObjectKind::Image(picture),
                    Frame::from_pt(x, 0.0, 60.0, 40.0),
                ))?;
            }
            Ok(())
        })
        .unwrap();
    let document = editor.document().clone();
    let bytes = write_odt(&document).unwrap();
    keep("obj-formats.odt", &bytes);
    // Each is kept as it came, with its extension and media type.
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(&bytes)).unwrap();
    let names: Vec<String> = archive
        .file_names()
        .filter_map(|n| n.ok().map(|n| n.into_owned()))
        .collect();
    assert!(
        names.contains(&"Pictures/object1.jpg".to_owned()),
        "{names:?}"
    );
    assert!(
        names.contains(&"Pictures/object2.pdf".to_owned()),
        "{names:?}"
    );
    let mut manifest = String::new();
    std::io::Read::read_to_string(
        &mut archive.by_name("META-INF/manifest.xml").unwrap(),
        &mut manifest,
    )
    .unwrap();
    assert!(
        manifest.contains(
            r#"manifest:full-path="Pictures/object1.jpg" manifest:media-type="image/jpeg""#
        )
    );
    assert!(manifest.contains(
        r#"manifest:full-path="Pictures/object2.pdf" manifest:media-type="application/pdf""#
    ));
    let read = read_odt(&bytes).unwrap();
    let pictures: Vec<Picture> = read
        .objects()
        .iter()
        .filter_map(|o| match &o.kind {
            ObjectKind::Image(p) => Some(p.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(pictures, [jpeg, pdf]);
    assert_eq!(pictures[1].format(), PictureFormat::Pdf);
}

#[test]
fn obj_01_gif_pictures_become_png() {
    let mut gif = Vec::new();
    {
        let mut encoder = gif::Encoder::new(&mut gif, 4, 2, &[0, 200, 0, 255, 255, 255]).unwrap();
        let mut frame = gif::Frame::default();
        (frame.width, frame.height) = (4, 2);
        frame.buffer = std::borrow::Cow::Borrowed(&[0, 0, 0, 0, 1, 1, 1, 1]);
        encoder.write_frame(&frame).unwrap();
    }
    let picture = desk_filters::picture::picture_within(gif, 256).unwrap();
    assert_eq!(picture.format(), desk_model::PictureFormat::Png);
    assert_eq!((picture.width(), picture.height()), (4, 2));
}

#[test]
fn obj_08_obj_11_parametric_shapes_keep_their_settings_in_odt() {
    use desk_model::{Frame, Length, Object, ObjectKind, Shape};
    let shapes = [
        Shape::Star {
            points: 7,
            inner: 4_500,
        },
        Shape::RegularPolygon { sides: 6 },
        Shape::Arrow {
            double: false,
            head: 3_000,
            tail: 6_000,
        },
        Shape::arrow(true),
        Shape::Balloon {
            radius: Length::from_points(8),
            body: (0, 2_000, 8_000, 10_000),
            tip: (10_000, 0),
            base: 3_000,
        },
        Shape::balloon(false),
    ];
    let mut editor = desk_model::Editor::new(Document::new_word_processing());
    editor
        .edit("Shapes", |edit| {
            for (i, shape) in shapes.iter().enumerate() {
                let id = edit.new_id();
                edit.add_object(Object::new(
                    id,
                    shape.clone().into(),
                    Frame::from_pt(60.0 * i as f64, 0.0, 50.0, 40.0),
                ))?;
            }
            Ok(())
        })
        .unwrap();
    let document = editor.document().clone();
    let bytes = write_odt(&document).unwrap();
    keep("obj-parametric-shapes.odt", &bytes);
    // Other programs draw them by their path.
    let exported = export(&document);
    let star = &exported.page_objects[0];
    let odf::DrawKind::CustomShape {
        shape,
        path,
        view_box,
        ..
    } = &star.kind
    else {
        panic!("{:?}", star.kind);
    };
    assert_eq!(shape, "non-primitive");
    assert_eq!(*view_box, Some((0.0, 0.0, 50000.0, 40000.0)));
    let path = path.as_deref().unwrap();
    assert!(
        path.starts_with("M 25000 0 L ") && path.ends_with(" Z N"),
        "{path}"
    );
    assert_eq!(path.matches('L').count(), 13, "{path}");
    let read = read_odt(&bytes).unwrap();
    let kinds: Vec<ObjectKind> = read.objects().iter().map(|o| o.kind.clone()).collect();
    let expected: Vec<ObjectKind> = shapes.into_iter().map(ObjectKind::from).collect();
    assert_eq!(kinds, expected);
}

#[test]
fn obj_08_the_shapes_of_other_programs_become_those_of_desk() {
    let content = r##"<?xml version="1.0" encoding="UTF-8"?>
<office:document-content xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0"
  xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0"
  xmlns:draw="urn:oasis:names:tc:opendocument:xmlns:drawing:1.0"
  xmlns:svg="urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0" office:version="1.3">
<office:body><office:text>
<draw:custom-shape text:anchor-type="page" text:anchor-page-number="1" svg:x="1in" svg:y="1in" svg:width="1in" svg:height="1in"><draw:enhanced-geometry draw:type="star8"/></draw:custom-shape>
<draw:custom-shape text:anchor-type="page" text:anchor-page-number="1" svg:x="3in" svg:y="1in" svg:width="1in" svg:height="1in"><draw:enhanced-geometry draw:type="left-right-arrow"/></draw:custom-shape>
<draw:custom-shape text:anchor-type="page" text:anchor-page-number="1" svg:x="5in" svg:y="1in" svg:width="1in" svg:height="1in"><draw:enhanced-geometry draw:type="round-rectangular-callout"/></draw:custom-shape>
<text:p/>
</office:text></office:body></office:document-content>"##;
    let document = import(&desk_odf::read_streams(content, None, None).unwrap()).unwrap();
    let kinds: Vec<desk_model::ObjectKind> =
        document.objects().iter().map(|o| o.kind.clone()).collect();
    assert_eq!(
        kinds,
        [
            desk_model::Shape::Star {
                points: 8,
                inner: 5_000
            },
            desk_model::Shape::arrow(true),
            desk_model::Shape::balloon(true),
        ]
        .map(desk_model::ObjectKind::from)
    );
}

#[test]
fn obj_09_obj_10_shapes_drawn_with_the_pen_are_kept_in_odt() {
    use desk_model::{Frame, Object, ObjectKind, PathPoint, Shape};
    let wave = Shape::Path {
        points: [
            PathPoint::corner(0, 10_000),
            PathPoint {
                at: (5_000, 0),
                before: Some((2_000, 0)),
                after: Some((8_000, 0)),
            },
            PathPoint::corner(10_000, 10_000),
        ]
        .as_slice()
        .into(),
        closed: false,
    };
    let closed = Shape::Path {
        points: [
            PathPoint::corner(0, 0),
            PathPoint::corner(10_000, 2_000),
            PathPoint::corner(4_000, 10_000),
        ]
        .as_slice()
        .into(),
        closed: true,
    };
    let mut editor = desk_model::Editor::new(Document::new_word_processing());
    editor
        .edit("Pen", |edit| {
            for (i, shape) in [&wave, &closed].into_iter().enumerate() {
                let id = edit.new_id();
                edit.add_object(Object::new(
                    id,
                    shape.clone().into(),
                    Frame::from_pt(120.0 * i as f64, 0.0, 100.0, 50.0),
                ))?;
            }
            Ok(())
        })
        .unwrap();
    let document = editor.document().clone();
    let bytes = write_odt(&document).unwrap();
    keep("obj-pen.odt", &bytes);
    let read = read_odt(&bytes).unwrap();
    let kinds: Vec<ObjectKind> = read.objects().iter().map(|o| o.kind.clone()).collect();
    assert_eq!(kinds, [ObjectKind::from(wave), ObjectKind::from(closed)]);
}

#[test]
fn obj_09_paths_of_other_programs_are_read() {
    let content = r##"<?xml version="1.0" encoding="UTF-8"?>
<office:document-content xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0"
  xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0"
  xmlns:draw="urn:oasis:names:tc:opendocument:xmlns:drawing:1.0"
  xmlns:svg="urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0" office:version="1.3">
<office:body><office:text>
<draw:custom-shape text:anchor-type="page" text:anchor-page-number="1" svg:x="1in" svg:y="1in" svg:width="1in" svg:height="1in"><draw:enhanced-geometry svg:viewBox="0 0 200 100" draw:type="non-primitive" draw:enhanced-path="M 0 100 L 100 0 200 100 Z N"/></draw:custom-shape>
<text:p/>
</office:text></office:body></office:document-content>"##;
    let document = import(&desk_odf::read_streams(content, None, None).unwrap()).unwrap();
    let kinds: Vec<desk_model::ObjectKind> =
        document.objects().iter().map(|o| o.kind.clone()).collect();
    assert_eq!(
        kinds,
        [desk_model::ObjectKind::from(desk_model::Shape::Path {
            points: [
                desk_model::PathPoint::corner(0, 10_000),
                desk_model::PathPoint::corner(5_000, 0),
                desk_model::PathPoint::corner(10_000, 10_000),
            ]
            .as_slice()
            .into(),
            closed: true,
        })]
    );
}

/// AC-6 of docs/specs/B-124-shapes-and-lines.md.
#[test]
fn obj_31_connection_lines_keep_the_shapes_they_join_in_odt() {
    use desk_model::{
        Anchor, Connection, ConnectionKind, Frame, Length, Object, ObjectKind, Shape,
    };
    let kinds = [
        ConnectionKind::Straight,
        ConnectionKind::Curved,
        ConnectionKind::Corner { down: false },
        ConnectionKind::Corner { down: true },
        // Two in four pieces.
        ConnectionKind::Corner { down: false },
        ConnectionKind::Corner { down: true },
    ];
    let mut editor = desk_model::Editor::new(Document::new_word_processing());
    editor
        .edit("Connect", |edit| {
            let mut ends = Vec::new();
            for (i, shape) in [Shape::Rectangle, Shape::Ellipse].into_iter().enumerate() {
                let mut object = Object::new(
                    edit.new_id(),
                    shape.into(),
                    Frame::from_pt(72.0 + 216.0 * i as f64, 72.0, 72.0, 72.0),
                );
                object.anchor = Anchor::Page(0);
                ends.push(object.clone());
                edit.add_object(object)?;
            }
            for (i, kind) in kinds.into_iter().enumerate() {
                let (_, line) = desk_model::connect(&ends[0], &ends[1], kind).unwrap();
                let mut line = Connection {
                    start_offset: Length::from_points(6),
                    end_offset: Length::from_points(12),
                    ..line
                };
                let joined = !matches!(kind, ConnectionKind::Corner { .. });
                if !joined {
                    // It joins nothing, to stay where this puts it.
                    line = Connection {
                        kind,
                        ..Connection::default()
                    };
                }
                if kind != ConnectionKind::Straight {
                    line.bend = Length::from_points(-20);
                    line.slide = Length::from_points(5);
                }
                if i > 3 {
                    line.slide = Length::ZERO;
                    line.outs = Some((Length::from_points(180), Length::from_points(-40)));
                }
                let (frame, line) = line.between((150.0, 90.0), (280.0, 300.0));
                let mut object = Object::new(edit.new_id(), Shape::Connection(line).into(), frame);
                object.anchor = Anchor::Page(0);
                object.style.fill = None;
                edit.add_object(object)?;
            }
            Ok(())
        })
        .unwrap();
    let document = editor.document().clone();
    let bytes = write_odt(&document).unwrap();
    keep("obj-connection.odt", &bytes);
    let read = read_odt(&bytes).unwrap();
    // Each line, with the objects it joins by their order and its ends.
    let lines = |document: &Document| -> Vec<_> {
        let order = |id: Option<_>| document.objects().iter().position(|o| Some(o.id) == id);
        document
            .objects()
            .iter()
            .filter_map(|o| match &o.kind {
                ObjectKind::Shape(Shape::Connection(c)) => {
                    let ((ax, ay), (bx, by)) = c.ends_on(&o.frame);
                    Some((
                        (
                            c.kind,
                            c.bend,
                            c.slide,
                            c.outs,
                            c.start_offset,
                            c.end_offset,
                        ),
                        (order(c.start), order(c.end)),
                        [ax, ay, bx, by].map(|v| v.round() as i64),
                    ))
                }
                _ => None,
            })
            .collect()
    };
    let (kept, back) = (lines(&document), lines(&read));
    assert_eq!(back.iter().map(|l| l.0.0).collect::<Vec<_>>(), kinds);
    assert_eq!(back[0].1, (Some(0), Some(1)));
    assert_eq!(back, kept);
}

/// AC-57 of docs/specs/B-124-shapes-and-lines.md.
#[test]
fn obj_30_obj_31_a_line_in_a_group_joins_the_same_objects_after_odt() {
    use desk_model::{Anchor, ConnectionKind, Frame, Object, ObjectKind, Shape};
    let mut editor = desk_model::Editor::new(Document::new_word_processing());
    editor
        .edit("Group", |edit| {
            let mut objects = Vec::new();
            for x in [100.0, 300.0] {
                let frame = Frame::from_pt(x, 100.0, 90.0, 70.0);
                let mut object = Object::new(edit.new_id(), Shape::Rectangle.into(), frame);
                object.anchor = Anchor::Page(0);
                objects.push(object);
            }
            let corner = ConnectionKind::Corner { down: false };
            let (frame, line) = desk_model::connect(&objects[0], &objects[1], corner).unwrap();
            let mut object = Object::new(edit.new_id(), Shape::Connection(line).into(), frame);
            object.anchor = Anchor::Page(0);
            objects.push(object);
            let ids: Vec<_> = objects.iter().map(|o| o.id).collect();
            for object in objects {
                edit.add_object(object)?;
            }
            let group = edit.group_objects(&ids)?.unwrap();
            edit.rotate_objects(&[group], 3_000)
        })
        .unwrap();
    let read = read_odt(&write_odt(editor.document()).unwrap()).unwrap();
    let group = read.objects().iter().next().unwrap();
    let [a, b, line] = group.members() else {
        panic!("{:?}", group.kind);
    };
    let ObjectKind::Shape(Shape::Connection(line)) = &line.kind else {
        panic!("{:?}", line.kind);
    };
    assert_eq!((line.start, line.end), (Some(a.id), Some(b.id)));
}

/// A line, joined to nothing, that is turned or flipped shows in the same
/// place when the file opens again: ODF keeps its ends alone.
#[test]
fn obj_29_a_line_that_is_turned_or_flipped_shows_as_it_was_after_odt() {
    use desk_model::{Anchor, Connection, ConnectionKind, Frame, Length, Object, Shape};
    let line = |kind| {
        Shape::Connection(Connection {
            kind,
            bend: Length::from_points(match kind {
                ConnectionKind::Straight => 0,
                _ => 30,
            }),
            ..Connection::default()
        })
    };
    let (across, down) = (
        ConnectionKind::Corner { down: false },
        ConnectionKind::Corner { down: true },
    );
    let shapes = [
        Shape::Line { rising: false },
        Shape::Line { rising: true },
        line(ConnectionKind::Straight),
        line(ConnectionKind::Curved),
        line(across),
        line(down),
    ];
    let mut editor = desk_model::Editor::new(Document::new_word_processing());
    editor
        .edit("Lines", |edit| {
            for shape in &shapes {
                for (h, v) in [(false, false), (true, false), (false, true), (true, true)] {
                    for rotation in [0, 3_000, 9_000, 18_000, 27_000, 33_000] {
                        // The pieces of a corner go along the page.
                        let corner = [line(across), line(down)].contains(shape);
                        if corner && rotation % 9_000 != 0 {
                            continue;
                        }
                        let (frame, shape) = match shape {
                            Shape::Connection(line) => {
                                let (frame, line) = line.between((200.0, 300.0), (320.0, 370.0));
                                (frame, Shape::Connection(line))
                            }
                            line => (Frame::from_pt(200.0, 300.0, 120.0, 70.0), line.clone()),
                        };
                        let mut object = Object::new(edit.new_id(), shape.into(), frame);
                        object.anchor = Anchor::Page(0);
                        (object.flip_horizontal, object.flip_vertical) = (h, v);
                        object.rotation = rotation;
                        edit.add_object(object)?;
                    }
                }
            }
            Ok(())
        })
        .unwrap();
    // The places on the page that a line goes through, from its start.
    let shown = |o: &Object| -> Vec<(f64, f64)> {
        let (w, h) = (o.frame.width.to_pt(), o.frame.height.to_pt());
        let desk_model::ObjectKind::Shape(shape) = &o.kind else {
            panic!("{:?} is a shape", o.kind);
        };
        let points: Vec<(f64, f64)> = match o.line_ends_in(w, h) {
            // With its flips in its ends.
            Some((a, b)) => vec![a, b],
            None => desk_model::flattened(&shape.outline(w, h))
                .into_iter()
                .flat_map(|(a, b)| [a, b])
                .map(|(x, y)| {
                    (
                        if o.flip_horizontal { w - x } else { x },
                        if o.flip_vertical { h - y } else { y },
                    )
                })
                .collect(),
        };
        let (sin, cos) = (f64::from(o.rotation) / 100.0).to_radians().sin_cos();
        let (cx, cy) = (o.frame.x.to_pt() + w / 2.0, o.frame.y.to_pt() + h / 2.0);
        points
            .into_iter()
            .map(|(x, y)| (x - w / 2.0, y - h / 2.0))
            .map(|(x, y)| (cx + x * cos + y * sin, cy - x * sin + y * cos))
            .collect()
    };
    let document = editor.document().clone();
    let read = read_odt(&write_odt(&document).unwrap()).unwrap();
    assert_eq!(read.objects().len(), document.objects().len());
    for (before, after) in document.objects().iter().zip(read.objects().iter()) {
        let (a, b) = (shown(before), shown(after));
        let near = a.len() == b.len()
            && a.iter()
                .zip(&b)
                .all(|(p, q)| (p.0 - q.0).abs() < 0.1 && (p.1 - q.1).abs() < 0.1);
        assert!(near, "{before:?}\nshows at {a:?}\nand then at {b:?}");
    }
}

/// A group that is turned or flipped is so when the file opens again, a
/// group in it too, with each of its objects where it showed.
#[test]
fn obj_30_a_group_keeps_its_turn_and_its_flips_in_odt() {
    use desk_model::{Anchor, Frame, Object, Shape};
    let mut editor = desk_model::Editor::new(Document::new_word_processing());
    editor
        .edit("Group", |edit| {
            let add = |edit: &mut desk_model::Edit, x, y, w, h, rotation| {
                let frame = Frame::from_pt(x, y, w, h);
                let mut object = Object::new(edit.new_id(), Shape::Rectangle.into(), frame);
                object.anchor = Anchor::Page(0);
                object.rotation = rotation;
                let id = object.id;
                edit.add_object(object).map(|()| id)
            };
            let a = add(edit, 100.0, 200.0, 60.0, 40.0, 0)?;
            let b = add(edit, 200.0, 220.0, 30.0, 90.0, 2_000)?;
            let inner = edit.group_objects(&[a, b])?.unwrap();
            edit.rotate_objects(&[inner], 4_500)?;
            edit.flip_objects(&[inner], true)?;
            let c = add(edit, 300.0, 400.0, 50.0, 50.0, 0)?;
            let outer = edit.group_objects(&[inner, c])?.unwrap();
            edit.rotate_objects(&[outer], 3_300)?;
            edit.flip_objects(&[outer], false)
        })
        .unwrap();
    // Each group and object as it shows on the page, in order.
    fn shown(object: &Object, out: &mut Vec<(i32, bool, bool, [i64; 4])>) {
        let f = object.frame;
        out.push((
            object.rotation,
            object.flip_horizontal,
            object.flip_vertical,
            [f.x, f.y, f.width, f.height].map(|l| (l.to_pt() * 20.0).round() as i64),
        ));
        for member in object.loosened() {
            shown(&member, out);
        }
    }
    let all = |document: &Document| {
        let mut out = Vec::new();
        for object in document.objects().iter() {
            shown(object, &mut out);
        }
        out
    };
    let document = editor.document().clone();
    let read = read_odt(&write_odt(&document).unwrap()).unwrap();
    let (before, after) = (all(&document), all(&read));
    assert_eq!(before.len(), 5);
    let what = |all: &[(i32, bool, bool, _)]| -> Vec<_> {
        all.iter().map(|&(r, h, v, _)| (r, h, v)).collect()
    };
    assert_eq!(what(&after), what(&before));
    for (a, b) in after.iter().zip(&before) {
        let near = a.3.iter().zip(b.3).all(|(a, b)| (a - b).abs() <= 1);
        assert!(near, "{after:?}\nwas {before:?}");
    }
}

/// B-307: a line in a turned group keeps its frame, and so the group its
/// own. A file has the ends of a line, and no turn of it.
#[test]
fn b307_a_line_in_a_turned_group_keeps_its_frame_in_odt() {
    use desk_model::{Anchor, Editor, Frame, Object, Shape};
    for flipped in [false, true] {
        let mut editor = Editor::new(Document::new_word_processing());
        editor
            .edit("Group", |edit| {
                let add = |edit: &mut desk_model::Edit, shape: Shape, x, y| {
                    let frame = Frame::from_pt(x, y, 100.0, 60.0);
                    let mut object = Object::new(edit.new_id(), shape.into(), frame);
                    object.anchor = Anchor::Page(0);
                    let id = object.id;
                    edit.add_object(object).map(|()| id)
                };
                let line = add(edit, Shape::Line { rising: true }, 100.0, 200.0)?;
                let shape = add(edit, Shape::Rectangle, 100.0, 300.0)?;
                let group = edit.group_objects(&[line, shape])?.unwrap();
                edit.rotate_objects(&[group], 26_301)?;
                if flipped {
                    edit.flip_objects(&[group], true)?;
                }
                Ok(())
            })
            .unwrap();
        let read = read_odt(&write_odt(editor.document()).unwrap()).unwrap();
        let of = |document: &Document| {
            let group = document.objects().iter().next().unwrap().clone();
            let place = |o: &Object| {
                let f = o.frame;
                let sides = [f.x, f.y, f.width, f.height];
                (sides.map(|l| l.to_pt()), o.rotation, o.flip_horizontal)
            };
            let line = &group.members()[0];
            (line.kind.clone(), [place(line), place(&group)])
        };
        let ((was, before), (is, after)) = (of(editor.document()), of(&read));
        assert_eq!(is, was);
        for (a, b) in after.iter().zip(&before) {
            assert_eq!((a.1, a.2), (b.1, b.2), "{after:?}\nwas {before:?}");
            let near = a.0.iter().zip(b.0).all(|(a, b)| (a - b).abs() < 0.05);
            assert!(near, "{after:?}\nwas {before:?}");
        }
    }
}

/// The objects of a group keep their titles and captions, in a text box
/// too.
#[test]
fn b124_the_titles_and_captions_of_the_objects_of_a_group_are_kept_in_odt() {
    use desk_model::{Anchor, Frame, Object, ObjectKind, Shape, TextBox};
    let document = Document::new_word_processing();
    let style = document.styles().default_paragraph();
    let mut editor = desk_model::Editor::new(document);
    editor
        .edit("Group", |edit| {
            let mut ids = Vec::new();
            let mut words = || {
                let paragraph = Paragraph::from_runs(
                    edit.new_id(),
                    style,
                    desk_model::ParaAttrs::default(),
                    [desk_model::Run::new("Words")],
                )
                .unwrap();
                ObjectKind::TextBox(TextBox::new([paragraph].into(), desk_model::Length::ZERO))
            };
            let kinds = [words(), Shape::Rectangle.into(), words()];
            for (i, kind) in kinds.into_iter().enumerate() {
                let id = edit.new_id();
                let frame = Frame::from_pt(100.0, 100.0 + 90.0 * i as f64, 80.0, 40.0);
                let mut object = Object::new(id, kind, frame);
                object.anchor = Anchor::Page(0);
                object.flip_vertical = i == 2;
                edit.add_object(object)?;
                edit.show_caption(id, true, true)?;
                ids.push(id);
            }
            edit.group_objects(&ids)
        })
        .unwrap();
    let read = read_odt(&write_odt(editor.document()).unwrap()).unwrap();
    let group = read.objects().iter().next().unwrap();
    for member in group.members() {
        let title = member.shown_caption(true).expect("it has a title");
        assert_eq!(title.paragraphs[0].text(), "Title");
        let text: String = member.paragraphs().map(|p| p.text().to_owned()).collect();
        let has_text = matches!(member.kind, ObjectKind::TextBox(_));
        assert_eq!(text, if has_text { "Words" } else { "" });
    }
    assert_eq!(group.members().len(), 3);
}

/// Connectors as LibreOffice writes them, with no type and with a path of
/// steps from each point to the next (AC-6).
#[test]
fn obj_31_connectors_with_corners_turn_where_their_path_does() {
    use desk_model::{ConnectionKind, ObjectKind, Shape};
    let read = |path: &str| {
        let content = format!(
            r##"<?xml version="1.0" encoding="UTF-8"?>
<office:document-content xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0"
  xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0"
  xmlns:draw="urn:oasis:names:tc:opendocument:xmlns:drawing:1.0"
  xmlns:svg="urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0" office:version="1.3">
<office:body><office:text>
<draw:connector text:anchor-type="page" text:anchor-page-number="1" svg:x1="100pt" svg:y1="100pt" svg:x2="200pt" svg:y2="300pt" {path}/>
<text:p/>
</office:text></office:body></office:document-content>"##
        );
        let document = import(&desk_odf::read_streams(&content, None, None).unwrap()).unwrap();
        let object = document.objects().iter().next().unwrap();
        let ObjectKind::Shape(Shape::Connection(line)) = &object.kind else {
            panic!("{:?}", object.kind);
        };
        let outs = line
            .outs
            .map(|(a, b)| (a.to_pt().round(), b.to_pt().round()));
        assert_eq!(outs, path.contains("four").then_some((25.0, -150.0)));
        (line.kind, line.bend.to_pt().round())
    };
    let down = |down| ConnectionKind::Corner { down };
    assert_eq!(
        read(r#"svg:d="M1000 1000h250v2000h750""#),
        (down(false), -25.0)
    );
    assert_eq!(
        read(r#"svg:d="M1000 1000v1500h1000v500""#),
        (down(true), 50.0)
    );
    let four = r#"draw:name="four" svg:d="M1000 1000h250v500h750v1500""#;
    assert_eq!(read(four), (down(false), 0.0));
    // A path that is none of theirs, or none at all, leaves it to the ends.
    assert_eq!(read(r#"svg:d="M0 0c1 1 2 2 3 3""#), (down(true), 0.0));
    assert_eq!(read(""), (down(true), 0.0));
}

/// Halfway between ends an odd number of hundredths of a point apart, the
/// path of the file has to be rounded: the turn read is still halfway.
#[test]
fn obj_31_a_corner_halfway_between_its_ends_stays_there() {
    use desk_model::{ObjectKind, Shape};
    for (x2, y2) in [("200.01pt", "110pt"), ("110pt", "200.01pt")] {
        let content = format!(
            r##"<?xml version="1.0" encoding="UTF-8"?>
<office:document-content xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0"
  xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0"
  xmlns:draw="urn:oasis:names:tc:opendocument:xmlns:drawing:1.0"
  xmlns:svg="urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0" office:version="1.3">
<office:body><office:text>
<draw:connector text:anchor-type="page" text:anchor-page-number="1" svg:x1="100pt" svg:y1="100pt" svg:x2="{x2}" svg:y2="{y2}"/>
<text:p/>
</office:text></office:body></office:document-content>"##
        );
        let read =
            |content: &str| import(&desk_odf::read_streams(content, None, None).unwrap()).unwrap();
        let written = |document: &Document| desk_odf::write_streams(&export(document)).content;
        let first = written(&read(&content));
        let again = read(&first);
        let object = again.objects().iter().next().unwrap();
        let ObjectKind::Shape(Shape::Connection(line)) = &object.kind else {
            panic!("{:?}", object.kind);
        };
        assert_eq!(line.bend, Length::ZERO, "{x2} {y2}");
        assert_eq!(written(&again), first);
    }
}

#[test]
fn obj_31_connectors_of_other_programs_join_their_shapes() {
    let content = r##"<?xml version="1.0" encoding="UTF-8"?>
<office:document-content xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0"
  xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0"
  xmlns:draw="urn:oasis:names:tc:opendocument:xmlns:drawing:1.0"
  xmlns:svg="urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0" office:version="1.3">
<office:body><office:text>
<draw:rect xml:id="id1" draw:id="id1" text:anchor-type="page" text:anchor-page-number="1" svg:x="1in" svg:y="1in" svg:width="1in" svg:height="1in"/>
<draw:ellipse draw:id="id2" text:anchor-type="page" text:anchor-page-number="1" svg:x="4in" svg:y="1in" svg:width="1in" svg:height="1in"/>
<draw:connector draw:type="standard" text:anchor-type="page" text:anchor-page-number="1" draw:start-shape="id1" draw:end-shape="id2" svg:x1="2in" svg:y1="1.5in" svg:x2="4in" svg:y2="1.5in"/>
<text:p/>
</office:text></office:body></office:document-content>"##;
    let document = import(&desk_odf::read_streams(content, None, None).unwrap()).unwrap();
    let objects: Vec<&desk_model::Object> = document.objects().iter().collect();
    let desk_model::ObjectKind::Shape(desk_model::Shape::Connection(line)) = &objects[2].kind
    else {
        panic!("{:?}", objects[2].kind);
    };
    assert_eq!(
        (line.start, line.end),
        (Some(objects[0].id), Some(objects[1].id))
    );
    assert_eq!(
        line.ends_on(&objects[2].frame),
        ((144.0, 108.0), (288.0, 108.0))
    );
}

#[test]
fn obj_18_obj_19_movies_and_sounds_are_kept_in_odt_with_how_they_play() {
    use desk_model::{Anchor, Frame, Media, Object, ObjectKind, Picture, Repeat};
    let mut mov = vec![0, 0, 0, 20];
    mov.extend(b"ftypqt  \0\0\0\0qt  moov");
    let mut movie = Media::from_bytes(mov).unwrap();
    movie.poster = Picture::from_png(pixel_png());
    movie.duration = Some(12_000);
    movie.start = 1_500;
    movie.stop = Some(9_250);
    movie.poster_time = 2_000;
    movie.repeat = Repeat::BackAndForth;
    movie.volume = 50;
    // Kept as the svg:desc of the frame (W118).
    movie.description = Some("A dog runs on the beach & barks".into());
    movie.name = Some("cão & praia.mp4".into());
    let mut sound = Media::from_bytes(b"ID3\x04\0\0\0\0\0\0sound".to_vec()).unwrap();
    sound.repeat = Repeat::Loop;
    sound.volume = 0;
    let mut editor = desk_model::Editor::new(Document::new_word_processing());
    editor
        .edit("Media", |edit| {
            for (i, media) in [&movie, &sound].into_iter().enumerate() {
                let mut object = Object::new(
                    edit.new_id(),
                    ObjectKind::Media(media.clone()),
                    Frame::from_pt(72.0, 72.0 + 200.0 * i as f64, 160.0, 120.0),
                );
                object.anchor = Anchor::Page(0);
                edit.add_object(object)?;
            }
            Ok(())
        })
        .unwrap();
    let bytes = write_odt(editor.document()).unwrap();
    keep("obj-media.odt", &bytes);
    let read = read_odt(&bytes).unwrap();
    let kinds: Vec<ObjectKind> = read.objects().iter().map(|o| o.kind.clone()).collect();
    // The name of the file, which does not tell two movies apart (B-124).
    let names = kinds.iter().map(|kind| match kind {
        ObjectKind::Media(media) => media.name.as_deref(),
        _ => None,
    });
    assert!(names.eq([Some("cão & praia.mp4"), None]));
    assert_eq!(kinds, [ObjectKind::Media(movie), ObjectKind::Media(sound)]);
}

#[test]
fn w116_3d_objects_keep_their_file_turn_and_description_with_a_picture_for_others() {
    use desk_model::{Anchor, Frame, Object, ObjectKind};
    use std::io::Read;
    let path = format!(
        "{}/../desk-3d/tests/data/cube-usdc.usdz",
        env!("CARGO_MANIFEST_DIR")
    );
    let mut model = desk_model::Model3d::from_bytes(std::fs::read(path).unwrap())
        .unwrap()
        .turned(3050, -1225)
        .rolled(-4000);
    model.description = Some("A red cube".into());
    model.name = Some("cube.usdz".into());
    let mut editor = desk_model::Editor::new(Document::new_word_processing());
    editor
        .edit("3D Object", |edit| {
            let mut object = Object::new(
                edit.new_id(),
                ObjectKind::Model(model.clone()),
                Frame::from_pt(72.0, 72.0, 200.0, 150.0),
            );
            object.anchor = Anchor::Page(0);
            edit.add_object(object)
        })
        .unwrap();
    let bytes = write_odt(editor.document()).unwrap();
    keep("obj-model.odt", &bytes);
    let read = read_odt(&bytes).unwrap();
    let kinds: Vec<ObjectKind> = read.objects().iter().map(|o| o.kind.clone()).collect();
    assert!(matches!(&kinds[0], ObjectKind::Model(m) if m.name == model.name));
    assert_eq!(kinds, [ObjectKind::Model(model)]);
    // Kept as a plugin of its media type, with a picture of it turned
    // after it, which other programs show.
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(&bytes)).unwrap();
    let mut content = String::new();
    archive
        .by_name("content.xml")
        .unwrap()
        .read_to_string(&mut content)
        .unwrap();
    assert!(
        content.contains(r#"draw:mime-type="model/vnd.usdz+zip""#),
        "{content}"
    );
    assert!(content.contains(r#"draw:name="Yaw" draw:value="30.5""#));
    assert!(content.contains(r#"draw:name="Pitch" draw:value="-12.25""#));
    assert!(content.contains(r#"draw:name="Roll" draw:value="-40""#));
    let poster = content.split("<draw:image xlink:href=\"").nth(1).unwrap();
    let poster = &poster[..poster.find('"').unwrap()];
    let mut png = Vec::new();
    archive
        .by_name(poster)
        .unwrap()
        .read_to_end(&mut png)
        .unwrap();
    let picture = desk_model::Picture::from_png(png).unwrap();
    assert_eq!((picture.width(), picture.height()), (400, 300));
    assert!(archive.by_name("Models/object1.usdz").is_ok());
}

#[test]
fn w116_a_glb_keeps_its_file_and_its_media_type() {
    use desk_model::{Anchor, Frame, Object, ObjectKind};
    let path = format!(
        "{}/../desk-3d/tests/data/animated.glb",
        env!("CARGO_MANIFEST_DIR")
    );
    let model = desk_model::Model3d::from_bytes(std::fs::read(path).unwrap())
        .unwrap()
        .turned(-2000, 1500);
    assert_eq!(model.format(), desk_model::ModelFormat::Glb);
    let mut editor = desk_model::Editor::new(Document::new_word_processing());
    editor
        .edit("3D Object", |edit| {
            let mut object = Object::new(
                edit.new_id(),
                ObjectKind::Model(model.clone()),
                Frame::from_pt(72.0, 72.0, 200.0, 150.0),
            );
            object.anchor = Anchor::Page(0);
            edit.add_object(object)
        })
        .unwrap();
    let bytes = write_odt(editor.document()).unwrap();
    keep("obj-model-glb.odt", &bytes);
    let read = read_odt(&bytes).unwrap();
    let kinds: Vec<ObjectKind> = read.objects().iter().map(|o| o.kind.clone()).collect();
    assert_eq!(kinds, [ObjectKind::Model(model)]);
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(&bytes)).unwrap();
    let mut manifest = String::new();
    std::io::Read::read_to_string(
        &mut archive.by_name("META-INF/manifest.xml").unwrap(),
        &mut manifest,
    )
    .unwrap();
    let entry = manifest
        .split("<manifest:file-entry")
        .find(|e| e.contains(".glb\""))
        .unwrap_or_else(|| panic!("{manifest}"));
    assert!(
        entry.contains(r#"manifest:media-type="model/gltf-binary""#),
        "{entry}"
    );
}

#[test]
fn obj_18_movies_of_other_programs_are_read() {
    let content = r##"<?xml version="1.0" encoding="UTF-8"?>
<office:document-content xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0"
  xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0"
  xmlns:draw="urn:oasis:names:tc:opendocument:xmlns:drawing:1.0"
  xmlns:xlink="http://www.w3.org/1999/xlink"
  xmlns:svg="urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0" office:version="1.3">
<office:body><office:text>
<draw:frame text:anchor-type="page" text:anchor-page-number="1" svg:x="1in" svg:y="1in" svg:width="2in" svg:height="1in"><draw:plugin xlink:href="Media/song.mp3" draw:mime-type="application/vnd.sun.star.media"><draw:param draw:name="Loop" draw:value="true"/><draw:param draw:name="VolumeDB" draw:value="-6"/></draw:plugin><svg:desc>A song</svg:desc></draw:frame>
<text:p/>
</office:text></office:body></office:document-content>"##;
    let mut source = desk_odf::read_streams(content, None, None).unwrap();
    source
        .pictures
        .push(("Media/song.mp3".into(), (*b"ID3\x04\0\0\0\0\0\0").into()));
    let document = import(&source).unwrap();
    let desk_model::ObjectKind::Media(media) = &document.objects().iter().next().unwrap().kind
    else {
        panic!();
    };
    assert_eq!(
        (media.repeat, media.volume, media.is_sound()),
        (desk_model::Repeat::Loop, 50, true)
    );
    // The description of the frame (W118).
    assert_eq!(media.description.as_deref(), Some("A song"));
}

#[test]
fn int_05_est_21_master_objects_are_kept_in_the_master_pages_of_their_sections() {
    use desk_model::{
        Anchor, Editor, Fill, Frame, Object, ObjectKind, ParaAttrs, Position, Rgba, Section, Shape,
        Start,
    };
    let mut editor = Editor::new(Document::new_word_processing());
    let start = editor.document().start();
    let second = editor
        .edit("Masters", |edit| {
            let at = edit.insert_text(start, "One")?;
            let at = edit.split_paragraph(at)?;
            edit.insert_text(at, "Two")?;
            edit.set_paragraph_attrs(
                Position::new(at.paragraph, 0),
                Position::new(at.paragraph, 0),
                &ParaAttrs {
                    start: Some(Some(std::sync::Arc::new(Start::Section(
                        Section {
                            own_margins: true,
                            ..Section::default()
                        },
                        desk_model::Layout::default(),
                    )))),
                    ..ParaAttrs::default()
                },
            )?;
            let second = edit.document().body().get(1).unwrap().id();
            for (i, section) in [None, Some(second)].into_iter().enumerate() {
                let mut object = Object::new(
                    edit.new_id(),
                    Shape::Ellipse.into(),
                    Frame::from_pt(100.0 + 50.0 * i as f64, 300.0, 200.0, 120.0),
                );
                object.anchor = Anchor::Master(section, desk_model::MarginPages::Default);
                object.style.fill = Some(Fill::Color(Rgba::rgb(0x33, 0x66, 0x99)));
                edit.add_object(object)?;
            }
            // And one on the page, as before.
            let mut object = Object::new(
                edit.new_id(),
                Shape::Rectangle.into(),
                Frame::from_pt(72.0, 72.0, 50.0, 50.0),
            );
            object.anchor = Anchor::Page(0);
            edit.add_object(object)?;
            Ok(second)
        })
        .unwrap();
    let document = editor.document().clone();
    let bytes = write_odt(&document).unwrap();
    keep("int-master-objects.odt", &bytes);
    let read = read_odt(&bytes).unwrap();
    let second_read = read.body().get(1).unwrap().id();
    let mut anchors: Vec<(Anchor, ObjectKind, Frame, Option<Fill>)> = read
        .objects()
        .iter()
        .map(|o| (o.anchor, o.kind.clone(), o.frame, o.style.fill.clone()))
        .collect();
    anchors.sort_by_key(|(a, ..)| format!("{a:?}"));
    let mut expected: Vec<(Anchor, ObjectKind, Frame, Option<Fill>)> = document
        .objects()
        .iter()
        .map(|o| {
            let anchor = match o.anchor {
                Anchor::Master(Some(id), pages) if id == second => {
                    Anchor::Master(Some(second_read), pages)
                }
                other => other,
            };
            (anchor, o.kind.clone(), o.frame, o.style.fill.clone())
        })
        .collect();
    expected.sort_by_key(|(a, ..)| format!("{a:?}"));
    assert_eq!(anchors, expected);
}

#[test]
fn obj_30_obj_34_a_turned_group_is_saved_with_its_objects_turned() {
    use desk_model::{Anchor, Editor, Frame, Object, ObjectKind, Shape};
    let mut editor = Editor::new(Document::new_word_processing());
    editor
        .edit("Group", |edit| {
            let a = Object::new(
                edit.new_id(),
                Shape::Rectangle.into(),
                Frame::from_pt(100.0, 100.0, 50.0, 50.0),
            );
            let b = Object::new(
                edit.new_id(),
                Shape::Ellipse.into(),
                Frame::from_pt(250.0, 150.0, 50.0, 50.0),
            );
            let mut group = Object::new(
                edit.new_id(),
                ObjectKind::Group(std::sync::Arc::from(vec![a, b])),
                Frame::from_pt(100.0, 100.0, 200.0, 100.0),
            );
            group.anchor = Anchor::Page(0);
            group.rotation = 9_000;
            edit.add_object(group)
        })
        .unwrap();
    let bytes = write_odt(editor.document()).unwrap();
    keep("obj-turned-group.odt", &bytes);
    let read = read_odt(&bytes).unwrap();
    let group = read.objects().iter().next().unwrap();
    // The group is turned too, and its objects are where they show.
    assert_eq!(group.rotation, 9_000);
    let centers: Vec<(i64, i64, i32)> = group
        .loosened()
        .iter()
        .map(|o| {
            let f = o.frame;
            (
                (f.x.to_pt() + f.width.to_pt() / 2.0).round() as i64,
                (f.y.to_pt() + f.height.to_pt() / 2.0).round() as i64,
                o.rotation,
            )
        })
        .collect();
    // A quarter turn counterclockwise about the center of the group,
    // (200, 150): the left of it goes below, and the right above.
    assert_eq!(centers, [(175, 225, 9_000), (225, 75, 9_000)]);
}

#[test]
fn b124_ac18_a_flipped_group_is_saved_with_its_objects_where_they_show() {
    use desk_model::{Anchor, Editor, Frame, Object, ObjectKind, Shape};
    let mut editor = Editor::new(Document::new_word_processing());
    editor
        .edit("Group", |edit| {
            let mut a = Object::new(
                edit.new_id(),
                Shape::triangle().into(),
                Frame::from_pt(100.0, 100.0, 50.0, 50.0),
            );
            a.rotation = 3_000;
            let b = Object::new(
                edit.new_id(),
                Shape::Ellipse.into(),
                Frame::from_pt(250.0, 150.0, 50.0, 50.0),
            );
            let mut group = Object::new(
                edit.new_id(),
                ObjectKind::Group(vec![a, b].into()),
                Frame::from_pt(100.0, 100.0, 200.0, 100.0),
            );
            group.anchor = Anchor::Page(0);
            group.flip_horizontal = true;
            edit.add_object(group)
        })
        .unwrap();
    let bytes = write_odt(editor.document()).unwrap();
    keep("obj-flipped-group.odt", &bytes);
    let read = read_odt(&bytes).unwrap();
    let group = read.objects().iter().next().unwrap();
    let shown: Vec<(i64, i64, i32, bool)> = group
        .loosened()
        .iter()
        .map(|o| {
            let f = o.frame;
            (
                (f.x.to_pt() + f.width.to_pt() / 2.0).round() as i64,
                (f.y.to_pt() + f.height.to_pt() / 2.0).round() as i64,
                o.rotation,
                o.flip_horizontal,
            )
        })
        .collect();
    // Across the middle of the group, at 200: the left one is on the
    // right, mirrored and turned the other way.
    assert_eq!(shown, [(275, 125, 33_000, true), (125, 175, 0, true)]);
}

#[test]
fn int_05_objects_in_the_headers_of_other_programs_go_on_the_master() {
    let content = r##"<?xml version="1.0" encoding="UTF-8"?>
<office:document-content xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0"
  xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" office:version="1.3">
<office:body><office:text><text:p>Body</text:p></office:text></office:body></office:document-content>"##;
    let styles = r##"<?xml version="1.0" encoding="UTF-8"?>
<office:document-styles xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0"
  xmlns:style="urn:oasis:names:tc:opendocument:xmlns:style:1.0"
  xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0"
  xmlns:draw="urn:oasis:names:tc:opendocument:xmlns:drawing:1.0"
  xmlns:fo="urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0"
  xmlns:svg="urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0" office:version="1.3">
<office:automatic-styles>
<style:page-layout style:name="pm1"><style:page-layout-properties fo:page-width="612pt" fo:page-height="792pt" fo:margin-top="36pt" fo:margin-bottom="36pt" fo:margin-left="72pt" fo:margin-right="72pt"/>
<style:header-style><style:header-footer-properties fo:min-height="20pt" fo:margin-bottom="16pt"/></style:header-style>
<style:footer-style><style:header-footer-properties fo:min-height="20pt" fo:margin-top="16pt"/></style:footer-style>
</style:page-layout>
</office:automatic-styles>
<office:master-styles><style:master-page style:name="Standard" style:page-layout-name="pm1">
<style:header><text:p>Logo<draw:rect text:anchor-type="paragraph" svg:x="300pt" svg:y="2pt" svg:width="40pt" svg:height="20pt"/></text:p></style:header>
<style:footer><text:p><draw:ellipse text:anchor-type="paragraph" svg:x="0pt" svg:y="0pt" svg:width="10pt" svg:height="10pt"/>Foot</text:p></style:footer>
</style:master-page></office:master-styles></office:document-styles>"##;
    let document = import(&desk_odf::read_streams(content, Some(styles), None).unwrap()).unwrap();
    let setup = *document.page_setup();
    let objects: Vec<&desk_model::Object> = document.objects().iter().collect();
    assert_eq!(objects.len(), 2, "{objects:?}");
    assert!(
        objects
            .iter()
            .all(|o| o.anchor == desk_model::Anchor::Master(None, desk_model::MarginPages::Default))
    );
    // The rectangle stands two points below the top of the header, from
    // the left margin, as the paragraph it moved with.
    let header = &objects[0].frame;
    assert_eq!(
        (header.x.to_pt(), header.y.to_pt()),
        (372.0, setup.header_margin.to_pt() + 2.0)
    );
    // The circle, at the top of the footer.
    let footer = &objects[1].frame;
    assert_eq!(
        footer.y.to_pt(),
        (setup.height - setup.footer_margin).to_pt() - 20.0
    );
}

#[test]
fn int_03_page_layout_documents_keep_their_pages_and_have_no_body() {
    use desk_model::{Anchor, Editor, Frame, Object, Shape};
    let mut editor = Editor::new(Document::new_page_layout());
    editor
        .edit("Pages", |edit| {
            let mut setup = *edit.document().page_setup();
            setup.layout_pages = Some(3);
            edit.set_page_setup(setup)?;
            for page in [1, 2] {
                let mut object = Object::new(
                    edit.new_id(),
                    Shape::Rectangle.into(),
                    Frame::from_pt(100.0, 100.0 * f64::from(page), 80.0, 60.0),
                );
                object.anchor = Anchor::Page(page);
                edit.add_object(object)?;
            }
            Ok(())
        })
        .unwrap();
    let bytes = write_odt(editor.document()).unwrap();
    keep("int-page-layout.odt", &bytes);
    // Other programs see three pages.
    let odf = desk_odf::read_odt(&bytes).unwrap();
    assert_eq!(odf.body.len(), 3);
    let read = read_odt(&bytes).unwrap();
    assert_eq!(read.page_setup().layout_pages, Some(3));
    assert_eq!(read.body().len(), 1);
    assert!(read.body().get(0).unwrap().is_empty());
    let anchors: Vec<Anchor> = read.objects().iter().map(|o| o.anchor).collect();
    assert_eq!(anchors, [Anchor::Page(1), Anchor::Page(2)]);
}

#[test]
fn obj_28_fixed_guides_are_kept_in_the_settings() {
    use desk_model::{Editor, FixedGuide, Length};
    let mut editor = Editor::new(Document::new_word_processing());
    // Each guide is on its page, as in Pages; one of a document saved
    // before guides had pages is on all of them.
    let guides = vec![
        FixedGuide {
            page: None,
            vertical: false,
            at: Length::from_pt(144.5),
        },
        FixedGuide {
            page: Some(0),
            vertical: true,
            at: Length::from_pt(72.0),
        },
        FixedGuide {
            page: Some(2),
            vertical: false,
            at: Length::from_pt(102.0),
        },
    ];
    editor
        .edit("Guides", |edit| {
            let mut settings = edit.document().text_settings().clone();
            settings.guides.clone_from(&guides);
            edit.set_text_settings(settings)
        })
        .unwrap();
    let bytes = write_odt(editor.document()).unwrap();
    let odf = desk_odf::read_odt(&bytes).unwrap();
    assert_eq!(odf.text_settings.guides.len(), 3);
    let read = read_odt(&bytes).unwrap();
    assert_eq!(read.text_settings().guides, guides);
}

#[test]
fn obj_41_advanced_gradients_round_trip_and_round_ones_of_other_programs_are_read() {
    use desk_model::{
        Editor, Fill, Frame, Gradient, GradientStop, Object, ObjectKind, Shape, Wrap,
    };
    let linear = Gradient {
        stops: vec![
            GradientStop {
                blend: 300,
                ..GradientStop::new(0, Rgba::rgb(255, 0, 0))
            },
            GradientStop::new(
                400,
                Rgba {
                    a: 128,
                    ..Rgba::rgb(0, 255, 0)
                },
            ),
            GradientStop::new(1000, Rgba::rgb(0, 0, 255)),
        ],
        angle: 9000,
        center: None,
    };
    let radial = Gradient {
        stops: vec![
            GradientStop::new(0, Rgba::WHITE),
            GradientStop::new(1000, Rgba::rgb(0, 0, 128)),
        ],
        angle: 0,
        center: Some((250, 700)),
    };
    let mut editor = Editor::new(Document::new_word_processing());
    editor
        .edit("Objects", |edit| {
            for (x, gradient) in [(10.0, &linear), (100.0, &radial)] {
                let mut shape = Object::new(
                    edit.new_id(),
                    ObjectKind::Shape(Shape::Rectangle),
                    Frame::from_pt(x, 10.0, 60.0, 40.0),
                );
                shape.style.fill = Some(Fill::Advanced(gradient.clone()));
                shape.wrap = Wrap::Through;
                edit.add_object(shape)?;
            }
            Ok(())
        })
        .unwrap();
    let bytes = write_odt(editor.document()).unwrap();
    keep("obj-41-advanced-gradients.odt", &bytes);
    let again = read_odt(&bytes).unwrap();
    let fills: Vec<_> = again
        .objects()
        .iter()
        .map(|o| o.style.fill.clone())
        .collect();
    assert_eq!(
        fills,
        [Some(Fill::Advanced(linear)), Some(Fill::Advanced(radial))]
    );
    // Other programs see the first and last colors, the end color of a
    // radial gradient in its middle.
    let written = export(editor.document());
    let round = written
        .gradients
        .iter()
        .find(|g| g.style == "radial")
        .unwrap();
    assert_eq!(round.center, Some((25.0, 70.0)));
    assert_eq!(round.end_color.unwrap().to_string(), "#ffffff");

    let ns = r#"xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0"
  xmlns:style="urn:oasis:names:tc:opendocument:xmlns:style:1.0"
  xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0"
  xmlns:draw="urn:oasis:names:tc:opendocument:xmlns:drawing:1.0"
  xmlns:svg="urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0"
  office:version="1.3""#;
    let styles = format!(
        r##"<office:document-styles {ns}><office:styles>
  <draw:gradient draw:name="Glow" draw:style="radial" draw:start-color="#000000"
    draw:end-color="#ffff00" draw:cx="30%" draw:cy="40%" draw:border="0%"/>
  <draw:gradient draw:name="Band" draw:style="axial" draw:start-color="#0000ff"
    draw:end-color="#ffffff" draw:angle="0" draw:border="0%"/>
 </office:styles></office:document-styles>"##
    );
    let content = format!(
        r##"<office:document-content {ns}>
 <office:automatic-styles>
  <style:style style:name="gr1" style:family="graphic">
   <style:graphic-properties draw:fill="gradient" draw:fill-gradient-name="Glow"/>
  </style:style>
  <style:style style:name="gr2" style:family="graphic">
   <style:graphic-properties draw:fill="gradient" draw:fill-gradient-name="Band"/>
  </style:style>
 </office:automatic-styles>
 <office:body><office:text>
  <text:p>Text<draw:rect text:anchor-type="paragraph" draw:style-name="gr1"
     svg:width="2cm" svg:height="1cm" svg:x="1cm" svg:y="0.5cm"/><draw:rect
     text:anchor-type="paragraph" draw:style-name="gr2"
     svg:width="2cm" svg:height="1cm" svg:x="4cm" svg:y="0.5cm"/></text:p>
 </office:text></office:body>
</office:document-content>"##
    );
    let source = odf::read_streams(&content, Some(&styles), None).unwrap();
    let document = import(&source).unwrap();
    let fills: Vec<_> = document
        .objects()
        .iter()
        .map(|o| o.style.fill.clone())
        .collect();
    assert_eq!(
        fills[0],
        Some(Fill::Advanced(Gradient {
            stops: vec![
                GradientStop::new(0, Rgba::rgb(255, 255, 0)),
                GradientStop::new(1000, Rgba::BLACK),
            ],
            angle: 27000,
            center: Some((300, 400)),
        }))
    );
    // Blue at both ends and white in the middle, going down.
    assert_eq!(
        fills[1],
        Some(Fill::Advanced(Gradient {
            stops: vec![
                GradientStop::new(0, Rgba::rgb(0, 0, 255)),
                GradientStop::new(500, Rgba::WHITE),
                GradientStop::new(1000, Rgba::rgb(0, 0, 255)),
            ],
            angle: 27000,
            center: None,
        }))
    );
}

#[test]
fn obj_04_obj_36_masks_of_a_shape_and_picture_frames_round_trip() {
    use desk_model::{
        Editor, FrameStyle, Object, ObjectKind, Picture, PictureFrame, PictureSettings, Shape, Wrap,
    };
    let s = desk_model::POLYGON_SCALE;
    let shapes = [
        Shape::Ellipse,
        Shape::RoundedRectangle {
            radius: Length::from_points(10),
        },
        Shape::Polygon(std::sync::Arc::from(&[(0, 0), (s, s), (0, s)][..])),
        Shape::Star {
            points: 5,
            inner: 4_000,
        },
    ];
    let mut editor = Editor::new(Document::new_word_processing());
    editor
        .edit("Objects", |edit| {
            for (i, style) in FrameStyle::ALL.into_iter().enumerate() {
                let mut picture = Object::new(
                    edit.new_id(),
                    ObjectKind::Image(Picture::from_png(pixel_png()).unwrap()),
                    desk_model::Frame::from_pt(10.0 + 70.0 * i as f64, 10.0, 60.0, 40.0),
                );
                picture.picture = PictureSettings {
                    mask: Some(desk_model::Frame::from_pt(-5.0, 0.0, 70.0, 40.0)),
                    mask_shape: Some(shapes[i % shapes.len()].clone()),
                    ..PictureSettings::default()
                };
                picture.style.frame = Some(PictureFrame {
                    style,
                    scale: 50 + 25 * i as u16,
                });
                picture.wrap = Wrap::Through;
                edit.add_object(picture)?;
            }
            Ok(())
        })
        .unwrap();
    let bytes = write_odt(editor.document()).unwrap();
    keep("obj-04-36-masks-frames.odt", &bytes);
    let again = read_odt(&bytes).unwrap();
    let read: Vec<_> = again
        .objects()
        .iter()
        .map(|o| (o.picture.mask_shape.clone(), o.style.frame))
        .collect();
    let written: Vec<_> = editor
        .document()
        .objects()
        .iter()
        .map(|o| (o.picture.mask_shape.clone(), o.style.frame))
        .collect();
    assert_eq!(read, written);
}

#[test]
fn est_19_masters_of_the_first_page_and_the_left_pages_round_trip() {
    use desk_model::{Anchor, Editor, Frame, MarginPages, Object, ObjectKind, Section, Shape};
    let mut editor = Editor::new(Document::new_word_processing());
    editor
        .edit("Masters", |edit| {
            let mut setup = *edit.document().page_setup();
            setup.section = Section {
                first_page_different: true,
                left_right_different: true,
                ..setup.section
            };
            edit.set_page_setup(setup)?;
            for (i, pages) in [MarginPages::Default, MarginPages::First, MarginPages::Left]
                .into_iter()
                .enumerate()
            {
                let mut object = Object::new(
                    edit.new_id(),
                    ObjectKind::Shape(Shape::Rectangle),
                    Frame::from_pt(100.0 + 60.0 * i as f64, 60.0, 50.0, 50.0),
                );
                object.anchor = Anchor::Master(None, pages);
                edit.add_object(object)?;
            }
            Ok(())
        })
        .unwrap();
    let bytes = write_odt(editor.document()).unwrap();
    keep("est-19-masters.odt", &bytes);
    let again = read_odt(&bytes).unwrap();
    let mut anchors: Vec<_> = again
        .objects()
        .iter()
        .map(|o| (o.frame.x.to_pt().round() as i64, o.anchor))
        .collect();
    anchors.sort_by_key(|a| a.0);
    assert_eq!(
        anchors,
        [
            (100, Anchor::Master(None, MarginPages::Default)),
            (160, Anchor::Master(None, MarginPages::First)),
            (220, Anchor::Master(None, MarginPages::Left)),
        ]
    );
}

#[test]
fn est_12_est_13_objects_in_the_lines_of_headers_and_notes_round_trip() {
    use desk_model::{
        Anchor, FIELD_CHARACTER, Field, Frame, MarginKind, MarginPages, MarginPlace, Note, Object,
        ObjectKind, Picture, Shape,
    };
    let mut document = Document::new_word_processing();
    let body = document.styles().default_paragraph();
    let mark = FIELD_CHARACTER.to_string();
    let marked = |object| CharAttrs {
        field: Some(Some(Field::ObjectMark { object })),
        ..CharAttrs::default()
    };
    // A picture in the header, after a word.
    let logo = document.new_id();
    let header = Paragraph::from_runs(
        document.new_id(),
        body,
        ParaAttrs::default(),
        vec![
            Run::new("Logo "),
            Run::with_attrs(&mark, None, marked(logo)),
        ],
    )
    .unwrap();
    let place = MarginPlace::new(MarginKind::Header, MarginPages::Default);
    document
        .apply(Op::SetHeaderFooter {
            section: None,
            place,
            paragraphs: vec![header],
        })
        .unwrap();
    let mut picture = Object::new(
        logo,
        ObjectKind::Image(Picture::from_png(pixel_png()).unwrap()),
        Frame::from_pt(0.0, 0.0, 30.0, 20.0),
    );
    picture.anchor = Anchor::InText;
    document
        .apply(Op::InsertObject {
            index: 0,
            object: picture,
        })
        .unwrap();
    // A shape in a note.
    let note = document.new_id();
    let square = document.new_id();
    let noted = Paragraph::from_runs(
        document.new_id(),
        body,
        ParaAttrs::default(),
        vec![
            Run::with_attrs(
                &mark,
                None,
                CharAttrs {
                    field: Some(Some(Field::NoteMark { note })),
                    ..CharAttrs::default()
                },
            ),
            Run::new("See "),
            Run::with_attrs(&mark, None, marked(square)),
        ],
    )
    .unwrap();
    document
        .apply(Op::SetNote {
            id: note,
            note: Some(Note {
                id: note,
                mark: None,
                paragraphs: vec![noted].into(),
            }),
        })
        .unwrap();
    let mut shape = Object::new(
        square,
        ObjectKind::Shape(Shape::Rectangle),
        Frame::from_pt(0.0, 0.0, 12.0, 12.0),
    );
    shape.anchor = Anchor::InText;
    document
        .apply(Op::InsertObject {
            index: 1,
            object: shape,
        })
        .unwrap();
    let text = Paragraph::from_runs(
        document.new_id(),
        body,
        ParaAttrs::default(),
        vec![
            Run::new("Text"),
            Run::with_attrs(
                &mark,
                None,
                CharAttrs {
                    field: Some(Some(Field::NoteMark { note })),
                    baseline: Some(Baseline::Superscript),
                    ..CharAttrs::default()
                },
            ),
        ],
    )
    .unwrap();
    document
        .apply(Op::InsertParagraph {
            index: 1,
            paragraph: text,
        })
        .unwrap();
    let bytes = write_odt(&document).unwrap();
    keep("est-12-13-inline-objects.odt", &bytes);
    let again = read_odt(&bytes).unwrap();
    let marks = again.story_object_marks();
    assert_eq!(marks.len(), 2, "{marks:?}");
    let mut kinds: Vec<(bool, (f64, f64))> = marks
        .iter()
        .map(|(id, (story, _))| {
            let object = again.objects().get(*id).unwrap();
            assert_eq!(object.anchor, Anchor::InText);
            (
                matches!(story, desk_model::Story::Margin { .. }),
                (object.frame.width.to_pt(), object.frame.height.to_pt()),
            )
        })
        .collect();
    kinds.sort_by_key(|a| a.0);
    assert_eq!(kinds, [(false, (12.0, 12.0)), (true, (30.0, 20.0))]);
}

#[test]
fn int_22_a_file_of_desk_reads_with_no_warnings() {
    let bytes = write_odt(&sample()).unwrap();
    let (_, log) = desk_filters::read_odt_logged(&bytes).unwrap();
    assert!(log.is_empty(), "{:?}", log.entries());
}

#[test]
fn int_22_what_a_file_of_another_program_loses_is_listed() {
    use desk_filters::log::{Content, FileProblem, Warning};
    use std::io::Write;
    let content = r#"<?xml version="1.0" encoding="UTF-8"?>
<office:document-content xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" xmlns:table="urn:oasis:names:tc:opendocument:xmlns:table:1.0" xmlns:draw="urn:oasis:names:tc:opendocument:xmlns:drawing:1.0" xmlns:xlink="http://www.w3.org/1999/xlink" xmlns:svg="urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0" xmlns:dc="http://purl.org/dc/elements/1.1/" office:version="1.3">
<office:body><office:text>
<text:tracked-changes>
<text:changed-region text:id="c1"><text:deletion><text:p>gone</text:p></text:deletion></text:changed-region>
<text:changed-region text:id="c2"><text:insertion/></text:changed-region>
<text:changed-region text:id="c3"><text:format-change/></text:changed-region>
</text:tracked-changes>
<text:p>Before<office:annotation><dc:creator>Ana</dc:creator><text:p>A note</text:p></office:annotation> <text:change-start text:change-id="c2"/>new<text:change-end text:change-id="c2"/><text:change text:change-id="c1"/></text:p>
<table:table table:name="T"><table:table-column/><table:table-row><table:table-cell><text:p>Cell</text:p></table:table-cell></table:table-row></table:table>
<text:p><draw:frame draw:name="Chart" svg:width="5cm" svg:height="3cm" text:anchor-type="as-char"><draw:object xlink:href="./Object 1"/></draw:frame><draw:frame draw:name="Picture" svg:width="1cm" svg:height="1cm" text:anchor-type="as-char"><draw:image xlink:href="Pictures/a.png"/></draw:frame></text:p>
</office:text></office:body></office:document-content>"#;
    let mut bytes = Vec::new();
    {
        let mut zip = zip::ZipWriter::new(std::io::Cursor::new(&mut bytes));
        let stored = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Stored);
        zip.start_file("mimetype", stored).unwrap();
        zip.write_all(b"application/vnd.oasis.opendocument.text")
            .unwrap();
        zip.start_file("content.xml", stored).unwrap();
        zip.write_all(content.as_bytes()).unwrap();
        zip.finish().unwrap();
    }
    let (document, log) = desk_filters::read_odt_logged(&bytes).unwrap();
    let found: Vec<(Warning, usize)> = log
        .entries()
        .iter()
        .map(|e| (e.warning.clone(), e.count))
        .collect();
    assert_eq!(
        found,
        [
            (Warning::Content(Content::UnreadObjects), 1),
            (
                Warning::Content(Content::File("Pictures/a.png".into(), FileProblem::Missing)),
                1
            ),
            // Insertions and deletions are read; the change of formatting
            // has no marks in the text, so it is left out (W148).
            (Warning::Content(Content::AcceptedChanges), 1),
        ]
    );
    // The comment of the body is read, on the word before it (W149).
    let comment = document.comments().iter().next().unwrap();
    assert_eq!(
        (comment.author.as_ref(), comment.text.as_ref()),
        ("Ana", "A note")
    );
    // The table is read as a table, in a paragraph of its own.
    let tables: Vec<_> = document
        .objects()
        .iter()
        .filter_map(|o| match &o.kind {
            desk_model::ObjectKind::Table(t) => Some(t.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(tables.len(), 1);
    assert_eq!(
        tables[0].cell(0, 0).content,
        desk_table::Content::Text("Cell".into())
    );
}

/// The bytes of an ODT file whose text has the frames of `content`, with
/// the `files` of its package.
fn odt_with(content: &str, files: &[(&str, &[u8])]) -> Vec<u8> {
    use std::io::Write;
    let content = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<office:document-content xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" xmlns:draw="urn:oasis:names:tc:opendocument:xmlns:drawing:1.0" xmlns:xlink="http://www.w3.org/1999/xlink" xmlns:svg="urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0" office:version="1.3">
<office:body><office:text><text:p>{content}</text:p></office:text></office:body></office:document-content>"#
    );
    let mut bytes = Vec::new();
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(&mut bytes));
    let options = zip::write::SimpleFileOptions::default();
    let mimetype: &[u8] = b"application/vnd.oasis.opendocument.text";
    for (name, data) in [("mimetype", mimetype), ("content.xml", content.as_bytes())]
        .iter()
        .chain(files)
    {
        zip.start_file(*name, options).unwrap();
        zip.write_all(data).unwrap();
    }
    zip.finish().unwrap();
    bytes
}

#[test]
fn b194_each_picture_that_desk_does_not_open_is_named_with_the_reason() {
    // It was left out with no line in the log, and the automatic save
    // wrote the file again without it.
    let frame = |images: &[&str]| {
        let images: String = images
            .iter()
            .map(|href| format!(r#"<draw:image xlink:href="{href}"/>"#))
            .collect();
        format!(
            r#"<draw:frame svg:width="1cm" svg:height="1cm" text:anchor-type="as-char">{images}</draw:frame>"#
        )
    };
    let good =
        include_bytes!("../../../corpus/fixtures/pages/obj-18-audio-video.pages/desk-pattern.png");
    let content = [
        frame(&["Pictures/good.png"]),
        frame(&["Pictures/bitmap.bmp"]),
        // Named once, whatever the number of frames that show it.
        frame(&["Pictures/bitmap.bmp"]),
        frame(&["./Pictures/broken.png"]),
        frame(&["Pictures/gone.png"]),
        frame(&["https://example.org/far.png"]),
        // Another picture stands for it, and the file would lose it.
        frame(&["Pictures/drawing.emf", "Pictures/good.png"]),
    ]
    .concat();
    let bytes = odt_with(
        &content,
        &[
            ("Pictures/good.png", good),
            ("Pictures/bitmap.bmp", b"BM a bitmap"),
            ("Pictures/broken.png", b"\x89PNG\r\n\x1a\n and no more"),
            ("Pictures/drawing.emf", b"\x01\0\0\0 a metafile"),
        ],
    );
    let (document, log) = desk_filters::read_odt_logged(&bytes).unwrap();
    assert_eq!(document.objects().iter().count(), 2);
    let mut found: Vec<String> = log.entries().iter().map(ToString::to_string).collect();
    found.sort();
    assert_eq!(
        found,
        [
            "Left out “Pictures/bitmap.bmp”, in a format that Desk does not open (1)",
            "Left out “Pictures/broken.png”, which is damaged or too large (1)",
            "Left out “Pictures/drawing.emf”, in a format that Desk does not open (1)",
            "Left out “Pictures/gone.png”, which is not in the file (1)",
            "Left out “https://example.org/far.png”, which is outside the file (1)",
        ]
    );
}

#[test]
fn b194_a_missing_picture_that_a_second_one_stands_for_is_not_lost() {
    let frame = |first: &str, second: &str| {
        format!(
            r#"<text:p><draw:frame svg:width="1cm" svg:height="1cm" text:anchor-type="as-char"><draw:image xlink:href="{first}"/><draw:image xlink:href="{second}"/></draw:frame></text:p>"#
        )
    };
    let picture =
        include_bytes!("../../../corpus/fixtures/pages/phase6-newsletter.pages/test-picture.png");
    let files: [(&str, &[u8]); 1] = [("Pictures/a.png", picture)];
    let log = |body: &str| {
        let bytes = odt_with(body, &files);
        let (document, log) = desk_filters::read_odt_logged(&bytes).unwrap();
        let lost: Vec<String> = log.entries().iter().map(ToString::to_string).collect();
        (document.objects().len(), lost)
    };
    let shown = frame("Pictures/gone.svg", "Pictures/a.png")
        + &frame("Pictures/a.png", "Pictures/away.svg");
    assert_eq!(log(&shown), (2, Vec::new()));
    // With none that opens, the picture is lost.
    let (shown, lost) = log(&frame("Pictures/gone.svg", "Pictures/gone.png"));
    assert_eq!((shown, lost.len()), (0, 2), "{lost:?}");
}

#[test]
fn b194_captured_pages_have_pictures_of_their_own_and_a_damaged_one_is_logged() {
    use desk_model::{Editor, Position, Section, Start};
    // Desk numbers the pictures of each package from one, so the document
    // and the pages captured in it have different ones at the same path.
    let frame = r#"<draw:frame svg:width="1cm" svg:height="1cm" text:anchor-type="as-char"><draw:image xlink:href="Pictures/a.png"/></draw:frame>"#;
    let own =
        include_bytes!("../../../corpus/fixtures/pages/obj-18-audio-video.pages/desk-pattern.png");
    let other =
        include_bytes!("../../../corpus/fixtures/pages/phase6-newsletter.pages/test-picture.png");
    let with = |picture: &[u8]| read_odt(&odt_with(frame, &[("Pictures/a.png", picture)])).unwrap();
    let mine = with(own);
    let mine = mine.copy_fragment(mine.start(), mine.end()).unwrap();
    let mut editor = Editor::new(with(other));
    let (start, end) = (editor.document().start(), editor.document().end());
    editor
        .edit("Setup", |edit| {
            let at = edit.split_paragraph(end)?;
            let first = Position::new(at.paragraph, 0);
            let section = Start::Section(Section::default(), desk_model::Layout::default());
            let attrs = ParaAttrs {
                start: Some(Some(std::sync::Arc::new(section))),
                ..ParaAttrs::default()
            };
            edit.set_paragraph_attrs(first, first, &attrs)?;
            edit.capture_pages("Cover page", &[0])?;
            let at = edit.delete(start, end)?;
            edit.paste_fragment(at, &mine).map(drop)
        })
        .unwrap();
    let bytes = write_odt(editor.document()).unwrap();
    let mut editor = Editor::new(read_odt(&bytes).unwrap());
    let pictures = |document: &Document| -> Vec<&str> {
        document
            .objects()
            .iter()
            .filter_map(|o| match &o.kind {
                desk_model::ObjectKind::Image(picture) if picture.data() == own => Some("own"),
                desk_model::ObjectKind::Image(picture) if picture.data() == other => Some("other"),
                _ => None,
            })
            .collect()
    };
    assert_eq!(pictures(editor.document()), ["own"]);
    editor
        .edit("Insert", |edit| {
            edit.insert_captured_pages("Cover page", 2).map(drop)
        })
        .unwrap();
    assert_eq!(pictures(editor.document()), ["own", "other"]);

    let damaged = odt_with("", &[("Desk/Captures/1.odt", b"not a package")]);
    let (_, log) = desk_filters::read_odt_logged(&damaged).unwrap();
    let found: Vec<String> = log.entries().iter().map(ToString::to_string).collect();
    assert_eq!(found, ["Left out pages captured to insert again (1)"]);
}

#[test]
fn mod_04_mod_07_object_styles_and_the_objects_that_took_them_are_kept() {
    use desk_model::{Fill, Frame, GraphicStyle, Object, ObjectKind, ObjectStyleKind, Shape};
    let mut document = Document::new_word_processing();
    let blue = document
        .object_styles()
        .by_name(ObjectStyleKind::Shape, "Blue")
        .unwrap()
        .id;
    let (follows, changed) = document
        .transact("Styles", |edit| {
            let mine = edit.add_object_style(
                ObjectStyleKind::Shape,
                "Mine",
                GraphicStyle {
                    fill: Some(Fill::Color(Rgba::rgb(1, 2, 3))),
                    opacity: 70,
                    ..GraphicStyle::default()
                },
                None,
            )?;
            edit.set_default_object_style(mine)?;
            edit.rename_object_style(blue, "Sky")?;
            let mut ids = Vec::new();
            for x in [0.0, 120.0] {
                let id = edit.new_id();
                let object = Object::new(
                    id,
                    ObjectKind::Shape(Shape::Rectangle),
                    Frame::from_pt(x, 0.0, 100.0, 100.0),
                );
                edit.add_object(object)?;
                ids.push(id);
            }
            edit.apply_object_style(&ids, blue)?;
            // The second no longer looks as its style: no shadow.
            let mut changed = edit.document().objects().get(ids[1]).unwrap().clone();
            changed.style.shadow = None;
            edit.replace_object(changed)?;
            Ok((ids[0], ids[1]))
        })
        .unwrap()
        .0;
    let bytes = write_odt(&document).unwrap();
    keep("filters-object-styles.odt", &bytes);
    let read = read_odt(&bytes).unwrap();
    let styles = read.object_styles();
    assert_eq!(
        styles.iter().count(),
        document.object_styles().iter().count()
    );
    for style in document.object_styles().iter() {
        let again = styles.by_name(style.kind, &style.name).unwrap();
        assert_eq!(again.graphic, style.graphic, "{}", style.name);
    }
    assert_eq!(
        styles
            .default_for(ObjectStyleKind::Shape)
            .unwrap()
            .name
            .as_ref(),
        "Mine"
    );
    let objects: Vec<&Object> = read.objects().iter().collect();
    assert_eq!(objects.len(), 2);
    let (style, same) = read.object_style_of(objects[0]).unwrap();
    assert_eq!(style.name.as_ref(), "Sky");
    assert!(same);
    assert_eq!(
        objects[0].style,
        document.objects().get(follows).unwrap().style
    );
    // The changed one keeps its style and its own look, without the
    // shadow of the style showing through.
    let (style, same) = read.object_style_of(objects[1]).unwrap();
    assert_eq!(style.name.as_ref(), "Sky");
    assert!(!same);
    assert_eq!(objects[1].style.shadow, None);
    assert_eq!(
        objects[1].style,
        document.objects().get(changed).unwrap().style
    );
}

#[test]
fn b126_a_file_with_no_movie_styles_takes_those_of_the_library() {
    use desk_model::{ObjectStyleKind, ObjectStyles};
    let mut document = Document::new_word_processing();
    let mut old = ObjectStyles::default();
    for style in document.object_styles().iter() {
        if style.kind != ObjectStyleKind::Movie {
            old.insert(style.clone());
        }
    }
    let count = old.iter().count();
    document
        .transact("Old", |edit| edit.set_object_styles(old))
        .unwrap();
    let read = read_odt(&write_odt(&document).unwrap()).unwrap();
    let styles = read.object_styles();
    assert_eq!(styles.iter().count(), count + 6);
    assert_eq!(styles.of_kind(ObjectStyleKind::Movie).count(), 6);
}

#[test]
fn pxv_10_the_default_text_box_appearance_is_kept() {
    use desk_model::{Frame, Object, ObjectKind, TextBox, VerticalAlignment, Wrap};
    let mut document = Document::new_word_processing();
    let quote = document.new_id();
    document
        .transact("Styles", |edit| {
            edit.apply(Op::PutStyle {
                style: Style::from(ParagraphStyle::new(quote, "Quote")),
            })?;
            let paragraph = Paragraph::from_runs(
                edit.new_id(),
                quote,
                ParaAttrs {
                    alignment: Some(Alignment::Center),
                    ..ParaAttrs::default()
                },
                [Run::with_attrs(
                    "Note",
                    None,
                    CharAttrs {
                        weight: Some(FontWeight::BOLD),
                        color: Some(Rgba::rgb(200, 0, 0)),
                        ..CharAttrs::default()
                    },
                )],
            )?;
            let text = TextBox::new(std::sync::Arc::from([paragraph]), Length::from_points(9));
            let id = edit.new_id();
            let mut object = Object::new(
                id,
                ObjectKind::TextBox(text),
                Frame::from_pt(0.0, 0.0, 100.0, 100.0),
            );
            edit.document().give_default_style(&mut object);
            let text = object.text_box_mut().unwrap();
            (text.inset, text.vertical) = (Length::from_points(9), VerticalAlignment::Bottom);
            object.wrap = Wrap::AboveAndBelow;
            edit.add_object(object)?;
            edit.set_default_text_box(id, "Default")
        })
        .unwrap();
    let bytes = write_odt(&document).unwrap();
    keep("filters-default-text-box.odt", &bytes);
    let read = read_odt(&bytes).unwrap();
    let set = |document: &Document| {
        let kind = desk_model::ObjectStyleKind::TextBox;
        let style = document.object_styles().default_for(kind);
        style.and_then(|s| s.text.as_deref().cloned())
    };
    let (default, before) = (set(&read).unwrap(), set(&document).unwrap());
    assert_eq!(default.inset, before.inset);
    assert_eq!(default.vertical, VerticalAlignment::Bottom);
    assert_eq!(read.object_styles().text_box_wrap(), Wrap::AboveAndBelow);
    assert_eq!(default.paragraph.alignment, Some(Alignment::Center));
    assert_eq!(default.character.weight, Some(FontWeight::BOLD));
    assert_eq!(default.character.color, Some(Rgba::rgb(200, 0, 0)));
    let style = default.paragraph_style.and_then(|id| read.styles().get(id));
    assert_eq!(style.map(Style::name), Some("Quote"));
    // A document that never set it reads back with the default of Desk.
    let new = Document::new_word_processing();
    let plain = read_odt(&write_odt(&new).unwrap()).unwrap();
    assert_eq!(plain.object_styles().text_box_wrap(), Wrap::Through);
    assert_eq!(set(&plain), set(&new));
}

#[test]
fn b300_the_text_of_an_object_style_is_kept() {
    use desk_model::{Frame, Object, ObjectStyleKind, Shape, Story, TextBox, VerticalAlignment};
    let mut document = Document::new_word_processing();
    let ids = document
        .transact("Styles", |edit| {
            let style = edit.document().styles().default_paragraph();
            let shape = |edit: &mut desk_model::Edit, attrs: CharAttrs, side| {
                let id = edit.new_id();
                let frame = Frame::from_pt(0.0, 0.0, 100.0, 100.0);
                let mut object = Object::new(id, Shape::Rectangle.into(), frame);
                edit.document().give_default_style(&mut object);
                let paragraph = Paragraph::from_runs(
                    edit.new_id(),
                    style,
                    ParaAttrs {
                        alignment: Some(side),
                        space_before: Some(Length::from_points(7)),
                        ..ParaAttrs::default()
                    },
                    [Run::with_attrs("Note", None, attrs)],
                )?;
                let mut text = TextBox::in_shape(std::sync::Arc::from([paragraph]));
                text.inset = Length::from_points(11);
                text.vertical = VerticalAlignment::Bottom;
                object.text = Some(text);
                edit.add_object(object)?;
                Ok::<_, desk_model::ModelError>(id)
            };
            let bold = CharAttrs {
                weight: Some(FontWeight::BOLD),
                color: Some(Rgba::rgb(200, 0, 0)),
                font_size: Some(Length::from_points(21)),
                ..CharAttrs::default()
            };
            let set = shape(edit, bold, Alignment::Right)?;
            let other = shape(edit, CharAttrs::default(), Alignment::Left)?;
            let object = edit.document().objects().get(set).unwrap().clone();
            let text = edit.document().object_text(&object);
            let style =
                edit.add_object_style(ObjectStyleKind::Shape, "Note", object.style, text)?;
            edit.apply_object_look(&[set, other], style)?;
            // The first of its samples.
            edit.move_object_style(style, 0)?;
            Ok([set, other])
        })
        .unwrap()
        .0;
    let bytes = write_odt(&document).unwrap();
    keep("filters-text-of-an-object-style.odt", &bytes);
    let read = read_odt(&bytes).unwrap();
    let style = |document: &Document| {
        let styles = document.object_styles();
        let style = styles.by_name(ObjectStyleKind::Shape, "Note").unwrap();
        style.text.as_deref().cloned().unwrap()
    };
    let (mut wanted, found) = (style(&document), style(&read));
    wanted.paragraph_style = Some(read.styles().default_paragraph());
    assert_eq!(found, wanted);
    let first = read.object_styles().of_kind(ObjectStyleKind::Shape).next();
    assert_eq!(first.map(|s| &*s.name), Some("Note"));
    // The one set as the style is as the style still, and the other keeps
    // its own text, with nothing of the style showing through.
    let objects: Vec<&Object> = read.objects().iter().collect();
    let same = |object| read.object_style_of(object).map(|(_, same)| same);
    assert_eq!(
        objects.iter().map(|o| same(o)).collect::<Vec<_>>(),
        [Some(true), Some(false)]
    );
    let text = |document: &Document, id| {
        let story = document.story_paragraphs(Story::TextBox(id));
        let run = story[0].runs().next().unwrap().attrs.clone();
        (story[0].attrs().clone(), run)
    };
    assert_eq!(text(&read, objects[1].id), text(&document, ids[1]));
}

#[test]
fn mod_04_the_styles_of_the_library_come_back_as_they_were() {
    let read = read_odt(&write_odt(&sample()).unwrap()).unwrap();
    let new = Document::new_word_processing();
    assert_eq!(read.object_styles(), new.object_styles());
    // A file of another program, without object styles, gets them too.
    let foreign = import(&foreign()).unwrap();
    assert_eq!(foreign.object_styles().iter().count(), 30);
}

#[test]
fn pxv_09_the_language_and_region_of_the_document_are_kept() {
    let mut document = Document::new_word_processing();
    document
        .transact("Language and Region", |edit| {
            edit.set_document_language(Language::new("en-BR"))
        })
        .unwrap();
    let bytes = write_odt(&document).unwrap();
    keep("filters-document-language.odt", &bytes);
    let read = read_odt(&bytes).unwrap();
    assert_eq!(read.language(), Language::new("en-BR"));
    // A document that follows the system still does.
    let plain = read_odt(&write_odt(&Document::new_word_processing()).unwrap()).unwrap();
    assert_eq!(plain.language(), Language::undetermined());
}

#[test]
fn pxv_06_drop_caps_of_styles_and_paragraphs_are_kept() {
    use desk_model::DropCap;
    let mut document = Document::new_word_processing();
    let body = document.styles().default_paragraph();
    let initial = document.new_id();
    let mut style = ParagraphStyle::new(initial, "Initial");
    style.parent = Some(body);
    style.paragraph.drop_cap = Some(Some(DropCap::default()));
    document.put_style(style).unwrap();
    let two = DropCap {
        lines: 2,
        characters: 3,
        distance: Length::from_points(4),
        raised: 1,
        follow_shape: false,
        outdent: 50,
        background: Some(desk_model::DropCapShape {
            fill: Rgba::rgb(200, 30, 40),
            border_width: Length::from_points(2),
            border_style: desk_model::BorderStyle::Dotted,
            border_color: Rgba::rgb(10, 20, 30),
            scale: 70,
            radius: 50,
        }),
    };
    let first = document.body().get(0).unwrap().id();
    for (index, (style, cap)) in [
        (initial, None),
        (initial, Some(None)),
        (body, Some(Some(two))),
        (body, None),
    ]
    .into_iter()
    .enumerate()
    {
        let attrs = ParaAttrs {
            drop_cap: cap,
            ..ParaAttrs::default()
        };
        let paragraph =
            Paragraph::from_runs(document.new_id(), style, attrs, vec![Run::new("Text")]).unwrap();
        document
            .apply(Op::InsertParagraph {
                index: index + 1,
                paragraph,
            })
            .unwrap();
    }
    document
        .apply(Op::RemoveParagraph { paragraph: first })
        .unwrap();
    let bytes = write_odt(&document).unwrap();
    keep("filters-drop-caps.odt", &bytes);
    let read = read_odt(&bytes).unwrap();
    let caps: Vec<Option<DropCap>> = read
        .body()
        .iter()
        .map(|p| {
            read.styles()
                .resolve_paragraph(p.style(), p.attrs())
                .drop_cap
        })
        .collect();
    assert_eq!(caps, [Some(DropCap::default()), None, Some(two), None]);
}

#[test]
fn b124_shapes_ac53_the_scale_of_a_picture_that_repeats_is_kept() {
    use desk_model::{Fill, ImageFill, Object, ObjectKind, Picture, Shape};
    let picture = Picture::from_png(pixel_png()).unwrap();
    let (width, height) = (f64::from(picture.width()), f64::from(picture.height()));
    let tiles = |percent| Fill::Image {
        picture: picture.clone(),
        mode: ImageFill::Tile(percent),
        tint: None,
    };
    let mut editor = desk_model::Editor::new(Document::new_word_processing());
    editor
        .edit("Fill", |edit| {
            for (y, percent) in [(72.0, 100), (172.0, 250), (272.0, 40)] {
                let mut shape = Object::new(
                    edit.new_id(),
                    ObjectKind::Shape(Shape::Rectangle),
                    desk_model::Frame::from_pt(72.0, y, 90.0, 60.0),
                );
                shape.style.fill = Some(tiles(percent));
                edit.add_object(shape)?;
            }
            edit.set_section_background(None, Some(tiles(300)))
        })
        .unwrap();
    let first = editor.document().body().get(0).unwrap().id();
    editor
        .edit("Letters", |edit| {
            edit.insert_text(desk_model::Position::new(first, 0), "Tiles")?;
            edit.set_character_attrs(
                desk_model::Position::new(first, 0),
                desk_model::Position::new(first, 5),
                &CharAttrs {
                    fill: Some(Some(tiles(60))),
                    ..CharAttrs::default()
                },
            )
        })
        .unwrap();
    let bytes = write_odt(editor.document()).unwrap();
    keep("filters-tile-scale.odt", &bytes);
    let read = read_odt(&bytes).unwrap();
    let scales: Vec<Option<Fill>> = read
        .objects()
        .iter()
        .map(|o| o.style.fill.clone())
        .collect();
    assert_eq!(
        scales,
        [Some(tiles(100)), Some(tiles(250)), Some(tiles(40))]
    );
    assert_eq!(read.section_background(None), Some(&tiles(300)));
    let paragraph = read.body().get(0).unwrap();
    let (style, attrs) = paragraph.format_at(1);
    let letters = read
        .styles()
        .resolve_character(paragraph.style(), style, &attrs);
    assert_eq!(letters.fill, Some(tiles(60)));
    // Other programs read the size of the object's picture as the standard
    // says it, and a picture at its own size says none.
    let content = part_of(&bytes, "content.xml");
    let sizes = content.matches("draw:fill-image-width=").count();
    assert_eq!(sizes, 2, "one for each scale but 100 %");
    for side in [
        format!("draw:fill-image-width=\"{}pt\"", width * 2.5),
        format!("draw:fill-image-height=\"{}pt\"", height * 2.5),
    ] {
        assert!(content.contains(&side), "{side}");
    }
}

#[test]
fn pxv_04_gradients_and_pictures_that_fill_text_are_kept() {
    use desk_model::{Fill, Gradient, GradientStop, ImageFill, Picture};
    let mut document = Document::new_word_processing();
    let red = Fill::Gradient {
        from: Rgba::rgb(220, 30, 30),
        to: Rgba::rgb(30, 30, 220),
        angle: 9000,
    };
    let mut style = CharacterStyle::new(document.new_id(), "Glow");
    style.character.fill = Some(Some(red.clone()));
    let glow = style.id;
    document.put_style(style).unwrap();
    let radial = Fill::Advanced(Gradient {
        stops: vec![
            GradientStop::new(0, Rgba::rgb(250, 200, 0)),
            GradientStop {
                blend: 300,
                ..GradientStop::new(400, Rgba::rgb(200, 0, 100))
            },
            GradientStop::new(1000, Rgba::rgb(0, 80, 40)),
        ],
        angle: 0,
        center: Some((500, 250)),
    });
    let image = Fill::Image {
        picture: Picture::from_png(pixel_png()).unwrap(),
        mode: ImageFill::Tile(100),
        tint: Some(Rgba {
            a: 128,
            ..Rgba::rgb(0, 0, 255)
        }),
    };
    let fill = |fill: Option<Fill>| CharAttrs {
        fill: Some(fill),
        ..CharAttrs::default()
    };
    let runs = vec![
        Run::with_attrs("Glowing ", Some(glow), CharAttrs::default()),
        Run::with_attrs("plain ", Some(glow), fill(None)),
        Run::with_attrs(
            "radial ",
            None,
            CharAttrs {
                fill_page: Some(true),
                ..fill(Some(radial.clone()))
            },
        ),
        Run::with_attrs("picture", None, fill(Some(image.clone()))),
    ];
    let body = document.styles().default_paragraph();
    let first = document.body().get(0).unwrap().id();
    let paragraph =
        Paragraph::from_runs(document.new_id(), body, ParaAttrs::default(), runs).unwrap();
    document
        .apply(Op::InsertParagraph {
            index: 1,
            paragraph,
        })
        .unwrap();
    document
        .apply(Op::RemoveParagraph { paragraph: first })
        .unwrap();
    let bytes = write_odt(&document).unwrap();
    keep("filters-text-fills.odt", &bytes);
    let read = read_odt(&bytes).unwrap();
    let paragraph = read.body().get(0).unwrap();
    let fills: Vec<Option<Fill>> = [1, 9, 15, 22]
        .into_iter()
        .map(|at| {
            let (style, attrs) = paragraph.format_at(at);
            read.styles()
                .resolve_character(paragraph.style(), style, &attrs)
                .fill
        })
        .collect();
    assert_eq!(fills, [Some(red), None, Some(radial), Some(image)]);
    // The radial one runs across the entire page (W052).
    let pages: Vec<bool> = [9, 15]
        .into_iter()
        .map(|at| {
            let (style, attrs) = paragraph.format_at(at);
            read.styles()
                .resolve_character(paragraph.style(), style, &attrs)
                .fill_page
        })
        .collect();
    assert_eq!(pages, [false, true]);
}

#[test]
fn pxv_14_table_styles_are_kept_as_table_templates() {
    let mut editor = desk_model::Editor::new(Document::new_word_processing());
    let id = editor
        .edit("Insert Table", |edit| {
            let mut table = desk_model::Table::new(3, 3);
            table.style.alternating = Some(desk_table::Rgba::rgb(0xee, 0xf4, 0xfa));
            table.style.font = "Noto Sans".into();
            table.style.font_size = 12_000;
            // Each part has lines of its own (T065, AC-19).
            for (line, width) in table.style.lines.each_mut().into_iter().zip(1..) {
                line.border.width = 1_000 * width;
            }
            table.style.lines.outline.border.style = desk_table::LineStyle::Dashed;
            // So have its letters (NEST-02, NEST-03).
            table.style.texts.header_column = desk_table::PartText {
                color: desk_table::Rgba::rgb(0x22, 0x55, 0x88),
                bold: true,
            };
            let id = edit.new_id();
            edit.add_object(desk_model::Object::new(
                id,
                desk_model::ObjectKind::Table(std::sync::Arc::new(table)),
                desk_model::Frame::from_pt(72.0, 72.0, 216.0, 60.0),
            ))?;
            Ok(id)
        })
        .unwrap();
    editor
        .edit("Create Table Style", |edit| {
            let style = edit.create_table_style(id, "Table Style {number}")?;
            edit.set_default_table_style(style.expect("the object is a table"))
        })
        .unwrap();
    let document = editor.document();
    assert_eq!(document.table_styles().len(), 13);
    let bytes = write_odt(document).unwrap();
    keep("pxv-table-styles.odt", &bytes);
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(&bytes)).unwrap();
    let mut text = String::new();
    std::io::Read::read_to_string(&mut archive.by_name("styles.xml").unwrap(), &mut text).unwrap();
    assert!(text.contains("<table:table-template table:name=\"Table Style 1\""));
    let read = read_odt(&bytes).unwrap();
    // The styles of the library keep their identifiers; the others get
    // new ones.
    let looks = |d: &Document| -> Vec<(String, desk_model::table::TableStyle)> {
        d.table_styles()
            .iter()
            .map(|s| (s.name.to_string(), s.look.clone()))
            .collect()
    };
    assert_eq!(looks(&read), looks(document));
    // The table still follows its style, which new tables take (NEST-04).
    let followed = |d: &Document| -> Vec<String> {
        let styles = d.table_styles();
        d.objects()
            .iter()
            .filter_map(|object| match &object.kind {
                desk_model::ObjectKind::Table(table) => styles.of_table(table),
                _ => None,
            })
            .chain(styles.default_set().and_then(|id| styles.get(id)))
            .map(|style| style.name.to_string())
            .collect()
    };
    assert_eq!(followed(&read), ["Table Style 1", "Table Style 1"]);
}

#[test]
fn pxv_15_pxv_16_a_table_keeps_its_title_and_its_lock() {
    let mut editor = desk_model::Editor::new(Document::new_word_processing());
    editor
        .edit("Insert Table", |edit| {
            let mut table = desk_model::Table::new(3, 3);
            table.name = "Vendas".into();
            table.options.show_name = true;
            table.options.name_centered = true;
            table.options.name_outline = true;
            table.options.freeze_rows = true;
            table.options.freeze_columns = true;
            table.options.return_moves = Some(true);
            table.options.last_cell_tab = Some(desk_model::table::LastCellTab::Wrap);
            table.options.autocomplete = false;
            let id = edit.new_id();
            let mut object = desk_model::Object::new(
                id,
                desk_model::ObjectKind::Table(std::sync::Arc::new(table)),
                desk_model::Frame::from_pt(72.0, 72.0, 216.0, 80.0),
            );
            object.locked = true;
            edit.add_object(object)?;
            Ok(id)
        })
        .unwrap();
    let bytes = write_odt(editor.document()).unwrap();
    keep("pxv-table-title-lock.odt", &bytes);
    let read = read_odt(&bytes).unwrap();
    let table = read
        .objects()
        .iter()
        .find_map(|o| match &o.kind {
            desk_model::ObjectKind::Table(t) => Some((o.locked, t.clone())),
            _ => None,
        })
        .expect("the table is read back");
    let (locked, table) = table;
    // The title shows centered, outlined, and the table stays locked,
    // as draw:protect of its frame says.
    assert!(locked);
    assert_eq!(table.name, "Vendas");
    assert!(table.options.show_name && table.options.name_centered && table.options.name_outline);
    // T055 (AC-17): so do the headers that stay in sight on a sheet.
    assert!(table.options.freeze_rows && table.options.freeze_columns);
    // T075 and T076 (T074 AC-11): what Return and Tab do, and whether
    // the values of the column are listed.
    let last = Some(desk_model::table::LastCellTab::Wrap);
    assert_eq!(table.options.return_moves, Some(true));
    assert_eq!(table.options.last_cell_tab, last);
    assert!(!table.options.autocomplete);
}

/// An ODT file with one of its streams changed by `edit`.
fn with_stream(bytes: &[u8], name: &str, edit: impl Fn(String) -> String) -> Vec<u8> {
    use std::io::{Read, Write};
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
    let mut out = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for i in 0..archive.len() {
        let mut file = archive.by_index(i).unwrap();
        let entry = file.name().unwrap().into_owned();
        let mut data = Vec::new();
        file.read_to_end(&mut data).unwrap();
        if entry == name {
            data = edit(String::from_utf8(data).unwrap()).into_bytes();
        }
        out.start_file(entry, zip::write::SimpleFileOptions::default())
            .unwrap();
        out.write_all(&data).unwrap();
    }
    out.finish().unwrap().into_inner()
}

#[test]
fn tab_a_table_whose_desk_json_disagrees_with_its_size_is_read_from_odf() {
    // The JSON of desk:table named a table of 2 × 2 with no cells: it was
    // taken as it was, and the first cell read panicked (review RV,
    // batch 1). The table is read from its ODF cells instead.
    let mut editor = desk_model::Editor::new(Document::new_word_processing());
    editor
        .edit("Insert Table", |edit| {
            let mut table = desk_model::Table::new(2, 2);
            table.cell_mut(0, 0).content = desk_table::Content::Text("Cell".into());
            let id = edit.new_id();
            edit.add_object(desk_model::Object::new(
                id,
                desk_model::ObjectKind::Table(std::sync::Arc::new(table)),
                desk_model::Frame::from_pt(72.0, 72.0, 216.0, 60.0),
            ))
        })
        .unwrap();
    let bytes = write_odt(editor.document()).unwrap();
    let broken = with_stream(&bytes, "content.xml", |xml| {
        assert!(xml.contains("&quot;cells&quot;:["));
        xml.replacen(
            "&quot;cells&quot;:[",
            "&quot;cells&quot;:[],&quot;old&quot;:[",
            1,
        )
    });
    let read = read_odt(&broken).unwrap();
    let table = read
        .objects()
        .iter()
        .find_map(|o| match &o.kind {
            desk_model::ObjectKind::Table(t) => Some(t.clone()),
            _ => None,
        })
        .unwrap();
    assert_eq!((table.rows(), table.cols()), (2, 2));
    assert_eq!(
        table.cell(0, 0).content,
        desk_table::Content::Text("Cell".into())
    );
}

#[test]
fn w096_the_three_fields_of_a_header_round_trip() {
    use desk_model::{Alignment, MarginField, MarginKind, MarginPages, MarginPlace};
    let mut document = Document::new_word_processing();
    let body = document.styles().default_paragraph();
    let footer = MarginPlace::new(MarginKind::Footer, MarginPages::Default);
    for (field, text, alignment) in [
        (MarginField::Left, "Desk", None),
        (MarginField::Centre, "Draft", Some(Alignment::Center)),
        (MarginField::Right, "Page", Some(Alignment::Right)),
    ] {
        let attrs = ParaAttrs {
            alignment,
            ..ParaAttrs::default()
        };
        let paragraph =
            Paragraph::from_runs(document.new_id(), body, attrs, vec![Run::new(text)]).unwrap();
        document
            .apply(Op::SetHeaderFooter {
                section: None,
                place: footer.with_field(field),
                paragraphs: vec![paragraph],
            })
            .unwrap();
    }
    let bytes = write_odt(&document).unwrap();
    let read = read_odt(&bytes).unwrap();
    for (field, text, alignment) in [
        (MarginField::Left, "Desk", None),
        (MarginField::Centre, "Draft", Some(Alignment::Center)),
        (MarginField::Right, "Page", Some(Alignment::Right)),
    ] {
        let paragraphs = read.headers_footers().get(footer.with_field(field));
        assert_eq!(paragraphs.len(), 1, "{field:?}");
        assert_eq!(paragraphs[0].text(), text);
        assert_eq!(paragraphs[0].attrs().alignment, alignment);
    }
    // Other programs see the paragraphs of the centre and right fields
    // after those of the left one, marked.
    keep("w096-header-fields.odt", &bytes);
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(&bytes)).unwrap();
    let mut styles = String::new();
    std::io::Read::read_to_string(&mut archive.by_name("styles.xml").unwrap(), &mut styles)
        .unwrap();
    assert!(styles.contains(r#"desk:header-field="center""#), "{styles}");
    assert!(styles.contains(r#"desk:header-field="right""#));
}

#[test]
fn w098_the_background_of_each_section_round_trips() {
    use desk_model::{
        Editor, Fill, MarginKind, MarginPages, MarginPlace, Position, Rgba, Section, Start,
    };
    let mut editor = Editor::new(Document::new_word_processing());
    let start = editor.document().start();
    let header = MarginPlace::new(MarginKind::Header, MarginPages::Default);
    let blue = Rgba::rgb(0x20, 0x40, 0xc0);
    let gradient = Fill::Gradient {
        from: Rgba::WHITE,
        to: Rgba::rgb(0xf0, 0xe0, 0x90),
        angle: 9000,
    };
    let second = editor
        .edit("Setup", |edit| {
            let at = edit.insert_text(start, "One")?;
            let at = edit.split_paragraph(at)?;
            edit.insert_text(at, "Two")?;
            let mut setup = *edit.document().page_setup();
            setup.headers = true;
            edit.set_page_setup(setup)?;
            let body = edit.document().styles().default_paragraph();
            let title = Paragraph::from_runs(
                edit.new_id(),
                body,
                ParaAttrs::default(),
                [Run::new("Head")],
            )?;
            edit.set_header_footer(header, vec![title])?;
            // The second section keeps the headers of the first, with a
            // background of its own.
            edit.set_paragraph_attrs(
                Position::new(at.paragraph, 0),
                Position::new(at.paragraph, 0),
                &ParaAttrs {
                    start: Some(Some(std::sync::Arc::new(Start::Section(
                        Section::default(),
                        desk_model::Layout::default(),
                    )))),
                    ..ParaAttrs::default()
                },
            )?;
            edit.set_section_background(None, Some(gradient.clone()))?;
            edit.set_section_background(Some(at.paragraph), Some(Fill::Color(blue)))?;
            Ok(at.paragraph)
        })
        .unwrap();
    let bytes = write_odt(editor.document()).unwrap();
    keep("w098-section-backgrounds.odt", &bytes);
    let read = read_odt(&bytes).unwrap();
    assert_eq!(read.section_background(None), Some(&gradient));
    let key = read.section_key(1);
    assert_eq!(read.body().get(1).map(|p| p.id()), key);
    assert_eq!(read.section_background(key), Some(&Fill::Color(blue)));
    // It still shows the headers of the section before.
    assert!(!read.section_at(1).1.own_margins);
    assert_eq!(read.headers_section(1), None);
    assert_eq!(read.headers_footers().get(header)[0].text(), "Head");
    let _ = second;
    // Other programs see a page layout of its own, with its color.
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(&bytes)).unwrap();
    let mut styles = String::new();
    std::io::Read::read_to_string(&mut archive.by_name("styles.xml").unwrap(), &mut styles)
        .unwrap();
    assert!(
        styles.contains(r##"draw:fill-color="#2040c0""##),
        "{styles}"
    );
    assert!(styles.contains(r#"desk:match-previous="true""#));
}

#[test]
fn w098_a_section_after_a_background_has_a_master_page_without_it() {
    use desk_model::{
        Anchor, Editor, FIELD_CHARACTER, Field, Fill, Frame, MarginKind, MarginPages, MarginPlace,
        Object, ObjectKind, Picture, Position, Section, Start,
    };
    let mut editor = Editor::new(Document::new_word_processing());
    let start = editor.document().start();
    let blue = Rgba::rgb(0x20, 0x40, 0xc0);
    let place = MarginPlace::new(MarginKind::Header, MarginPages::Default);
    editor
        .edit("Setup", |edit| {
            let at = edit.insert_text(start, "One")?;
            let at = edit.split_paragraph(at)?;
            let at = edit.insert_text(at, "Two")?;
            let second = at.paragraph;
            let at = edit.split_paragraph(at)?;
            edit.insert_text(at, "Three")?;
            let third = at.paragraph;
            let mut setup = *edit.document().page_setup();
            setup.headers = true;
            edit.set_page_setup(setup)?;
            // A picture in the line of the header.
            let logo = edit.new_id();
            let body = edit.document().styles().default_paragraph();
            let header = Paragraph::from_runs(
                edit.new_id(),
                body,
                ParaAttrs::default(),
                vec![
                    Run::new("Logo "),
                    Run::with_attrs(
                        &FIELD_CHARACTER.to_string(),
                        None,
                        CharAttrs {
                            field: Some(Some(Field::ObjectMark { object: logo })),
                            ..CharAttrs::default()
                        },
                    ),
                ],
            )?;
            edit.set_header_footer(place, vec![header])?;
            let mut picture = Object::new(
                logo,
                ObjectKind::Image(Picture::from_png(pixel_png()).unwrap()),
                Frame::from_pt(0.0, 0.0, 30.0, 20.0),
            );
            picture.anchor = Anchor::InText;
            edit.apply(Op::InsertObject {
                index: 0,
                object: picture,
            })?;
            for paragraph in [second, third] {
                edit.set_paragraph_attrs(
                    Position::new(paragraph, 0),
                    Position::new(paragraph, 0),
                    &ParaAttrs {
                        start: Some(Some(std::sync::Arc::new(Start::Section(
                            Section::default(),
                            desk_model::Layout::default(),
                        )))),
                        ..ParaAttrs::default()
                    },
                )?;
            }
            // Only the second section has a background.
            edit.set_section_background(Some(second), Some(Fill::Color(blue)))?;
            Ok(())
        })
        .unwrap();
    let out = export(editor.document());
    // The third section has a master page of its own, without the
    // background of the second, and both show the picture of the header.
    assert_eq!(out.masters.len(), 2);
    for (_, page) in &out.masters {
        assert!(page.match_previous);
        let objects: usize = page.paragraphs().map(|p| p.objects().count()).sum();
        assert_eq!(objects, 1);
    }
    assert!(out.masters[0].1.background.is_some());
    assert!(out.masters[1].1.background.is_none());
    let bytes = write_odt(editor.document()).unwrap();
    keep("w098-after-a-background.odt", &bytes);
    let read = read_odt(&bytes).unwrap();
    assert_eq!(read.section_background(None), None);
    assert_eq!(
        read.section_background(read.section_key(1)),
        Some(&Fill::Color(blue))
    );
    assert_eq!(read.section_background(read.section_key(2)), None);
    assert!(!read.section_at(2).1.own_margins);
    assert_eq!(
        read.headers_footers().get(place)[0].text(),
        format!("Logo {FIELD_CHARACTER}")
    );
    assert_eq!(read.objects().len(), 1);
}

#[test]
fn w098_the_first_section_has_the_background_of_the_master_page_it_names() {
    use desk_model::{Editor, Fill, Position, Section, Start};
    let mut editor = Editor::new(Document::new_word_processing());
    let start = editor.document().start();
    let blue = Rgba::rgb(0x20, 0x40, 0xc0);
    editor
        .edit("Setup", |edit| {
            let at = edit.insert_text(start, "One")?;
            let at = edit.split_paragraph(at)?;
            edit.insert_text(at, "Two")?;
            edit.set_paragraph_attrs(
                Position::new(at.paragraph, 0),
                Position::new(at.paragraph, 0),
                &ParaAttrs {
                    start: Some(Some(std::sync::Arc::new(Start::Section(
                        Section::default(),
                        desk_model::Layout::default(),
                    )))),
                    ..ParaAttrs::default()
                },
            )?;
            edit.set_section_background(Some(at.paragraph), Some(Fill::Color(blue)))?;
            Ok(())
        })
        .unwrap();
    // As other programs write it, the first paragraph names the master
    // page with the background, not "Standard".
    let mut out = export(editor.document());
    out.body[0].style = out.body[1].style.clone();
    let read = import(&out).unwrap();
    assert_eq!(read.section_background(None), Some(&Fill::Color(blue)));
}

#[test]
fn w094_the_format_of_page_numbers_and_hiding_the_first_headers_round_trip() {
    use desk_model::{Editor, NumberFormat, Position, Section, Start};
    let mut editor = Editor::new(Document::new_word_processing());
    let start = editor.document().start();
    editor
        .edit("Setup", |edit| {
            let at = edit.insert_text(start, "One")?;
            let at = edit.split_paragraph(at)?;
            edit.insert_text(at, "Two")?;
            let mut setup = *edit.document().page_setup();
            setup.section.number_format = NumberFormat::LowerRoman;
            edit.set_page_setup(setup)?;
            edit.set_paragraph_attrs(
                Position::new(at.paragraph, 0),
                Position::new(at.paragraph, 0),
                &ParaAttrs {
                    start: Some(Some(std::sync::Arc::new(Start::Section(
                        Section {
                            hide_first: true,
                            first_number: Some(1),
                            ..Section::default()
                        },
                        desk_model::Layout::default(),
                    )))),
                    ..ParaAttrs::default()
                },
            )?;
            Ok(())
        })
        .unwrap();
    let out = export(editor.document());
    // Other programs number the pages of each section as it does, from
    // the page layouts of their master pages.
    assert_eq!(out.master.num_format.as_deref(), Some("i"));
    assert_eq!(out.masters.len(), 1);
    assert_eq!(out.masters[0].1.num_format, None);
    let bytes = write_odt(editor.document()).unwrap();
    keep("w094-section-numbers.odt", &bytes);
    let read = read_odt(&bytes).unwrap();
    assert_eq!(
        read.page_setup().section.number_format,
        NumberFormat::LowerRoman
    );
    let (_, second) = read.section_at(1);
    assert!(second.hide_first);
    assert_eq!(second.number_format, NumberFormat::Decimal);
    assert_eq!(second.first_number, Some(1));
    // A section of another program takes the format of its page layout.
    let mut other = export(editor.document());
    other.masters[0].1.num_format = Some("I".to_owned());
    let read = import(&other).unwrap();
    assert_eq!(read.section_at(1).1.number_format, NumberFormat::UpperRoman);
}

#[test]
fn w094_w098_sections_go_on_in_the_master_page_before() {
    use desk_model::{Editor, Fill, NumberFormat, Position, Rgba, Section, Start};
    let mut editor = Editor::new(Document::new_word_processing());
    let start = editor.document().start();
    let blue = Fill::Color(Rgba::rgb(0x20, 0x40, 0xc0));
    editor
        .edit("Setup", |edit| {
            let mut at = edit.insert_text(start, "One")?;
            let mut ids = Vec::new();
            for text in ["Two", "Three"] {
                at = edit.split_paragraph(at)?;
                ids.push(at.paragraph);
                at = edit.insert_text(at, text)?;
            }
            for &id in &ids {
                edit.set_paragraph_attrs(
                    Position::new(id, 0),
                    Position::new(id, 0),
                    &ParaAttrs {
                        start: Some(Some(std::sync::Arc::new(Start::Section(
                            Section {
                                number_format: NumberFormat::UpperRoman,
                                ..Section::default()
                            },
                            desk_model::Layout::default(),
                        )))),
                        ..ParaAttrs::default()
                    },
                )?;
                edit.set_section_background(Some(id), Some(blue.clone()))?;
            }
            Ok(())
        })
        .unwrap();
    // The third section is as the second: one master page for both.
    let mut out = export(editor.document());
    assert_eq!(out.masters.len(), 1);
    let read = read_odt(&write_odt(editor.document()).unwrap()).unwrap();
    for index in [1, 2] {
        assert_eq!(
            read.section_background(read.section_key(index)),
            Some(&blue)
        );
        assert_eq!(
            read.section_at(index).1.number_format,
            NumberFormat::UpperRoman
        );
    }
    // Another program's section that restarts its numbers keeps the
    // format of its master page.
    for style in &mut out.section_styles {
        style.page_number_format = None;
    }
    let read = import(&out).unwrap();
    assert_eq!(read.section_at(2).1.number_format, NumberFormat::UpperRoman);
}

#[test]
fn est_20_captured_pages_round_trip_and_insert_again() {
    use desk_model::{Anchor, Editor, Frame, Object, Position, Section, Shape, Start};
    let mut editor = Editor::new(Document::new_word_processing());
    let start = editor.document().start();
    // On the second page of the section of its two, which is captured too
    // (B-257).
    let pages: desk_model::SectionPages = |document| match document.section_ranges().len() {
        2 => vec![0, 0, 1],
        _ => vec![0, 0, 1, 2, 2],
    };
    editor
        .edit("Setup", |edit| {
            let at = edit.insert_text(start, "Cover")?;
            let at = edit.split_paragraph(at)?;
            edit.insert_text(at, "Body")?;
            edit.set_paragraph_attrs(
                Position::new(at.paragraph, 0),
                Position::new(at.paragraph, 0),
                &ParaAttrs {
                    start: Some(Some(std::sync::Arc::new(Start::Section(
                        Section::default(),
                        desk_model::Layout::default(),
                    )))),
                    ..ParaAttrs::default()
                },
            )?;
            let id = edit.new_id();
            let frame = Frame::from_pt(72.0, 90.0, 100.0, 50.0);
            let mut shape = Object::new(id, Shape::Rectangle.into(), frame);
            shape.anchor = Anchor::Page(1);
            edit.add_object(shape)?;
            edit.know_pages(pages);
            edit.capture_pages("Cover page", &[0])
        })
        .unwrap();
    let bytes = write_odt(editor.document()).unwrap();
    keep("est-20-captured-pages.odt", &bytes);
    // The captured pages are a document of their own in the package.
    let archive = zip::ZipArchive::new(std::io::Cursor::new(&bytes)).unwrap();
    assert!(
        archive
            .file_names()
            .any(|n| n.is_ok_and(|n| n == "Desk/Captures/1.odt"))
    );
    let read = read_odt(&bytes).unwrap();
    let captures = read.captured_pages();
    assert_eq!(captures.len(), 1);
    assert_eq!(&*captures[0].name, "Cover page");
    // Inserted at the end, with the style of the document of that name.
    let mut editor = Editor::new(read);
    editor
        .edit("Insert", |edit| {
            edit.know_pages(pages);
            edit.insert_captured_pages("Cover page", 2).map(|_| ())
        })
        .unwrap();
    let document = editor.document();
    assert_eq!(document.section_ranges().len(), 3);
    let last = document.body().get(2).unwrap();
    assert_eq!(last.text(), "Cover");
    // Its shape is on the second page of the pages inserted.
    let shapes = document.objects().iter();
    let shapes: Vec<_> = shapes.map(|o| (o.anchor, o.frame)).collect();
    let frame = Frame::from_pt(72.0, 90.0, 100.0, 50.0);
    assert_eq!(shapes, [(Anchor::Page(1), frame), (Anchor::Page(4), frame)]);
    // The style of the document, not one that came along.
    assert_eq!(last.style(), document.body().get(0).unwrap().style());
    assert_eq!(
        document.styles().iter().count(),
        read_odt(&bytes).unwrap().styles().iter().count()
    );
}

#[test]
fn mod_10_w024_captured_pages_leave_their_document_and_stay_in_its_templates() {
    use desk_model::{Editor, Position, Section, Start};
    let mut editor = Editor::new(Document::new_word_processing());
    let start = editor.document().start();
    editor
        .edit("Setup", |edit| {
            let at = edit.insert_text(start, "Cover")?;
            let at = edit.split_paragraph(at)?;
            edit.insert_text(at, "Body")?;
            edit.set_paragraph_attrs(
                Position::new(at.paragraph, 0),
                Position::new(at.paragraph, 0),
                &ParaAttrs {
                    start: Some(Some(std::sync::Arc::new(Start::Section(
                        Section::default(),
                        desk_model::Layout::default(),
                    )))),
                    ..ParaAttrs::default()
                },
            )?;
            edit.capture_pages("Cover page", &[0])
        })
        .unwrap();
    // The pages captured are a copy: the document can change, or lose
    // them, and they stay as they were.
    editor
        .edit("Typing", |edit| {
            edit.insert_text(Position::new(start.paragraph, 0), "Old ")
                .map(drop)
        })
        .unwrap();
    // Saved as a template, and a new document made from it.
    let template = desk_filters::write_ott_with_thumbnail(editor.document(), None).unwrap();
    assert!(desk_filters::is_template(&template));
    let made = read_odt(&template).unwrap();
    assert_eq!(made.captured_pages().len(), 1);
    let mut editor = Editor::new(made);
    editor
        .edit("Insert", |edit| {
            edit.insert_captured_pages("Cover page", 2).map(drop)
        })
        .unwrap();
    let texts: Vec<String> = editor.document().body().iter().map(|p| p.text()).collect();
    assert_eq!(texts, ["Old Cover", "Body", "Cover"]);
}

#[test]
fn est_20_captured_pages_keep_their_headers_and_the_styles_they_lose() {
    use desk_model::{Editor, MarginKind, MarginPages, MarginPlace, Position, Section, Start};
    let mut editor = Editor::new(Document::new_word_processing());
    let start = editor.document().start();
    let place = MarginPlace::new(MarginKind::Header, MarginPages::Default);
    editor
        .edit("Setup", |edit| {
            let at = edit.insert_text(start, "One")?;
            let at = edit.split_paragraph(at)?;
            edit.insert_text(at, "Appendix text")?;
            let mut setup = *edit.document().page_setup();
            setup.headers = true;
            edit.set_page_setup(setup)?;
            edit.set_paragraph_attrs(
                Position::new(at.paragraph, 0),
                Position::new(at.paragraph, 0),
                &ParaAttrs {
                    start: Some(Some(std::sync::Arc::new(Start::Section(
                        Section {
                            own_margins: true,
                            ..Section::default()
                        },
                        desk_model::Layout::default(),
                    )))),
                    ..ParaAttrs::default()
                },
            )?;
            let body = edit.document().styles().default_paragraph();
            let head = Paragraph::from_runs(
                edit.new_id(),
                body,
                ParaAttrs::default(),
                [Run::new("Appendix")],
            )?;
            edit.set_section_header_footer(Some(at.paragraph), place, vec![head])?;
            edit.capture_pages("Appendix", &[1])
        })
        .unwrap();
    let bytes = write_odt(editor.document()).unwrap();
    let mut editor = Editor::new(read_odt(&bytes).unwrap());
    editor
        .edit("Insert", |edit| {
            edit.insert_captured_pages("Appendix", 2).map(drop)
        })
        .unwrap();
    let document = editor.document();
    let (index, section) = document.section_at(2);
    assert_eq!(index, Some(2));
    assert!(section.own_margins);
    assert_eq!(document.body().get(2).unwrap().text(), "Appendix text");
    let id = document.body().get(2).unwrap().id();
    assert_eq!(
        document.section_headers_footers(Some(id)).get(place)[0].text(),
        "Appendix"
    );
    // A style the captured pages use, deleted, gives way to the default.
    let mut editor = Editor::new(Document::new_word_processing());
    let start = editor.document().start();
    editor
        .edit("Style", |edit| {
            let body = edit.document().styles().default_paragraph();
            let id = edit.new_id();
            let mut title = ParagraphStyle::new(id, "Title");
            title.parent = Some(body);
            edit.apply(Op::PutStyle {
                style: title.into(),
            })?;
            edit.insert_text(start, "Cover")?;
            edit.set_paragraph_style(start, start, id)?;
            edit.capture_pages("Cover", &[0])?;
            edit.set_paragraph_style(start, start, body)?;
            edit.delete_style(id, None)
        })
        .unwrap();
    let body = editor.document().styles().default_paragraph();
    let captured = &editor.document().captured_pages()[0];
    assert!(captured.pages.first_paragraphs().all(|p| p.style() == body));
}

#[test]
fn w100_the_range_of_each_table_of_contents_is_kept() {
    use desk_model::{Editor, Position, TocLevel, TocScope, TocSettings};
    let mut editor = Editor::new(Document::new_word_processing());
    let start = editor.document().start();
    editor
        .edit("Setup", |edit| {
            let at = edit.insert_text(start, "One")?;
            let at = edit.split_paragraph(at)?;
            edit.insert_text(at, "Two")?;
            let heading = edit.new_paragraph_style("Heading", start, start, false)?;
            edit.set_paragraph_style(
                Position::new(at.paragraph, 0),
                Position::new(at.paragraph, 0),
                heading,
            )?;
            let mut settings = edit.document().text_settings().clone();
            settings.toc = TocSettings {
                levels: vec![TocLevel {
                    style: heading,
                    entry: edit.document().styles().default_paragraph(),
                    page_number: false,
                }],
                page_links: false,
            };
            edit.set_text_settings(settings)?;
            edit.insert_table_of_contents(1, TocScope::NextTable)?;
            edit.insert_table_of_contents(0, TocScope::Section)
        })
        .unwrap();
    let scopes = |document: &Document| -> Vec<TocScope> {
        document
            .body()
            .iter()
            .filter_map(|p| p.attrs().toc_entry.flatten().map(|e| e.scope))
            .collect()
    };
    // Each range in its own table, through `desk:toc-scope`.
    let before = scopes(editor.document());
    assert!(before.contains(&TocScope::Section) && before.contains(&TocScope::NextTable));
    let bytes = write_odt(editor.document()).unwrap();
    keep("filters-toc-range.odt", &bytes);
    let read = read_odt(&bytes).unwrap();
    assert_eq!(scopes(&read), before);

    // A table that Desk wrote before tables had a range lists up to the
    // next table, as it did; one of another app, the whole document.
    let mut text = odf::read_odt(&bytes).unwrap();
    for paragraph in &mut text.body {
        paragraph.toc_scope = None;
    }
    let old = read_odt(&odf::write_odt(&text).unwrap()).unwrap();
    assert!(scopes(&old).iter().all(|&s| s == TocScope::NextTable));
    text.meta.generator = Some("LibreOffice/25.8".into());
    let other = read_odt(&odf::write_odt(&text).unwrap()).unwrap();
    assert!(scopes(&other).iter().all(|&s| s == TocScope::Document));
}

#[test]
fn w101_the_styles_that_links_suggest_as_bookmarks_are_kept() {
    use desk_model::Editor;
    let mut editor = Editor::new(Document::new_word_processing());
    let start = editor.document().start();
    editor
        .edit("Setup", |edit| {
            edit.insert_text(start, "Part")?;
            let style = edit.new_paragraph_style("Part Title", start, start, false)?;
            edit.set_paragraph_style(start, start, style)?;
            let mut settings = edit.document().text_settings().clone();
            settings.bookmark_suggestions = Some(vec![style]);
            edit.set_text_settings(settings)
        })
        .unwrap();
    let bytes = write_odt(editor.document()).unwrap();
    let read = read_odt(&bytes).unwrap();
    let names: Vec<String> = read
        .bookmark_suggestion_styles()
        .iter()
        .map(|&id| read.styles().get(id).unwrap().name().to_owned())
        .collect();
    assert_eq!(names, ["Part Title"]);
    assert_eq!(read.suggested_bookmarks(), [(0, "Part".to_owned())]);

    // None chosen stays none, and a document that never chose suggests
    // those of a new one.
    editor
        .edit("None", |edit| {
            let mut settings = edit.document().text_settings().clone();
            settings.bookmark_suggestions = Some(Vec::new());
            edit.set_text_settings(settings)
        })
        .unwrap();
    let read = read_odt(&write_odt(editor.document()).unwrap()).unwrap();
    assert_eq!(read.text_settings().bookmark_suggestions, Some(Vec::new()));
    let fresh = read_odt(&write_odt(&Document::new_word_processing()).unwrap()).unwrap();
    assert_eq!(fresh.text_settings().bookmark_suggestions, None);
}

#[test]
fn w102_the_link_of_an_object_is_kept_in_a_draw_a() {
    use desk_model::{Anchor, Frame, Object, ObjectKind, Shape};
    let mut document = Document::new_word_processing();
    let ids = [document.new_id(), document.new_id()];
    for (i, id) in ids.into_iter().enumerate() {
        let mut shape = Object::new(
            id,
            ObjectKind::Shape(Shape::Rectangle),
            Frame::from_pt(72.0, 72.0 + 100.0 * i as f64, 50.0, 50.0),
        );
        shape.anchor = Anchor::Page(0);
        document
            .apply(Op::InsertObject {
                index: i,
                object: shape,
            })
            .unwrap();
    }
    let mut editor = desk_model::Editor::new(document);
    editor
        .edit("Link", |edit| {
            edit.set_object_links(&ids[..1], Some("tel:+55113456-7890".into()))
        })
        .unwrap();
    let bytes = write_odt(editor.document()).unwrap();
    keep("filters-object-link.odt", &bytes);
    let read = read_odt(&bytes).unwrap();
    let links: Vec<Option<&str>> = read.objects().iter().map(|o| o.link.as_deref()).collect();
    assert_eq!(links, [Some("tel:+55113456-7890"), None]);
    // Undo takes the link away.
    editor.undo().unwrap();
    assert!(editor.document().objects().iter().all(|o| o.link.is_none()));
}

#[test]
fn w095_page_templates_and_their_placeholders_are_kept_in_odt() {
    use desk_model::{Anchor, Frame, Object, ObjectKind, Placeholder, PlaceholderKind, Shape};
    let mut document = Document::new_page_layout();
    let mut title = Object::new(
        document.new_id(),
        ObjectKind::Shape(Shape::Rectangle),
        Frame::from_pt(72.0, 72.0, 200.0, 50.0),
    );
    title.anchor = Anchor::Page(0);
    // Typed over (INT-04), which the template does not take.
    title.placeholder = Some(Placeholder {
        kind: PlaceholderKind::Text,
        tag: Some("title".into()),
        filled: true,
    });
    let mut line = Object::new(
        document.new_id(),
        ObjectKind::Shape(Shape::Rectangle),
        Frame::from_pt(72.0, 140.0, 200.0, 2.0),
    );
    line.anchor = Anchor::Page(0);
    for (index, object) in [title, line].into_iter().enumerate() {
        document.apply(Op::InsertObject { index, object }).unwrap();
    }
    let mut editor = desk_model::Editor::new(document);
    editor
        .edit("Template", |edit| {
            edit.add_page_template_from_page(0, "Chapter")?;
            edit.add_page_from_template(0, "Chapter")?;
            edit.add_layout_page(1)
        })
        .unwrap();
    // With a background of its own (B-091), a gradient that goes with
    // the gradients of the document.
    let gradient = desk_model::Fill::Gradient {
        from: desk_model::Rgba::rgb(255, 0, 0),
        to: desk_model::Rgba::rgb(0, 0, 255),
        angle: 9000,
    };
    editor
        .edit("Background", |edit| {
            edit.set_page_template_background("Chapter", Some(gradient.clone()))
        })
        .unwrap();
    // And guides, which its pages show (OBJ-28).
    let guides = [true, false].map(|vertical| desk_model::FixedGuide {
        page: None,
        vertical,
        at: desk_model::Length::from_points(90),
    });
    let mut guided = editor.document().page_templates().templates[0].clone();
    guided.guides = guides.to_vec();
    editor
        .edit("Guides", |edit| edit.put_page_template(guided))
        .unwrap();
    let bytes = write_odt(editor.document()).unwrap();
    keep("filters-page-templates.odt", &bytes);
    let read = read_odt(&bytes).unwrap();
    let templates = read.page_templates();
    assert_eq!(templates.templates.len(), 1);
    let template = &templates.templates[0];
    assert_eq!(&*template.name, "Chapter");
    assert_eq!(template.background, Some(gradient));
    assert_eq!(template.guides, [guides[1], guides[0]]);
    assert_eq!(template.objects.len(), 2);
    assert!(template.objects.iter().all(|o| o.anchor == Anchor::Page(0)));
    assert_eq!(
        template.objects[0]
            .placeholder
            .as_ref()
            .map(|p| (p.kind, p.tag.as_deref(), p.filled)),
        Some((PlaceholderKind::Text, Some("title"), false))
    );
    let filled: Vec<bool> = read
        .objects()
        .iter()
        .filter(|o| o.anchor == Anchor::Page(0))
        .filter_map(|o| Some(o.placeholder.as_ref()?.filled))
        .collect();
    assert_eq!(filled, [true]);
    let pages: Vec<Option<&str>> = templates.pages.iter().map(|n| n.as_deref()).collect();
    assert_eq!(pages[..2], [None, Some("Chapter")]);
    // The objects of page 2 name those of the template that they copy.
    let copied: Vec<_> = read
        .objects()
        .iter()
        .filter(|o| o.anchor == Anchor::Page(1))
        .map(|o| o.template_object)
        .collect();
    let ids: Vec<_> = template.objects.iter().map(|o| Some(o.id)).collect();
    assert_eq!(copied, ids);
    // Page 1 keeps its own objects, which copy nothing.
    assert!(
        read.objects()
            .iter()
            .filter(|o| o.anchor == Anchor::Page(0))
            .all(|o| o.template_object.is_none())
    );
}

#[test]
fn w095_the_connectors_of_a_template_stay_joined_in_odt() {
    use desk_model::{Anchor, Connection, Frame, Object, ObjectKind, Shape};
    let mut document = Document::new_page_layout();
    let a = document.new_id();
    let b = document.new_id();
    let mut objects = Vec::new();
    for (id, y) in [(a, 72.0), (b, 272.0)] {
        let mut shape = Object::new(
            id,
            ObjectKind::Shape(Shape::Rectangle),
            Frame::from_pt(72.0, y, 50.0, 50.0),
        );
        shape.anchor = Anchor::Page(0);
        objects.push(shape);
    }
    let mut line = Object::new(
        document.new_id(),
        ObjectKind::Shape(Shape::Connection(Connection {
            start: Some(a),
            end: Some(b),
            from: (5_000, 10_000),
            to: (5_000, 0),
            ..Connection::default()
        })),
        Frame::from_pt(72.0, 122.0, 50.0, 150.0),
    );
    line.anchor = Anchor::Page(0);
    objects.push(line);
    for (index, object) in objects.into_iter().enumerate() {
        document.apply(Op::InsertObject { index, object }).unwrap();
    }
    let mut editor = desk_model::Editor::new(document);
    editor
        .edit("Template", |edit| {
            edit.add_page_template_from_page(0, "Joined")
        })
        .unwrap();
    let read = read_odt(&write_odt(editor.document()).unwrap()).unwrap();
    let template = read.page_templates().get("Joined").unwrap();
    let ids: Vec<_> = template.objects.iter().map(|o| o.id).collect();
    let joined = template.objects.iter().find_map(|o| match &o.kind {
        ObjectKind::Shape(Shape::Connection(c)) => Some((c.start, c.end)),
        _ => None,
    });
    assert_eq!(joined, Some((Some(ids[0]), Some(ids[1]))));
}

#[test]
fn w104_an_equation_is_mathml_in_an_object_with_its_latex() {
    use desk_model::{Anchor, Equation, Frame, Object, ObjectKind};
    let mut document = Document::new_page_layout();
    let mathml = r#"<math xmlns="http://www.w3.org/1998/Math/MathML"><msup><mi>x</mi><mn>2</mn></msup></math>"#;
    let mut written = Object::new(
        document.new_id(),
        ObjectKind::Equation(std::sync::Arc::new(Equation {
            mathml: mathml.into(),
            latex: Some("x^2".into()),
        })),
        Frame::from_pt(72.0, 72.0, 40.0, 20.0),
    );
    written.anchor = Anchor::Page(0);
    let mut plain = written.clone();
    plain.id = document.new_id();
    plain.kind = ObjectKind::Equation(std::sync::Arc::new(Equation::from_mathml(mathml)));
    for (index, object) in [written, plain].into_iter().enumerate() {
        document.apply(Op::InsertObject { index, object }).unwrap();
    }
    let bytes = write_odt(&document).unwrap();
    keep("filters-equations.odt", &bytes);
    let read = read_odt(&bytes).unwrap();
    let equations: Vec<Equation> = read
        .objects()
        .iter()
        .filter_map(|o| match &o.kind {
            ObjectKind::Equation(e) => Some((**e).clone()),
            _ => None,
        })
        .collect();
    assert_eq!(equations.len(), 2);
    assert_eq!(&*equations[0].mathml, mathml);
    assert_eq!(equations[0].latex.as_deref(), Some("x^2"));
    assert_eq!(equations[1].latex, None);
    // The package lists each as a formula, as LibreOffice Math reads it.
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(&bytes)).unwrap();
    let mut manifest = String::new();
    std::io::Read::read_to_string(
        &mut zip.by_name("META-INF/manifest.xml").unwrap(),
        &mut manifest,
    )
    .unwrap();
    assert_eq!(
        manifest
            .matches("application/vnd.oasis.opendocument.formula")
            .count(),
        2
    );
}

#[test]
fn b124_equations_ac6_the_style_of_an_equation_is_kept() {
    use desk_model::{Anchor, Editor, Equation, Frame, Object, ObjectKind, Stroke};
    let mathml = r##"<math xmlns="http://www.w3.org/1998/Math/MathML" mathcolor="#26a269"><mi>y</mi></math>"##;
    let mut editor = Editor::new(Document::new_word_processing());
    let id = editor
        .edit("Equation", |edit| {
            let mut object = Object::new(
                edit.new_id(),
                ObjectKind::Equation(std::sync::Arc::new(Equation::from_mathml(mathml))),
                Frame::from_pt(72.0, 72.0, 40.0, 20.0),
            );
            object.anchor = Anchor::Page(0);
            let black = desk_model::Rgba::BLACK;
            object.style.stroke = Some(Stroke::new(black, desk_model::Length::from_points(2)));
            object.style.shadow = Some(desk_model::ObjectShadow::default());
            object.style.opacity = 40;
            let id = object.id;
            edit.add_object(object)?;
            edit.show_caption(id, true, true)?;
            edit.show_caption(id, false, true)?;
            Ok(id)
        })
        .unwrap();
    let was = editor.document().objects().get(id).unwrap();
    let read = read_odt(&write_odt(editor.document()).unwrap()).unwrap();
    let object = read.objects().iter().next().unwrap();
    assert_eq!(object.kind, was.kind);
    assert_eq!(object.style, was.style);
    for title in [true, false] {
        assert!(object.shown_caption(title).is_some());
    }
}

#[test]
fn w104_an_equation_on_the_master_of_a_section_is_kept() {
    use desk_model::{Anchor, Equation, Frame, Object, ObjectKind};
    let mut document = Document::new_word_processing();
    let mathml = r#"<math xmlns="http://www.w3.org/1998/Math/MathML"><mi>y</mi></math>"#;
    let mut object = Object::new(
        document.new_id(),
        ObjectKind::Equation(std::sync::Arc::new(Equation::from_mathml(mathml))),
        Frame::from_pt(72.0, 72.0, 40.0, 20.0),
    );
    object.anchor = Anchor::Master(None, desk_model::MarginPages::Default);
    document
        .apply(Op::InsertObject { index: 0, object })
        .unwrap();
    let read = read_odt(&write_odt(&document).unwrap()).unwrap();
    let kept = read.objects().iter().any(|o| {
        o.anchor.is_master() && matches!(&o.kind, ObjectKind::Equation(e) if &*e.mathml == mathml)
    });
    assert!(kept);
}

/// The text of a part of an ODF package.
fn part_of(bytes: &[u8], name: &str) -> String {
    use std::io::Read;
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
    let mut text = String::new();
    zip.by_name(name)
        .unwrap()
        .read_to_string(&mut text)
        .unwrap();
    text
}

#[test]
fn b_044_artistic_lines_of_objects_and_drop_caps_are_kept() {
    use desk_model::{
        Anchor, Brush, DropCap, DropCapShape, Frame, Object, ObjectKind, Shape, Stroke,
    };
    let mut editor = desk_model::Editor::new(Document::new_word_processing());
    let start = editor.document().start();
    editor
        .edit("Lines", |edit| {
            edit.insert_text(start, "Text")?;
            for (i, brush) in Brush::ALL.into_iter().enumerate() {
                let mut shape = Object::new(
                    edit.new_id(),
                    ObjectKind::Shape(Shape::Rectangle),
                    Frame::from_pt(20.0 + 60.0 * i as f64, 100.0, 50.0, 40.0),
                );
                shape.anchor = Anchor::Page(1);
                shape.style.stroke = Some(Stroke {
                    style: BorderStyle::Artistic(brush),
                    ..Stroke::new(Rgba::rgb(0, 0, 120), Length::from_points(4))
                });
                edit.add_object(shape)?;
            }
            Ok(())
        })
        .unwrap();
    let mut document = editor.document().clone();
    let cap = DropCap {
        lines: 2,
        background: Some(DropCapShape {
            border_width: Length::from_points(2),
            border_style: BorderStyle::Artistic(Brush::ChiselPen),
            ..DropCapShape::default()
        }),
        ..DropCap::default()
    };
    let body = document.styles().default_paragraph();
    let attrs = ParaAttrs {
        drop_cap: Some(Some(cap)),
        ..ParaAttrs::default()
    };
    let paragraph =
        Paragraph::from_runs(document.new_id(), body, attrs, vec![Run::new("Initial")]).unwrap();
    document
        .apply(Op::InsertParagraph {
            index: 1,
            paragraph,
        })
        .unwrap();
    let bytes = write_odt(&document).unwrap();
    keep("filters-artistic-lines.odt", &bytes);
    let content = part_of(&bytes, "content.xml");
    // Other programs draw the lines solid.
    for name in [
        "chalk",
        "thick-brush",
        "chisel-pen",
        "dry-brush",
        "uneven-ink",
    ] {
        assert!(
            content.contains(&format!("desk:stroke-style=\"{name}\"")),
            "{name} in {content}"
        );
    }
    assert!(!content.contains("draw:stroke=\"dash\""));
    assert!(content.contains("desk:drop-cap-border-style=\"chisel-pen\""));
    let read = read_odt(&bytes).unwrap();
    let styles: Vec<BorderStyle> = read
        .objects()
        .iter()
        .filter_map(|o| o.style.stroke.map(|s| s.style))
        .collect();
    assert_eq!(styles, Brush::ALL.map(BorderStyle::Artistic));
    let read_cap = read
        .body()
        .get(1)
        .unwrap()
        .attrs()
        .drop_cap
        .flatten()
        .and_then(|c| c.background)
        .map(|b| b.border_style);
    assert_eq!(read_cap, Some(BorderStyle::Artistic(Brush::ChiselPen)));
    // A program that made the line of chalk dashed, keeping the name of
    // Desk, made it dashed.
    let dashed = content.replacen(
        "draw:stroke=\"solid\"",
        "draw:stroke=\"dash\"",
        content.matches("draw:stroke=\"solid\"").count(),
    );
    let read = read_odt(&with_part(&bytes, "content.xml", &dashed)).unwrap();
    assert!(
        read.objects()
            .iter()
            .filter_map(|o| o.style.stroke)
            .all(|s| s.style == BorderStyle::Dashed)
    );
    // An unknown name of a later Desk is a solid line.
    let unknown = content.replace(
        "desk:stroke-style=\"chalk\"",
        "desk:stroke-style=\"crayon\"",
    );
    let read = read_odt(&with_part(&bytes, "content.xml", &unknown)).unwrap();
    assert_eq!(
        read.objects()
            .iter()
            .filter_map(|o| o.style.stroke)
            .next()
            .map(|s| s.style),
        Some(BorderStyle::Solid)
    );
}

/// An ODF package with one of its parts replaced.
fn with_part(bytes: &[u8], name: &str, text: &str) -> Vec<u8> {
    use std::io::{Read, Write};
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
    let mut out = Vec::new();
    {
        let mut writer = zip::ZipWriter::new(std::io::Cursor::new(&mut out));
        let stored = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Stored);
        for i in 0..zip.len() {
            let mut file = zip.by_index(i).unwrap();
            let part = file.name().unwrap().to_string();
            let mut data = Vec::new();
            file.read_to_end(&mut data).unwrap();
            writer.start_file(part.as_str(), stored).unwrap();
            if part == name {
                writer.write_all(text.as_bytes()).unwrap();
            } else {
                writer.write_all(&data).unwrap();
            }
        }
        writer.finish().unwrap();
    }
    out
}

#[test]
fn w106_objects_in_the_texts_of_boxes_and_shapes_round_trip() {
    use desk_model::{Anchor, Editor, Frame, Object, ObjectKind, Position, Shape, Story};
    let mut editor = Editor::new(Document::new_word_processing());
    // A text box and an oval, each with a square in its text.
    let holders = editor
        .edit("Objects", |edit| {
            let style = edit.document().styles().default_paragraph();
            let mut holders = Vec::new();
            for (kind, size) in [
                (
                    ObjectKind::TextBox(desk_model::TextBox::new(
                        std::sync::Arc::from([Paragraph::new(edit.new_id(), style)]),
                        desk_model::Length::from_points(4),
                    )),
                    12.0,
                ),
                (ObjectKind::Shape(Shape::Ellipse), 16.0),
            ] {
                let mut holder = Object::new(
                    edit.new_id(),
                    kind,
                    Frame::from_pt(50.0, 60.0, 200.0, 120.0),
                );
                holder.anchor = Anchor::Page(0);
                let id = holder.id;
                edit.add_object(holder)?;
                let story = Story::TextBox(id);
                if matches!(
                    edit.document().objects().get(id).unwrap().kind,
                    ObjectKind::Shape(_)
                ) {
                    edit.format_whole_story(story, |_, _, _| Ok(()))?;
                }
                edit.edit_story(story, |edit| {
                    let start = edit.document().start();
                    let at = edit.insert_text(start, "In it")?;
                    let square = Object::new(
                        edit.new_id(),
                        ObjectKind::Shape(Shape::Rectangle),
                        Frame::from_pt(0.0, 0.0, size, size),
                    );
                    edit.insert_object_in_text(Position::new(at.paragraph, 2), square)?;
                    Ok(())
                })?;
                holders.push(id);
            }
            Ok(holders)
        })
        .unwrap();
    assert_eq!(editor.document().story_object_marks().len(), 2);
    let bytes = write_odt(editor.document()).unwrap();
    keep("w106-objects-in-boxes-and-shapes.odt", &bytes);
    let again = read_odt(&bytes).unwrap();
    let marks = again.story_object_marks();
    assert_eq!(marks.len(), 2, "{marks:?}");
    let mut found: Vec<(bool, f64, usize)> = marks
        .iter()
        .map(|(id, (story, at))| {
            let object = again.objects().get(*id).unwrap();
            assert_eq!(object.anchor, Anchor::InText);
            let Story::TextBox(holder) = story else {
                panic!("{story:?}");
            };
            let holder = again.objects().get(*holder).unwrap();
            (
                matches!(holder.kind, ObjectKind::TextBox(_)),
                object.frame.width.to_pt(),
                at.offset,
            )
        })
        .collect();
    found.sort_by(|a, b| a.1.total_cmp(&b.1));
    assert_eq!(found, [(true, 12.0, 2), (false, 16.0, 2)]);
    // Only the two holders float on the page.
    let floating = again
        .objects()
        .iter()
        .filter(|o| o.anchor != Anchor::InText)
        .count();
    assert_eq!(floating, holders.len());
}

#[test]
fn w106_a_loop_of_objects_in_texts_is_written_once_with_the_equations() {
    use desk_model::{
        Anchor, CharAttrs, Editor, Equation, FIELD_CHARACTER, Field, Frame, Object, ObjectKind,
        Shape, Story,
    };
    let mut editor = Editor::new(Document::new_word_processing());
    let start = editor.document().start();
    editor
        .edit("Objects", |edit| {
            let style = edit.document().styles().default_paragraph();
            // A text box in the body, and an equation after it.
            let boxed = Object::new(
                edit.new_id(),
                ObjectKind::TextBox(desk_model::TextBox::new(
                    std::sync::Arc::from([Paragraph::new(edit.new_id(), style)]),
                    desk_model::Length::from_points(4),
                )),
                Frame::from_pt(0.0, 0.0, 200.0, 80.0),
            );
            let id = boxed.id;
            let after = edit.insert_object_in_text(start, boxed)?;
            let equation = Object::new(
                edit.new_id(),
                ObjectKind::Equation(std::sync::Arc::new(Equation::from_mathml(
                    r#"<math xmlns="http://www.w3.org/1998/Math/MathML"><mi>x</mi></math>"#,
                ))),
                Frame::from_pt(0.0, 0.0, 10.0, 10.0),
            );
            edit.insert_object_in_text(after, equation)?;
            // In the box, a shape whose text holds the box.
            let mut shape = Object::new(
                edit.new_id(),
                ObjectKind::Shape(Shape::Rectangle),
                Frame::from_pt(0.0, 0.0, 30.0, 20.0),
            );
            let runs = [Run::with_attrs(
                &FIELD_CHARACTER.to_string(),
                None,
                CharAttrs {
                    field: Some(Some(Field::ObjectMark { object: id })),
                    ..CharAttrs::default()
                },
            )];
            let text = Paragraph::from_runs(edit.new_id(), style, ParaAttrs::default(), runs)?;
            shape.text = Some(desk_model::TextBox::in_shape(std::sync::Arc::from([text])));
            shape.anchor = Anchor::InText;
            let shape_id = shape.id;
            edit.add_object(shape)?;
            edit.edit_story(Story::TextBox(id), |edit| {
                let start = edit.document().start();
                edit.put_object_in_text(shape_id, start)
            })
        })
        .unwrap();
    let bytes = write_odt(editor.document()).unwrap();
    keep("w106-loop-of-objects.odt", &bytes);
    let again = read_odt(&bytes).unwrap();
    // The box, the shape in it, whose text leaves the box out, and the
    // equation, written once.
    assert_eq!(again.objects().len(), 3);
    let equations = again
        .objects()
        .iter()
        .filter(|o| matches!(o.kind, ObjectKind::Equation(_)))
        .count();
    assert_eq!(equations, 1);
}

#[test]
fn w122_titles_and_captions_round_trip_in_frames_around_their_objects() {
    use desk_model::{Anchor, Editor, Frame, Object, ObjectKind, Position, Shape, Story};
    let mut editor = Editor::new(Document::new_word_processing());
    // A rotated square on the page with a title above and a caption, and
    // a circle in the text with a title below it.
    let (square, circle) = editor
        .edit("Objects", |edit| {
            let mut square = Object::new(
                edit.new_id(),
                ObjectKind::Shape(Shape::Rectangle),
                Frame::from_pt(100.0, 150.0, 120.0, 80.0),
            );
            square.anchor = Anchor::Page(0);
            square.rotation = 1500;
            let square_id = square.id;
            edit.add_object(square)?;
            edit.show_caption(square_id, true, true)?;
            edit.show_caption(square_id, false, true)?;
            edit.edit_story(
                Story::Caption {
                    object: square_id,
                    title: false,
                },
                |edit| {
                    let start = edit.document().start();
                    let end = Position::new(start.paragraph, "Caption".len());
                    edit.delete(start, end)?;
                    edit.insert_text(start, "A square, turned")?;
                    Ok(())
                },
            )?;
            let start = edit.document().start();
            let circle = Object::new(
                edit.new_id(),
                ObjectKind::Shape(Shape::Ellipse),
                Frame::from_pt(0.0, 0.0, 30.0, 30.0),
            );
            let circle_id = circle.id;
            edit.insert_object_in_text(start, circle)?;
            edit.show_caption(circle_id, true, true)?;
            edit.set_title_below(circle_id, true)?;
            Ok((square_id, circle_id))
        })
        .unwrap();
    let bytes = write_odt(editor.document()).unwrap();
    keep("w122-titles-and-captions.odt", &bytes);
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(&bytes)).unwrap();
    let mut content = String::new();
    std::io::Read::read_to_string(&mut archive.by_name("content.xml").unwrap(), &mut content)
        .unwrap();
    assert!(
        content.contains(r#"desk:captions="title=1 object caption=1""#),
        "{content}"
    );
    assert!(
        content.contains(r#"desk:captions="object title=1""#),
        "{content}"
    );
    let again = read_odt(&bytes).unwrap();
    let shape = |kind: Shape| {
        again
            .objects()
            .iter()
            .find(|o| o.kind == ObjectKind::Shape(kind.clone()))
            .unwrap()
    };
    let shapes = [shape(Shape::Rectangle), shape(Shape::Ellipse)];
    assert_eq!(again.objects().len(), 2, "{:?}", again.objects());
    let before = editor.document();
    for (id, read) in [(square, shapes[0]), (circle, shapes[1])] {
        let was = before.objects().get(id).unwrap();
        assert_eq!(read.kind, was.kind);
        assert_eq!(read.anchor == Anchor::InText, was.anchor == Anchor::InText);
        assert_eq!(read.rotation, was.rotation);
        let (a, b) = (
            read.captions.as_deref().unwrap(),
            was.captions.as_deref().unwrap(),
        );
        assert_eq!(a.title_below, b.title_below);
        for title in [true, false] {
            let text = |c: &desk_model::Captions| {
                let c = c.get(title);
                (
                    c.shown,
                    c.paragraphs.iter().map(|p| p.text()).collect::<Vec<_>>(),
                )
            };
            if b.get(title).shown {
                assert_eq!(text(a), text(b));
            } else {
                assert!(!a.get(title).shown);
            }
        }
    }
    let frame = |o: &Object| {
        let f = o.frame;
        [f.x, f.y, f.width, f.height].map(|l| (l.to_pt() * 10.0).round())
    };
    assert_eq!(
        frame(shapes[0]),
        frame(before.objects().get(square).unwrap())
    );
    // The caption keeps the style of captions.
    let style = again
        .styles()
        .by_name(
            desk_model::StyleFamily::Paragraph,
            desk_model::CAPTION_STYLE,
        )
        .unwrap()
        .id();
    assert_eq!(
        shapes[0].shown_caption(false).unwrap().paragraphs[0].style(),
        style
    );
}

#[test]
fn w122_a_title_turned_off_keeps_its_place_below() {
    use desk_model::{Anchor, Editor, Frame, Object, ObjectKind, Shape};
    let mut editor = Editor::new(Document::new_word_processing());
    let id = editor
        .edit("Shape", |edit| {
            let mut shape = Object::new(
                edit.new_id(),
                ObjectKind::Shape(Shape::Rectangle),
                Frame::from_pt(100.0, 150.0, 120.0, 80.0),
            );
            shape.anchor = Anchor::Page(0);
            let id = shape.id;
            edit.add_object(shape)?;
            edit.show_caption(id, false, true)?;
            edit.set_title_below(id, true)?;
            Ok(id)
        })
        .unwrap();
    let bytes = write_odt(editor.document()).unwrap();
    let again = read_odt(&bytes).unwrap();
    let read = again.objects().iter().next().unwrap();
    let captions = read.captions.as_deref().unwrap();
    assert!(captions.title_below && !captions.title.shown && captions.caption.shown);
    let was = editor.document().objects().get(id).unwrap();
    assert_eq!(read.frame, was.frame);
}

#[test]
fn b_081_titles_and_captions_of_every_object_are_kept() {
    use desk_model::{
        Anchor, Edit, Editor, Frame, MarginPages, Object, ObjectKind, Position, Shape, Story,
        TextBox,
    };
    use std::sync::Arc;
    // A page layout document: a shape of a page template, a shape of the
    // master, a group with a captioned circle, a text box in the line,
    // and a shape whose caption is turned off, all with text.
    let mut editor = Editor::new(Document::new_page_layout());
    let caption = |edit: &mut Edit, id, text: &str| -> Result<(), desk_model::ModelError> {
        edit.show_caption(id, false, true)?;
        edit.edit_story(
            Story::Caption {
                object: id,
                title: false,
            },
            |edit| {
                let start = edit.document().start();
                let end = Position::new(start.paragraph, "Caption".len());
                edit.delete(start, end)?;
                edit.insert_text(start, text)?;
                Ok(())
            },
        )
    };
    editor
        .edit("Objects", |edit| {
            let shape = |edit: &mut Edit, shape: Shape, anchor: Anchor| {
                let mut object = Object::new(
                    edit.new_id(),
                    ObjectKind::Shape(shape),
                    Frame::from_pt(100.0, 150.0, 120.0, 80.0),
                );
                object.anchor = anchor;
                object
            };
            let templated = shape(edit, Shape::Rectangle, Anchor::Page(0));
            let templated_id = templated.id;
            edit.add_object(templated)?;
            caption(edit, templated_id, "Of the template")?;
            edit.add_page_template_from_page(0, "Captioned")?;
            edit.remove_object(templated_id)?;
            let master = shape(
                edit,
                Shape::Rectangle,
                Anchor::Master(None, MarginPages::Default),
            );
            let master_id = master.id;
            edit.add_object(master)?;
            caption(edit, master_id, "Of the master")?;
            let off = shape(edit, Shape::triangle(), Anchor::Page(0));
            let off_id = off.id;
            edit.add_object(off)?;
            caption(edit, off_id, "Turned off")?;
            edit.show_caption(off_id, false, false)?;
            // The group, made of a circle with its caption and a square.
            let mut circle = shape(edit, Shape::Ellipse, Anchor::Page(0));
            let circle_id = circle.id;
            edit.add_object(circle.clone())?;
            caption(edit, circle_id, "In the group")?;
            circle = edit.document().objects().get(circle_id).unwrap().clone();
            edit.remove_object(circle_id)?;
            let square = Object::new(
                edit.new_id(),
                ObjectKind::Shape(Shape::Rectangle),
                Frame::from_pt(300.0, 150.0, 40.0, 40.0),
            );
            let mut group = Object::new(
                edit.new_id(),
                ObjectKind::Group(Arc::from([circle, square])),
                Frame::from_pt(100.0, 150.0, 240.0, 80.0),
            );
            group.anchor = Anchor::Page(0);
            edit.add_object(group)?;
            // The text box in the line of a box on the page.
            let style = edit.document().styles().default_paragraph();
            let text = desk_model::Paragraph::new(edit.new_id(), style);
            let mut holder = Object::new(
                edit.new_id(),
                ObjectKind::TextBox(TextBox::new(Arc::from([text]), Length::from_points(4))),
                Frame::from_pt(100.0, 400.0, 200.0, 100.0),
            );
            holder.anchor = Anchor::Page(0);
            let holder_id = holder.id;
            edit.add_object(holder)?;
            let empty = desk_model::Paragraph::new(edit.new_id(), style);
            let inline = Object::new(
                edit.new_id(),
                ObjectKind::TextBox(TextBox::new(Arc::from([empty]), Length::from_points(4))),
                Frame::from_pt(0.0, 0.0, 60.0, 30.0),
            );
            let inline_id = inline.id;
            edit.edit_story(Story::TextBox(holder_id), |edit| {
                let start = edit.document().start();
                edit.insert_object_in_text(start, inline)
            })?;
            caption(edit, inline_id, "In the line")?;
            Ok(())
        })
        .unwrap();
    let bytes = write_odt(editor.document()).unwrap();
    keep("b-081-captions-everywhere.odt", &bytes);
    let again = read_odt(&bytes).unwrap();
    let text = |object: &Object| {
        let c = object.captions.as_deref().unwrap().get(false);
        (
            c.shown,
            c.paragraphs.iter().map(|p| p.text()).collect::<String>(),
        )
    };
    let captions: Vec<(bool, String)> = again
        .objects()
        .iter()
        .flat_map(|o| match &o.kind {
            ObjectKind::Group(members) => members.to_vec(),
            _ => vec![o.clone()],
        })
        .chain(
            again
                .page_templates()
                .templates
                .iter()
                .flat_map(|t| t.objects.iter().cloned()),
        )
        .filter(|o| o.captions.is_some())
        .map(|o| text(&o))
        .collect();
    for expected in [
        (true, "Of the template"),
        (true, "Of the master"),
        (false, "Turned off"),
        (true, "In the group"),
        (true, "In the line"),
    ] {
        assert!(
            captions.contains(&(expected.0, expected.1.to_owned())),
            "{expected:?} in {captions:?}"
        );
    }
}

/// A small SVG drawing: a blue square on a view box, 40 by 30 pixels.
const SVG: &[u8] = br#"<?xml version="1.0"?>
<svg xmlns="http://www.w3.org/2000/svg" width="40" height="30" viewBox="0 0 4 3">
  <rect width="4" height="3" fill="blue"/>
</svg>"#;

/// A HEIC photograph of 64 by 48 pixels, made for these tests.
fn heic() -> Vec<u8> {
    std::fs::read(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../corpus/fixtures/images/gradient-64x48.heic"
    ))
    .unwrap()
}

#[test]
fn w108_svg_and_heic_pictures_are_read_as_they_are() {
    use desk_model::PictureFormat;
    let svg = desk_filters::picture::picture_within(SVG, 256).unwrap();
    assert_eq!(svg.format(), PictureFormat::Svg);
    assert_eq!((svg.width(), svg.height()), (40, 30));
    // One that declares no size takes that of its view box.
    let boxed = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 12 8"/>"#;
    let boxed = desk_filters::picture::picture_within(&boxed[..], 256).unwrap();
    assert_eq!((boxed.width(), boxed.height()), (12, 8));
    let heic = desk_filters::picture::picture_within(heic(), 256).unwrap();
    assert_eq!(heic.format(), PictureFormat::Heic);
    assert_eq!((heic.width(), heic.height()), (64, 48));
    // A file that only looks like one is refused.
    assert!(desk_filters::picture::picture_within(&b"<svg"[..], 256).is_none());
    let mut broken = heic.data()[..40].to_vec();
    broken.resize(80, 0);
    assert!(desk_filters::picture::picture_within(broken, 256).is_none());
}

#[test]
fn w108_svg_and_heic_pictures_go_to_odt_with_a_png_for_other_programs() {
    use desk_model::{Frame, Object, ObjectKind, Picture, PictureFormat};
    let svg = desk_filters::picture::picture_within(SVG, 256).unwrap();
    let heic = desk_filters::picture::picture_within(heic(), 256).unwrap();
    let mut editor = desk_model::Editor::new(Document::new_word_processing());
    editor
        .edit("Pictures", |edit| {
            for (picture, x) in [(svg.clone(), 0.0), (heic.clone(), 100.0)] {
                let id = edit.new_id();
                edit.add_object(Object::new(
                    id,
                    ObjectKind::Image(picture),
                    Frame::from_pt(x, 0.0, 60.0, 40.0),
                ))?;
            }
            Ok(())
        })
        .unwrap();
    let bytes = write_odt(editor.document()).unwrap();
    keep("w108-svg-heic.odt", &bytes);
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(&bytes)).unwrap();
    let mut content = String::new();
    std::io::Read::read_to_string(&mut archive.by_name("content.xml").unwrap(), &mut content)
        .unwrap();
    // Each frame holds its picture, then a PNG that stands for it.
    for (first, second) in [
        ("Pictures/object1.svg", "Pictures/object2.png"),
        ("Pictures/object3.heic", "Pictures/object4.png"),
    ] {
        let at = content.find(first).unwrap();
        assert!(content[at..].find(second).is_some(), "{content}");
    }
    let mut manifest = String::new();
    std::io::Read::read_to_string(
        &mut archive.by_name("META-INF/manifest.xml").unwrap(),
        &mut manifest,
    )
    .unwrap();
    assert!(manifest.contains(
        r#"manifest:full-path="Pictures/object1.svg" manifest:media-type="image/svg+xml""#
    ));
    assert!(manifest.contains(
        r#"manifest:full-path="Pictures/object3.heic" manifest:media-type="image/heic""#
    ));
    let mut png = Vec::new();
    std::io::Read::read_to_end(
        &mut archive.by_name("Pictures/object4.png").unwrap(),
        &mut png,
    )
    .unwrap();
    let png = Picture::from_png(png).unwrap();
    assert_eq!((png.width(), png.height()), (64, 48));
    // Desk reads them back as they were.
    let read = read_odt(&bytes).unwrap();
    let pictures: Vec<Picture> = read
        .objects()
        .iter()
        .filter_map(|o| match &o.kind {
            ObjectKind::Image(p) => Some(p.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(pictures, [svg, heic]);
    assert_eq!(pictures[0].format(), PictureFormat::Svg);
}

#[test]
fn w108_the_second_picture_of_a_frame_stands_for_one_desk_cannot_read() {
    use desk_model::{Frame, Object, ObjectKind, PictureFormat};
    let svg = desk_filters::picture::picture_within(SVG, 256).unwrap();
    let mut editor = desk_model::Editor::new(Document::new_word_processing());
    editor
        .edit("Picture", |edit| {
            let id = edit.new_id();
            edit.add_object(Object::new(
                id,
                ObjectKind::Image(svg.clone()),
                Frame::from_pt(0.0, 0.0, 60.0, 40.0),
            ))
        })
        .unwrap();
    let bytes = write_odt(editor.document()).unwrap();
    // The SVG made into something no program reads.
    let bytes = with_stream(&bytes, "Pictures/object1.svg", |_| {
        "not a picture".to_owned()
    });
    let read = read_odt(&bytes).unwrap();
    let picture = read
        .objects()
        .iter()
        .find_map(|o| match &o.kind {
            ObjectKind::Image(p) => Some(p.clone()),
            _ => None,
        })
        .unwrap();
    assert_eq!(picture.format(), PictureFormat::Png);
    assert_eq!((picture.width(), picture.height()), (40, 30));
}

#[test]
fn w111_a_gallery_keeps_its_pictures_descriptions_and_captions() {
    use desk_model::{Frame, Object, ObjectKind, ParaAttrs, Paragraph, Picture, Run, Story};
    let png = Picture::from_png(pixel_png()).unwrap();
    let mut svg = desk_filters::picture::picture_within(SVG, 256).unwrap();
    svg.name = Some("square.svg".into());
    let mut editor = desk_model::Editor::new(Document::new_word_processing());
    let id = editor
        .edit("Gallery", |edit| {
            let id = edit.new_id();
            edit.add_object(Object::new(
                id,
                ObjectKind::Gallery(Default::default()),
                Frame::from_pt(0.0, 0.0, 160.0, 120.0),
            ))?;
            edit.add_gallery_images(id, vec![png.clone(), svg.clone()])?;
            edit.set_gallery_description(id, 1, "A blue square")?;
            edit.show_caption(id, false, true)?;
            edit.set_gallery_each_caption(id, true)?;
            Ok(id)
        })
        .unwrap();
    let story = Story::Caption {
        object: id,
        title: false,
    };
    let caption = |editor: &mut desk_model::Editor, text: &str| {
        editor
            .edit("Type", |edit| {
                let style = edit.document().styles().default_paragraph();
                let p = Paragraph::from_runs(
                    edit.new_id(),
                    style,
                    ParaAttrs::default(),
                    [Run::new(text)],
                )?;
                edit.set_story(story, vec![p])
            })
            .unwrap();
    };
    caption(&mut editor, "First");
    editor
        .edit("Next", |edit| edit.show_gallery_image(id, 1))
        .unwrap();
    caption(&mut editor, "Second");
    // The size and the place of the picture in the frame (B-124-images AC-31).
    let place = desk_model::ImagePlace {
        scale: 250,
        x: -1_234,
        y: 5_005,
    };
    editor
        .edit("Place", |edit| {
            let mut object = edit.document().objects().get(id).unwrap().clone();
            let mut gallery = object.gallery().unwrap().clone();
            let mut images = gallery.images.to_vec();
            images[1].place = place;
            gallery.images = images.into();
            object.kind = ObjectKind::Gallery(gallery.into());
            edit.replace_object(object)
        })
        .unwrap();
    let bytes = write_odt(editor.document()).unwrap();
    keep("w111-gallery.odt", &bytes);
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(&bytes)).unwrap();
    let mut content = String::new();
    std::io::Read::read_to_string(&mut archive.by_name("content.xml").unwrap(), &mut content)
        .unwrap();
    // Other programs see a PNG of the picture shown.
    let frame = content.find("<desk:gallery ").unwrap();
    let before = &content[..frame];
    let image = before.rfind("<draw:image ").unwrap();
    assert!(before[image..].contains(".png"), "{content}");
    assert!(content.contains(r#"desk:shown="1""#));
    let read = read_odt(&bytes).unwrap();
    let object = read.objects().iter().next().unwrap();
    let gallery = object.gallery().unwrap();
    assert_eq!(gallery.images.len(), 2);
    assert_eq!(gallery.shown, 1);
    assert!(gallery.each_caption);
    assert_eq!(gallery.images[0].picture, png);
    assert_eq!(gallery.images[1].picture, svg);
    assert_eq!(gallery.images[1].picture.name, svg.name);
    assert_eq!(gallery.images[0].picture.name, None);
    assert_eq!(gallery.images[1].description, "A blue square");
    assert_eq!(gallery.images[1].place, place);
    assert_eq!(gallery.images[0].place, desk_model::ImagePlace::default());
    assert_eq!(content.matches("desk:image-scale").count(), 1);
    // A size and a place that are not ones are the nearest that are.
    for (scale, of_scale, x, of_x) in [
        ("9e9%", 300, "-9e9%", -100_000),
        ("-9%", 0, "NaN%", 0),
        ("wide", 100, "", 0),
    ] {
        let odd = content
            .replace(
                r#"desk:image-scale="250%""#,
                &format!(r#"desk:image-scale="{scale}""#),
            )
            .replace(
                r#"desk:image-x="-12.34%""#,
                &format!(r#"desk:image-x="{x}""#),
            );
        assert_ne!(odd, content);
        let bytes = with_stream(&bytes, "content.xml", |_| odd.clone());
        let read = read_odt(&bytes).unwrap();
        let object = read.objects().iter().next().unwrap();
        let read = object.gallery().unwrap().images[1].place;
        assert_eq!((read.scale, read.x, read.y), (of_scale, of_x, 5_005));
    }
    assert_eq!(gallery.images[0].caption[0].text(), "First");
    let id = object.id;
    let story = Story::Caption {
        object: id,
        title: false,
    };
    assert_eq!(read.story_paragraphs(story)[0].text(), "Second");
    // Stepping back shows the caption of the first.
    let mut editor = desk_model::Editor::new(read);
    editor
        .edit("Back", |edit| edit.show_gallery_image(id, 0))
        .unwrap();
    assert_eq!(editor.document().story_paragraphs(story)[0].text(), "First");
}

#[test]
fn w111_the_picture_shown_stays_shown_when_one_before_it_cannot_be_read() {
    use desk_model::{Frame, Object, ObjectKind, Picture};
    let png = |w: u32| {
        let mut bytes = Vec::new();
        {
            let mut encoder = png::Encoder::new(&mut bytes, w, 1);
            encoder.set_color(png::ColorType::Rgba);
            let mut writer = encoder.write_header().unwrap();
            writer.write_image_data(&vec![10; w as usize * 4]).unwrap();
        }
        Picture::from_png(bytes).unwrap()
    };
    let mut editor = desk_model::Editor::new(Document::new_word_processing());
    editor
        .edit("Gallery", |edit| {
            let id = edit.new_id();
            edit.add_object(Object::new(
                id,
                ObjectKind::Gallery(Default::default()),
                Frame::from_pt(0.0, 0.0, 160.0, 120.0),
            ))?;
            edit.add_gallery_images(id, vec![png(1), png(2), png(3)])?;
            edit.show_gallery_image(id, 1)
        })
        .unwrap();
    let bytes = write_odt(editor.document()).unwrap();
    // The first picture of the gallery is one the package does not have.
    let bytes = with_stream(&bytes, "content.xml", |content| {
        content.replacen(
            "<desk:gallery-image xlink:href=\"",
            "<desk:gallery-image xlink:href=\"Pictures/missing.png\" desk:was=\"",
            1,
        )
    });
    let read = read_odt(&bytes).unwrap();
    let gallery = read
        .objects()
        .iter()
        .next()
        .unwrap()
        .gallery()
        .unwrap()
        .clone();
    assert_eq!(gallery.images.len(), 2);
    assert_eq!(gallery.shown_image().unwrap().picture.width(), 2);
}

#[test]
fn w113_a_shape_of_several_parts_is_kept_in_odt() {
    use desk_model::{Anchor, Combine, Frame, Object, ObjectKind, Shape};
    let mut editor = desk_model::Editor::new(Document::new_word_processing());
    editor
        .edit("Subtract", |edit| {
            let mut ids = Vec::new();
            for (x, side) in [(0.0, 100.0), (25.0, 50.0)] {
                let id = edit.new_id();
                let mut square = Object::new(
                    id,
                    ObjectKind::Shape(Shape::Rectangle),
                    Frame::from_pt(x, x, side, side),
                );
                square.anchor = Anchor::Page(0);
                edit.add_object(square)?;
                ids.push(id);
            }
            edit.combine_shapes(&ids, Combine::Subtract)
        })
        .unwrap()
        .unwrap();
    let bytes = write_odt(editor.document()).unwrap();
    keep("w113-compound.odt", &bytes);
    let read = read_odt(&bytes).unwrap();
    let object = read.objects().iter().next().unwrap();
    let was = editor.document().objects().iter().next().unwrap();
    assert_eq!(object.kind, was.kind);
    assert!(matches!(&object.kind, ObjectKind::Shape(Shape::Compound(parts)) if parts.len() == 2));
    assert_eq!(object.frame, was.frame);
}

/// A drawing of three lines and a fill, at a place on its page.
fn drawn() -> (desk_model::Editor, desk_model::NodeId) {
    use desk_model::{
        Anchor, Drawing, DrawingTool, Frame, Length, NewStroke, Object, ObjectKind, Rgba,
        drawing_frame,
    };
    let line = |tool, color, points: &[(f64, f64)]| NewStroke {
        tool,
        color,
        width: Length::from_points(3),
        points: points.to_vec(),
    };
    let square = [
        (100.0, 100.0),
        (200.0, 100.0),
        (200.0, 200.0),
        (100.0, 200.0),
        (100.0, 101.0),
    ];
    let strokes = [
        line(DrawingTool::Pen, Rgba::BLACK, &square),
        line(
            DrawingTool::Pencil,
            Rgba::rgb(0, 0, 0xff),
            &[(120.0, 220.0), (180.0, 240.0)],
        ),
        line(
            DrawingTool::Crayon,
            Rgba::rgb(0, 0x80, 0),
            &[(150.0, 150.0)],
        ),
    ];
    let mut editor = desk_model::Editor::new(Document::new_word_processing());
    let id = editor
        .edit("Draw", |edit| {
            let ((x, y, w, h), built) = drawing_frame(&strokes).unwrap();
            let mut object = Object::new(
                edit.new_id(),
                ObjectKind::Drawing(std::sync::Arc::new(Drawing {
                    strokes: built.into(),
                    animation: None,
                })),
                Frame::from_pt(x, y, w, h),
            );
            object.anchor = Anchor::Page(0);
            let id = object.id;
            edit.add_object(object)?;
            edit.fill_drawing_at(id, (50.0, 50.0), Rgba::rgb(0xff, 0, 0))?;
            edit.set_drawing_animation(
                id,
                Some(desk_model::DrawingAnimation {
                    duration: 2_500,
                    repeat: true,
                }),
            )?;
            Ok(id)
        })
        .unwrap();
    (editor, id)
}

#[test]
fn w117_a_drawing_keeps_its_lines_fills_and_animation() {
    use desk_model::DrawingTool;
    let (editor, id) = drawn();
    let written = editor.document().objects().get(id).cloned().unwrap();
    let bytes = write_odt(editor.document()).unwrap();
    keep("w117-drawing.odt", &bytes);
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(&bytes)).unwrap();
    let mut content = String::new();
    std::io::Read::read_to_string(&mut archive.by_name("content.xml").unwrap(), &mut content)
        .unwrap();
    // Other programs see a group of paths.
    assert!(
        content.contains(r#"desk:drawing="fill pen pencil crayon""#),
        "{content}"
    );
    assert!(content.contains(r#"desk:animation-duration="2.5""#));
    assert!(content.contains(r#"desk:animation-repeat="true""#));
    let read = read_odt(&bytes).unwrap();
    let object = read.objects().iter().next().unwrap();
    let drawing = object.drawing().unwrap();
    let tools: Vec<DrawingTool> = drawing.strokes.iter().map(|s| s.tool).collect();
    assert_eq!(
        tools,
        [
            DrawingTool::Fill,
            DrawingTool::Pen,
            DrawingTool::Pencil,
            DrawingTool::Crayon
        ]
    );
    let near = |a: f64, b: f64| (a - b).abs() < 0.05;
    let (f, g) = (object.frame, written.frame);
    assert!(near(f.x.to_pt(), g.x.to_pt()) && near(f.y.to_pt(), g.y.to_pt()));
    assert!(near(f.width.to_pt(), g.width.to_pt()) && near(f.height.to_pt(), g.height.to_pt()));
    let before = written.drawing().unwrap();
    for (a, b) in drawing.strokes.iter().zip(before.strokes.iter()) {
        assert_eq!(a.color, b.color);
        assert_eq!(a.width, b.width);
        assert_eq!(a.points.len().max(2), b.points.len().max(2));
        let (w, h) = (f.width.to_pt(), f.height.to_pt());
        for (p, q) in a.points_in(w, h).iter().zip(b.points_in(w, h)) {
            assert!(near(p.0, q.0) && near(p.1, q.1), "{p:?} {q:?}");
        }
    }
    assert_eq!(drawing.animation, before.animation);
}

#[test]
fn w117_a_turned_flipped_drawing_shows_where_it_was() {
    let (mut editor, id) = drawn();
    editor
        .edit("Turn", |edit| {
            let mut o = edit.document().objects().get(id).cloned().unwrap();
            o.rotation = 9_000;
            o.flip_horizontal = true;
            edit.replace_object(o)
        })
        .unwrap();
    let bytes = write_odt(editor.document()).unwrap();
    let read = read_odt(&bytes).unwrap();
    let object = read.objects().iter().next().unwrap();
    // The drawing comes back turned, and its flip is in its points.
    assert_eq!(object.rotation, 9_000);
    assert!(!object.flip_horizontal);
    let written = editor.document().objects().get(id).unwrap();
    let center = |o: &desk_model::Object| {
        let f = o.frame;
        (
            f.x.to_pt() + f.width.to_pt() / 2.0,
            f.y.to_pt() + f.height.to_pt() / 2.0,
        )
    };
    let (a, b) = (center(object), center(written));
    assert!(
        (a.0 - b.0).abs() < 0.1 && (a.1 - b.1).abs() < 0.1,
        "{a:?} {b:?}"
    );
    // Each line is where it was on the page.
    let on_page = |o: &desk_model::Object, index: usize| -> Vec<(f64, f64)> {
        let f = o.frame;
        let (w, h) = (f.width.to_pt(), f.height.to_pt());
        let (sin, cos) = (f64::from(o.rotation) / 100.0).to_radians().sin_cos();
        o.drawing().unwrap().strokes[index]
            .points_in(w, h)
            .into_iter()
            .map(|(x, y)| {
                let (mut dx, mut dy) = (x - w / 2.0, y - h / 2.0);
                if o.flip_horizontal {
                    dx = -dx;
                }
                if o.flip_vertical {
                    dy = -dy;
                }
                (
                    f.x.to_pt() + w / 2.0 + dx * cos + dy * sin,
                    f.y.to_pt() + h / 2.0 - dx * sin + dy * cos,
                )
            })
            .collect()
    };
    for index in 0..4 {
        for (p, q) in on_page(object, index).iter().zip(on_page(written, index)) {
            assert!(
                (p.0 - q.0).abs() < 0.1 && (p.1 - q.1).abs() < 0.1,
                "{p:?} {q:?}"
            );
        }
    }
    // It keeps its size, turned as it was.
    assert!(
        (object.frame.width.to_pt() - written.frame.width.to_pt()).abs() < 0.1
            && (object.frame.height.to_pt() - written.frame.height.to_pt()).abs() < 0.1,
        "{:?} {:?}",
        object.frame,
        written.frame
    );
}

#[test]
fn w117_a_group_changed_by_another_program_stays_a_group() {
    let (editor, _) = drawn();
    let bytes = write_odt(editor.document()).unwrap();
    // One tool too few for the paths of the group.
    let bytes = with_stream(&bytes, "content.xml", |content| {
        content.replace(
            r#"desk:drawing="fill pen pencil crayon""#,
            r#"desk:drawing="fill pen pencil""#,
        )
    });
    let read = read_odt(&bytes).unwrap();
    let object = read.objects().iter().next().unwrap();
    assert!(matches!(object.kind, desk_model::ObjectKind::Group(_)));
}

#[test]
fn w106_objects_in_the_cells_of_a_table_round_trip() {
    use desk_model::{Anchor, Editor, Frame, Object, ObjectKind, Shape};
    let mut editor = Editor::new(Document::new_word_processing());
    let (table, squares) = editor
        .edit("Table", |edit| {
            let mut cells = desk_model::Table::new(2, 2);
            cells.set_content(0, 1, desk_table::Content::Text("Texto".into()));
            let mut table = Object::new(
                edit.new_id(),
                ObjectKind::Table(std::sync::Arc::new(cells)),
                Frame::from_pt(50.0, 60.0, 200.0, 120.0),
            );
            table.anchor = Anchor::Page(0);
            let table_id = table.id;
            edit.add_object(table)?;
            let mut squares = Vec::new();
            for (shape, size) in [(Shape::Rectangle, 30.0), (Shape::Ellipse, 20.0)] {
                let mut square = Object::new(
                    edit.new_id(),
                    ObjectKind::Shape(shape),
                    Frame::from_pt(0.0, 0.0, size, size),
                );
                square.anchor = Anchor::Page(0);
                let id = square.id;
                edit.add_object(square)?;
                edit.put_object_in_cell(id, table_id, (0, 1))?;
                squares.push(id);
            }
            Ok((table_id, squares))
        })
        .unwrap();
    assert_eq!(editor.document().cell_object_marks().len(), squares.len());
    let bytes = write_odt(editor.document()).unwrap();
    keep("w106-objects-in-cells.odt", &bytes);
    let content = part_of(&bytes, "content.xml");
    // Other programs see the objects as characters in the cell.
    let cell = content
        .split("<table:table-cell")
        .find(|c| c.contains(">Texto<"))
        .unwrap();
    assert_eq!(
        cell.matches("text:anchor-type=\"as-char\"").count(),
        2,
        "{cell}"
    );
    let again = read_odt(&bytes).unwrap();
    let marks = again.cell_object_marks();
    assert_eq!(marks.len(), 2, "{marks:?}");
    let holder = again
        .objects()
        .iter()
        .find(|o| matches!(o.kind, ObjectKind::Table(_)))
        .unwrap();
    let ObjectKind::Table(cells) = &holder.kind else {
        unreachable!()
    };
    // In their order, after the text, which keeps no line for them.
    let widths: Vec<f64> = cells
        .cell(0, 1)
        .objects
        .iter()
        .map(|&id| {
            let object = again
                .objects()
                .get(desk_model::NodeId::from_nonzero(id))
                .unwrap();
            assert_eq!(object.anchor, Anchor::InText);
            object.frame.width.to_pt()
        })
        .collect();
    assert_eq!(widths, [30.0, 20.0]);
    assert_eq!(
        cells.cell(0, 1).content,
        desk_table::Content::Text("Texto".into())
    );
    let floating = again
        .objects()
        .iter()
        .filter(|o| o.anchor != Anchor::InText)
        .count();
    assert_eq!(floating, 1);
    assert!(editor.document().objects().get(table).is_some());

    // From another program, without the table of Desk.
    let start = content.find(" desk:table=\"").unwrap();
    let open = start + " desk:table=\"".len();
    let end = open + content[open..].find('"').unwrap() + 1;
    let foreign = format!("{}{}", &content[..start], &content[end..]);
    let other = read_odt(&with_part(&bytes, "content.xml", &foreign)).unwrap();
    let marks = other.cell_object_marks();
    assert_eq!(marks.len(), 2, "{marks:?}");
    let ObjectKind::Table(cells) = &other
        .objects()
        .iter()
        .find(|o| matches!(o.kind, ObjectKind::Table(_)))
        .unwrap()
        .kind
    else {
        unreachable!()
    };
    assert_eq!(
        cells.cell(0, 1).content,
        desk_table::Content::Text("Texto".into())
    );
}

#[test]
fn w106_objects_in_the_cells_of_a_table_of_the_master_stay_in_them() {
    use desk_model::{Anchor, Editor, Frame, Object, ObjectKind, Shape};
    let mut editor = Editor::new(Document::new_word_processing());
    editor
        .edit("Table", |edit| {
            let mut table = Object::new(
                edit.new_id(),
                ObjectKind::Table(std::sync::Arc::new(desk_model::Table::new(2, 2))),
                Frame::from_pt(72.0, 700.0, 144.0, 40.0),
            );
            table.anchor = Anchor::Master(None, desk_model::MarginPages::Default);
            let table_id = table.id;
            edit.add_object(table)?;
            let mut square = Object::new(
                edit.new_id(),
                ObjectKind::Shape(Shape::Rectangle),
                Frame::from_pt(0.0, 0.0, 20.0, 20.0),
            );
            square.anchor = Anchor::Page(0);
            let id = square.id;
            edit.add_object(square)?;
            edit.put_object_in_cell(id, table_id, (1, 1))
        })
        .unwrap();
    assert_eq!(editor.document().cell_object_marks().len(), 1);
    let again = read_odt(&write_odt(editor.document()).unwrap()).unwrap();
    let marks = again.cell_object_marks();
    assert_eq!(marks.len(), 1, "{marks:?}");
    for id in marks.keys() {
        assert_eq!(again.objects().get(*id).unwrap().anchor, Anchor::InText);
    }
    let (_, (table, _)) = marks.iter().next().unwrap();
    assert!(again.objects().get(*table).unwrap().anchor.is_master());
}

#[test]
fn doc_17_a_locked_document_stays_locked_in_its_file() {
    let mut document = desk_model::Document::new_word_processing();
    document.set_locked(true);
    let bytes = desk_filters::write_odt(&document).unwrap();
    // As LibreOffice keeps it, which then opens the file read-only.
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(bytes.as_slice())).unwrap();
    let mut settings = String::new();
    std::io::Read::read_to_string(&mut archive.by_name("settings.xml").unwrap(), &mut settings)
        .unwrap();
    assert!(
        settings.contains("ooo:configuration-settings"),
        "{settings}"
    );
    assert!(
        settings.contains("config:name=\"LoadReadonly\""),
        "{settings}"
    );
    // With the options of layout that LibreOffice would otherwise take
    // from its old versions, as tabs measured from the margin.
    assert!(
        settings.contains(
            "<config:config-item config:name=\"TabsRelativeToIndent\" config:type=\"boolean\">true<"
        ),
        "{settings}"
    );
    assert!(desk_filters::read_odt(&bytes).unwrap().is_locked());
    document.set_locked(false);
    let bytes = desk_filters::write_odt(&document).unwrap();
    assert!(!desk_filters::read_odt(&bytes).unwrap().is_locked());
}

/// S-005: a picture that many frames of a file show is read once and
/// shared by them: a file of 66 KB made each of 2,000 frames copy a
/// picture of 64 MB.
#[test]
fn s005_frames_that_show_one_picture_share_it() {
    use std::io::Write;
    let frame = r#"<draw:frame text:anchor-type="paragraph" svg:x="1cm" svg:y="1cm" svg:width="1cm" svg:height="1cm"><draw:image xlink:href="Pictures/a.png"/></draw:frame>"#;
    let content = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?><office:document-content xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" xmlns:draw="urn:oasis:names:tc:opendocument:xmlns:drawing:1.0" xmlns:xlink="http://www.w3.org/1999/xlink" xmlns:svg="urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0" office:version="1.3"><office:body><office:text><text:p>{}</text:p></office:text></office:body></office:document-content>"#,
        frame.repeat(50)
    );
    let mut bytes = Vec::new();
    {
        let mut zip = zip::ZipWriter::new(std::io::Cursor::new(&mut bytes));
        let stored = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Stored);
        zip.start_file("mimetype", stored).unwrap();
        zip.write_all(b"application/vnd.oasis.opendocument.text")
            .unwrap();
        zip.start_file("content.xml", stored).unwrap();
        zip.write_all(content.as_bytes()).unwrap();
        zip.start_file("Pictures/a.png", stored).unwrap();
        zip.write_all(&pixel_png()).unwrap();
        zip.finish().unwrap();
    }
    let document = read_odt(&bytes).unwrap();
    let shown: Vec<*const u8> = document
        .objects()
        .iter()
        .filter_map(|o| match &o.kind {
            desk_model::ObjectKind::Image(picture) => Some(picture.data().as_ptr()),
            _ => None,
        })
        .collect();
    assert_eq!(shown.len(), 50);
    assert!(shown.iter().all(|p| *p == shown[0]));
}

#[test]
fn s193_the_names_of_objects_are_the_same_each_time_a_file_is_saved() {
    // Two linked text boxes, and two shapes that a line joins: the names
    // they are joined by do not follow the identifiers, which change when
    // a file opens. The rule of the fuzzing of the readers.
    let content = r#"<office:document-content xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" xmlns:draw="urn:oasis:names:tc:opendocument:xmlns:drawing:1.0" xmlns:svg="urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0"><office:body><office:text><draw:frame draw:name="one" text:anchor-type="page" text:anchor-page-number="1" draw:z-index="0" svg:x="36pt" svg:y="18pt" svg:width="90pt" svg:height="80pt"><draw:text-box draw:chain-next-name="two"><text:p>Text</text:p></draw:text-box></draw:frame><draw:frame draw:name="two" text:anchor-type="page" text:anchor-page-number="1" draw:z-index="1" svg:x="136pt" svg:y="18pt" svg:width="90pt" svg:height="80pt"><draw:text-box/></draw:frame><draw:rect xml:id="a" text:anchor-type="page" text:anchor-page-number="1" draw:z-index="2" svg:x="36pt" svg:y="200pt" svg:width="90pt" svg:height="80pt"/><draw:rect xml:id="b" text:anchor-type="page" text:anchor-page-number="1" draw:z-index="3" svg:x="236pt" svg:y="200pt" svg:width="90pt" svg:height="80pt"/><draw:connector text:anchor-type="page" text:anchor-page-number="1" draw:z-index="4" draw:start-shape="a" draw:end-shape="b" svg:x1="126pt" svg:y1="240pt" svg:x2="236pt" svg:y2="240pt"/><text:p>Hi</text:p></office:text></office:body></office:document-content>"#;
    let document = import(&odf::read_streams(content, None, None).unwrap()).unwrap();
    let written = odf::write_streams(&export(&document));
    assert!(
        written.content.contains("draw:chain-next-name"),
        "{}",
        written.content
    );
    assert!(
        written.content.contains("draw:end-shape"),
        "{}",
        written.content
    );
    let read =
        odf::read_streams(&written.content, Some(&written.styles), Some(&written.meta)).unwrap();
    let again = odf::write_streams(&export(&import(&read).unwrap()));
    assert_eq!(again.content, written.content);
}

/// AC-32 of docs/specs/B-170-one-surface.md: what a sheet or a slide holds
/// comes back from its file, each kind of object of the three apps.
#[test]
fn t163_t164_every_kind_of_object_comes_back_on_a_sheet_and_on_a_slide() {
    use desk_model::{Anchor, Editor, Frame, Object, ObjectKind, PlaceholderKind, Shape, TextBox};
    let png = desk_model::Picture::from_png(pixel_png()).unwrap();
    let path = format!(
        "{}/../desk-3d/tests/data/cube-usdc.usdz",
        env!("CARGO_MANIFEST_DIR")
    );
    let model = desk_model::Model3d::from_bytes(std::fs::read(path).unwrap()).unwrap();
    let mut mov = vec![0, 0, 0, 20];
    mov.extend(b"ftypqt  \0\0\0\0qt  moov");
    let movie = desk_model::Media::from_bytes(mov).unwrap();
    let sound = desk_model::Media::from_bytes(b"ID3\x04\0\0\0\0\0\0sound".to_vec()).unwrap();
    let (drawing, id) = drawn();
    let drawing = drawing.document().objects().get(id).unwrap().clone();
    // Without its dot, which is read as a line from a point to itself.
    let mut lines = drawing.drawing().unwrap().clone();
    lines.strokes = lines.strokes[..3].into();
    let equation = desk_model::Equation::from_mathml(
        r#"<math xmlns="http://www.w3.org/1998/Math/MathML"><mi>x</mi></math>"#,
    );
    let gallery = desk_model::Gallery {
        images: vec![desk_model::GalleryImage::new(png.clone())].into(),
        ..Default::default()
    };
    let kinds = [
        ObjectKind::Shape(Shape::Rectangle),
        ObjectKind::Image(png),
        ObjectKind::Media(movie),
        ObjectKind::Media(sound),
        ObjectKind::Model(model),
        ObjectKind::Equation(equation.into()),
        ObjectKind::Gallery(gallery.into()),
        ObjectKind::Drawing(lines.into()),
    ];
    let sheets = Document::new_spreadsheet("Sheet", "Table");
    let sheet = Anchor::Sheet(sheets.sheets().unwrap()[0].id);
    for (document, anchor) in [
        (sheets, sheet),
        (Document::new_presentation(), Anchor::Page(0)),
    ] {
        let mut editor = Editor::new(document);
        editor
            .edit("Objects", |edit| {
                let mut placed = Vec::new();
                for (i, kind) in kinds.iter().enumerate() {
                    let x = 20.0 + 60.0 * i as f64;
                    let frame = Frame::from_pt(x, 700.0, 50.0, 40.0);
                    let mut object = Object::new(edit.new_id(), kind.clone(), frame);
                    if matches!(kind, ObjectKind::Drawing(_)) {
                        // The lines are as thick as their frame says.
                        object.frame = drawing.frame;
                    }
                    // Every other object has not what its kind starts with.
                    object.keep_proportions ^= i % 2 == 0;
                    object.anchor = anchor;
                    placed.push(object.id);
                    edit.add_object(object)?;
                }
                let style = edit.document().styles().default_paragraph();
                let runs = [Run::new("Your name")];
                let text = Paragraph::from_runs(edit.new_id(), style, ParaAttrs::default(), runs)?;
                let mut asked = Object::new(
                    edit.new_id(),
                    ObjectKind::TextBox(TextBox::new(vec![text].into(), Length::from_points(4))),
                    Frame::from_pt(20.0, 760.0, 120.0, 30.0),
                );
                asked.anchor = anchor;
                let asked_id = asked.id;
                edit.add_object(asked)?;
                for (id, kind) in [
                    (asked_id, PlaceholderKind::Text),
                    (placed[1], PlaceholderKind::Media),
                ] {
                    let placeholder = desk_model::Placeholder {
                        kind,
                        tag: Some("one".into()),
                        filled: false,
                    };
                    edit.set_placeholders(&[id], Some(placeholder))?;
                }
                Ok(())
            })
            .unwrap();
        let written = editor.document();
        let read = if written.is_spreadsheet() {
            let bytes = desk_filters::write_ods_with_thumbnail(written, None).unwrap();
            keep("every-object.ods", &bytes);
            desk_filters::read_ods(&bytes, "Sheet", "Table").unwrap()
        } else {
            let bytes = desk_filters::write_odp_with_thumbnail(written, None).unwrap();
            keep("every-object.odp", &bytes);
            desk_filters::read_odp(&bytes).unwrap()
        };
        assert_eq!(read.objects().len(), written.objects().len());
        for (before, after) in written.objects().iter().zip(read.objects().iter()) {
            assert_eq!(after.placeholder, before.placeholder);
            assert_eq!(after.keep_proportions, before.keep_proportions);
            match &before.kind {
                ObjectKind::Table(_) => {
                    assert!(matches!(after.kind, ObjectKind::Table(_)));
                }
                ObjectKind::TextBox(text) => {
                    let ObjectKind::TextBox(again) = &after.kind else {
                        panic!("{:?}", after.kind);
                    };
                    assert_eq!(again.paragraphs[0].text(), text.paragraphs[0].text());
                }
                kind => {
                    assert_eq!(&after.kind, kind);
                    // Within a hundredth of a point.
                    let (a, b) = (after.frame, before.frame);
                    for (a, b) in [
                        (a.x, b.x),
                        (a.y, b.y),
                        (a.width, b.width),
                        (a.height, b.height),
                    ] {
                        assert!((a.to_pt() - b.to_pt()).abs() < 0.01, "{a:?} {b:?}");
                    }
                }
            }
            let place = |d: &Document, o: &Object| match o.anchor {
                Anchor::Sheet(id) => d.sheets().unwrap().iter().position(|s| s.id == id),
                Anchor::Page(page) => Some(page as usize),
                _ => None,
            };
            assert_eq!(place(&read, after), place(written, before));
        }
    }
}

/// B-125-text-panes AC-16: each side of a paragraph keeps its line.
#[test]
fn fmt_21_the_sides_with_a_line_are_kept() {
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
            rounded: bits == 15,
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
        let bytes = write_odt(&document).unwrap();
        let read = read_odt(&bytes).unwrap();
        let paragraph = read.body().get(0).unwrap();
        let format = read
            .styles()
            .resolve_paragraph(paragraph.style(), paragraph.attrs());
        assert_eq!(format.border, border);
        let content = part_of(&bytes, "content.xml");
        assert_eq!(content.contains("desk:border-rounded"), border.rounded);
    }
}

/// T127, C5-chart-styles AC-8: the chart styles of a file from before they had
/// names and more than fills and text, and lines that say none.
#[test]
fn t127_the_chart_styles_of_an_older_file_are_read() {
    let written = write_odt(&Document::new_word_processing()).unwrap();
    let mut source = desk_odf::read_odt(&written).unwrap();
    assert!(source.text_settings.chart_styles.is_none());
    let line = |line: &str| line.to_owned();
    source.text_settings.chart_styles = Some(vec![
        line(r#"{"fills":[{"Color":{"r":1,"g":2,"b":3,"a":255}}]}"#),
        line(r#"{"fills":[]}"#),
        line("{}"),
        line(r#"{"name":"Harvest","fills":[{"Texture":"Wood"}]}"#),
        line(r#"{"name":"Harvest","fills":[{"Texture":"Metal"}]}"#),
    ]);
    let document = import(&source).unwrap();
    let names: Vec<&str> = (document.chart_styles().iter())
        .map(|style| &*style.name)
        .collect();
    assert_eq!(names, ["Chart Style 1", "Harvest"]);
    let fill = document.chart_styles()[0].look.fill(3);
    let blue = desk_model::table::Rgba::rgb(1, 2, 3);
    assert_eq!(*fill, desk_model::chart::SeriesFill::Color(blue));
    source.text_settings.chart_styles = Some(vec![line("{}")]);
    let document = import(&source).unwrap();
    assert_eq!(document.chart_styles().len(), 12, "those of a new document");
}

/// B-210: a document shares the bytes of its pictures with the package it is
/// read from and the one it is written to, and does not copy them.
#[test]
fn the_bytes_of_a_picture_are_shared_with_the_package() {
    use std::sync::Arc;
    let png =
        include_bytes!("../../../corpus/fixtures/pages/obj-18-audio-video.pages/desk-pattern.png");
    let frame = r#"<draw:frame svg:width="1cm" svg:height="1cm" text:anchor-type="as-char"><draw:image xlink:href="Pictures/a.png"/></draw:frame>"#;
    let source = desk_odf::read_odt(&odt_with(frame, &[("Pictures/a.png", png)])).unwrap();
    let document = import(&source).unwrap();
    let object = document.objects().iter().next().unwrap();
    let desk_model::ObjectKind::Image(picture) = &object.kind else {
        panic!();
    };
    let shared = |package: &desk_odf::TextDocument| {
        let [(_, bytes)] = &package.pictures[..] else {
            panic!();
        };
        Arc::ptr_eq(bytes, &picture.shared_data())
    };
    assert!(shared(&source));
    assert!(shared(&export(&document)));
}

/// EST-20, D-275: the pages captured in a file of an older Desk come without
/// the tracked changes that it kept in them.
#[test]
fn est_20_captured_pages_of_older_files_leave_changes_out() {
    use desk_model::{Editor, Position, Section, Start};
    let mut editor = Editor::new(Document::new_word_processing());
    editor
        .edit("Setup", |edit| {
            let at = edit.split_paragraph(edit.document().end())?;
            let section = Start::Section(Section::default(), desk_model::Layout::default());
            let attrs = ParaAttrs {
                start: Some(Some(std::sync::Arc::new(section))),
                ..ParaAttrs::default()
            };
            edit.set_paragraph_attrs(at, at, &attrs)?;
            edit.insert_text(at, "Kept gone")?;
            edit.set_metadata(desk_model::Metadata {
                title: "Old".into(),
                ..Default::default()
            })?;
            edit.set_text_settings(desk_model::TextSettings {
                tracking: desk_model::Tracking::On,
                ..edit.document().text_settings().clone()
            })
        })
        .unwrap();
    editor
        .edit("Delete", |edit| {
            let end = edit.document().end();
            edit.delete(Position::new(end.paragraph, 4), end)
        })
        .unwrap();
    assert_eq!(editor.document().changes().iter().count(), 1);
    let captured = desk_filters::write_odt(editor.document()).unwrap();
    let bytes = desk_filters::write_odt(&Document::new_word_processing()).unwrap();
    let mut package = zip::ZipWriter::new_append(std::io::Cursor::new(bytes)).unwrap();
    package
        .start_file(
            "Desk/Captures/1.odt",
            zip::write::SimpleFileOptions::default(),
        )
        .unwrap();
    std::io::Write::write_all(&mut package, &captured).unwrap();
    let mut read = Editor::new(read_odt(&package.finish().unwrap().into_inner()).unwrap());
    read.edit("Insert", |edit| {
        edit.insert_captured_pages("Old", 1).map(drop)
    })
    .unwrap();
    let texts: Vec<String> = read.document().body().iter().map(|p| p.text()).collect();
    assert_eq!(texts, ["", "Kept"]);
}

/// A document of another program from its page layouts, its master pages,
/// its common styles, its automatic ones and its body.
fn other_pages(
    layouts: &str,
    masters: &str,
    common: &str,
    automatic: &str,
    body: &str,
) -> Document {
    const NS: &str = r#"xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0"
  xmlns:style="urn:oasis:names:tc:opendocument:xmlns:style:1.0"
  xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0"
  xmlns:draw="urn:oasis:names:tc:opendocument:xmlns:drawing:1.0"
  xmlns:fo="urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0"
  xmlns:svg="urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0" office:version="1.3""#;
    let content = format!(
        "<office:document-content {NS}><office:automatic-styles>{automatic}</office:automatic-styles><office:body><office:text>{body}</office:text></office:body></office:document-content>"
    );
    let styles = format!(
        "<office:document-styles {NS}><office:styles>{common}</office:styles><office:automatic-styles>{layouts}</office:automatic-styles><office:master-styles>{masters}</office:master-styles></office:document-styles>"
    );
    import(&desk_odf::read_streams(&content, Some(&styles), None).unwrap()).unwrap()
}

/// A master page of LibreOffice whose parts hold a text each.
fn other_master(name: &str, attributes: &str, parts: &[(&str, &str)]) -> String {
    let parts: String = parts
        .iter()
        .map(|(part, text)| format!("<style:{part}><text:p>{text}</text:p></style:{part}>"))
        .collect();
    format!(r#"<style:master-page style:name="{name}" {attributes}>{parts}</style:master-page>"#)
}

/// A paragraph style that starts a master page.
fn starts_page(name: &str, master: &str) -> String {
    format!(
        r#"<style:style style:name="{name}" style:family="paragraph" style:master-page-name="{master}"/>"#
    )
}

/// The texts that a section shows in its first, left and other pages.
fn margin_texts(document: &Document, index: usize, kind: desk_model::MarginKind) -> [String; 3] {
    use desk_model::MarginPlace;
    let margins = document.section_headers_footers(document.headers_section(index));
    let (_, section) = document.section_at(index);
    [(true, false), (false, true), (false, false)].map(|(first, left)| {
        let place = MarginPlace::of_page(
            kind,
            first,
            left,
            section.first_page_different,
            section.left_right_different,
        );
        margins.get(place).iter().map(|p| p.text()).collect()
    })
}

/// EST-16: a section of LibreOffice that goes back to the first master page
/// has the headers of that page, on a new page (B-309).
#[test]
fn est_16_a_section_goes_back_to_the_first_master_page() {
    use desk_model::MarginKind::Header;
    let document = other_pages(
        "",
        &(other_master("Standard", "", &[("header", "Upright")])
            + &other_master("Landscape", "", &[("header", "Wide")])),
        "",
        &(starts_page("P1", "Landscape") + &starts_page("P2", "Standard")),
        r#"<text:p>One</text:p><text:p text:style-name="P1">Two</text:p><text:p text:style-name="P2">Three</text:p>"#,
    );
    assert_eq!(document.section_ranges(), [0..1, 1..2, 2..3]);
    let headers = [0, 1, 2].map(|i| margin_texts(&document, i, Header)[2].clone());
    assert_eq!(headers, ["Upright", "Wide", "Upright"]);
}

/// EST-16: the pages of a document of LibreOffice are those of the master
/// page that its first paragraph names, and a page that another follows is
/// the first one of its section.
#[test]
fn est_16_the_first_section_is_that_of_the_page_it_names() {
    use desk_model::MarginKind::{Footer, Header};
    let layout = |name: &str, width: u32| {
        format!(
            r#"<style:page-layout style:name="{name}"><style:page-layout-properties fo:page-width="{width}pt" fo:page-height="700pt"/></style:page-layout>"#
        )
    };
    let layouts = layout("pm1", 500) + &layout("pm2", 900);
    let masters = other_master(
        "Standard",
        r#"style:page-layout-name="pm1""#,
        &[("header", "All"), ("footer", "Foot")],
    ) + &other_master("Landscape", r#"style:page-layout-name="pm2""#, &[])
        + &other_master(
            "First_20_Page",
            r#"style:page-layout-name="pm2" style:next-style-name="Standard""#,
            &[("footer", "Cover")],
        );
    let of_page = |master: &str| {
        other_pages(
            &layouts,
            &masters,
            "",
            &(starts_page("P1", master) + &starts_page("P2", "First_20_Page")),
            r#"<text:p text:style-name="P1">One</text:p><text:p text:style-name="P2">Two</text:p>"#,
        )
    };
    let wide = of_page("Landscape");
    assert_eq!(wide.page_setup().width.to_pt(), 900.0);
    assert_eq!(margin_texts(&wide, 0, Header), ["", "", ""]);
    // The second section shows its headers, which the first has none of.
    assert!(wide.page_setup().headers && wide.page_setup().footers);
    let cover = of_page("First_20_Page");
    assert_eq!(cover.page_setup().width.to_pt(), 500.0);
    for (document, index) in [(&cover, 0), (&cover, 1), (&wide, 1)] {
        assert_eq!(margin_texts(document, index, Header), ["", "All", "All"]);
        assert_eq!(
            margin_texts(document, index, Footer),
            ["Cover", "Foot", "Foot"]
        );
    }
    // Saved and opened again, they stay.
    let again = read_odt(&write_odt(&cover).unwrap()).unwrap();
    for index in [0, 1] {
        assert_eq!(margin_texts(&again, index, Header), ["", "All", "All"]);
        assert_eq!(
            margin_texts(&again, index, Footer),
            ["Cover", "Foot", "Foot"]
        );
    }
}

/// EST-16: a header alone may be different in the left pages, in any
/// section, and its objects show there alone. The first pages have a footer
/// of their own when they have a header, empty when the file has none, as
/// LibreOffice shows them.
#[test]
fn est_16_left_pages_of_other_programs_keep_the_footer_of_all() {
    use desk_model::MarginKind::{Footer, Header};
    use desk_model::{Anchor, MarginPages};
    let mark = r#"Left<draw:rect text:anchor-type="paragraph" svg:x="3pt" svg:y="2pt" svg:width="4pt" svg:height="4pt"/>"#;
    let parts = [
        ("header", "Right"),
        ("header-first", "First"),
        ("header-left", mark),
        ("footer", "Foot"),
    ];
    let document = other_pages(
        "",
        &(other_master("Standard", "", &parts) + &other_master("Other", "", &parts)),
        "",
        &starts_page("P1", "Other"),
        r#"<text:p>One</text:p><text:p text:style-name="P1">Two</text:p>"#,
    );
    let mut anchors = Vec::new();
    for index in [0, 1] {
        assert_eq!(
            margin_texts(&document, index, Header),
            ["First", "Left", "Right"]
        );
        assert_eq!(margin_texts(&document, index, Footer), ["", "Foot", "Foot"]);
        anchors.push(Anchor::Master(
            document.headers_section(index),
            MarginPages::Left,
        ));
    }
    let found: Vec<Anchor> = document.objects().iter().map(|o| o.anchor).collect();
    assert_eq!(found, anchors);
}

/// EST-16: a paragraph starts the master page of the style it comes from,
/// unless its own style says that it starts none.
#[test]
fn est_16_a_common_style_starts_a_master_page() {
    let own = |name: &str, says: &str| {
        format!(
            r#"<style:style style:name="{name}" style:family="paragraph" style:parent-style-name="Chapter"{says}/>"#
        )
    };
    let document = other_pages(
        "",
        &(other_master("Standard", "", &[]) + &other_master("Chapters", "", &[])),
        &starts_page("Chapter", "Chapters"),
        &(own("P1", "") + &own("P2", r#" style:master-page-name="""#)),
        r#"<text:p>One</text:p><text:p text:style-name="Chapter">Two</text:p><text:p text:style-name="P1">Three</text:p><text:p text:style-name="P2">Four</text:p>"#,
    );
    assert_eq!(document.section_ranges(), [0..1, 1..2, 2..4]);
}

/// W098, EST-16: a table of LibreOffice that is a line of the text by itself has in its
/// own style the break before it and the master page that starts there (B-369).
#[test]
fn est_16_a_table_starts_a_page_as_a_paragraph_does() {
    use desk_model::MarginKind::Header;
    let style = |name: &str, master: &str, properties: &str| {
        format!(
            r#"<style:style style:name="{name}" style:family="table" {master}><style:table-properties {properties}/></style:style>"#
        )
    };
    let table = |name: &str| {
        format!(
            r#"<t:table xmlns:t="urn:oasis:names:tc:opendocument:xmlns:table:1.0" t:style-name="{name}"><t:table-column/><t:table-row><t:table-cell><text:p>{name}</text:p></t:table-cell></t:table-row></t:table>"#
        )
    };
    let landscape = r#"style:master-page-name="Landscape""#;
    let read = |body: &str| {
        other_pages(
            "",
            &(other_master("Standard", "", &[("header", "Upright")])
                + &other_master("Landscape", "", &[("header", "Wide")])),
            "",
            &[
                style("Plain", "", ""),
                style("Page", "", r#"fo:break-before="page""#),
                style("Column", "", r#"fo:break-before="column""#),
                style("Master", landscape, r#"style:page-number="5""#),
            ]
            .concat(),
            body,
        )
    };
    let body = ["Plain", "Page", "Column", "Master"]
        .map(table)
        .join("<text:p/>");
    let document = read(&format!("<text:p>One</text:p>{body}<text:p/>"));
    let tables: Vec<_> = (document.body().iter().map(|p| p.attrs().clone()))
        .skip(1)
        .step_by(2)
        .collect();
    let breaks: Vec<_> = (tables.iter())
        .map(|attrs| (attrs.page_break_before, attrs.column_break_before))
        .collect();
    let none = (None, None);
    assert_eq!(breaks, [none, (Some(true), None), (None, Some(true)), none]);
    // The master page starts a section, which numbers its pages from 5.
    assert_eq!(document.section_ranges(), [0..7, 7..9]);
    assert_eq!(document.section_at(7).1.first_number, Some(5));
    let headers = [0, 7].map(|i| margin_texts(&document, i, Header)[2].clone());
    assert_eq!(headers, ["Upright", "Wide"]);

    // The first line of the text says which page is the first.
    let document = read(&table("Master"));
    assert_eq!(margin_texts(&document, 0, Header)[2], "Wide");

    // Saved and opened again, the breaks stay.
    let document = read(&format!("<text:p>One</text:p>{}<text:p/>", table("Page")));
    let again = read_odt(&write_odt(&document).unwrap()).unwrap();
    let line = again.body().iter().nth(1).unwrap();
    assert_eq!(line.attrs().page_break_before, Some(true));
}

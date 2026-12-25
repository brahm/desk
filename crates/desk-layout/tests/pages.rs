// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Pagination, named by the IDs of the parity matrix. The paragraphs are
//! made of short lines ended by manual line breaks, so each one has a
//! known number of lines, in Liberation Sans as in the desk-text tests.

use std::sync::Arc;

use desk_layout::{
    DocumentLayout, PlacedBlock, PlacedLine, paginate, paginate_texts, paginate_texts_spaced,
};
use desk_model::{
    CharFormat, Columns, Document, Editor, LINE_BREAK, Layout, Length, PageSetup, ParaFormat,
    Section, SectionStart, Start,
};
use desk_text::{ParagraphText, TextSystem};

/// A page with a body 200pt wide and `body_height` tall, with margins of
/// 20pt at the top, 40pt at the bottom and right and 50pt at the left.
fn setup(body_height: f32) -> PageSetup {
    PageSetup {
        width: Length::from_points(290),
        height: Length::from_pt(f64::from(body_height) + 60.0),
        margin_top: Length::from_points(20),
        margin_bottom: Length::from_points(40),
        margin_left: Length::from_points(50),
        margin_right: Length::from_points(40),
        ..PageSetup::default()
    }
}

fn sans() -> CharFormat {
    CharFormat {
        font_family: Arc::from("Liberation Sans"),
        ..CharFormat::default()
    }
}

fn para(lines: usize, format: ParaFormat) -> ParagraphText {
    let text = vec!["line"; lines].join(&LINE_BREAK.to_string());
    ParagraphText::from_runs(format, sans(), [(text.as_str(), sans())])
}

fn line_height(system: &mut TextSystem) -> f32 {
    let layout = paginate_texts(setup(500.0), &[para(1, ParaFormat::default())], system);
    layout.pages[0].lines[0].line.height
}

/// For each page, the paragraph and line of each line on it.
fn shape(layout: &DocumentLayout) -> Vec<Vec<(usize, usize)>> {
    layout
        .pages
        .iter()
        .map(|p| p.lines.iter().map(|l| (l.paragraph, l.index)).collect())
        .collect()
}

/// For each page, how many lines of each paragraph it has.
fn counts(layout: &DocumentLayout) -> Vec<Vec<(usize, usize)>> {
    shape(layout)
        .into_iter()
        .map(|page| {
            let mut out: Vec<(usize, usize)> = Vec::new();
            for (paragraph, _) in page {
                match out.last_mut() {
                    Some((p, n)) if *p == paragraph => *n += 1,
                    _ => out.push((paragraph, 1)),
                }
            }
            out
        })
        .collect()
}

#[test]
fn an_empty_document_has_one_page() {
    let mut system = TextSystem::new();
    let layout = paginate_texts(setup(100.0), &[], &mut system);
    assert_eq!(layout.pages.len(), 1);
    let layout = paginate(&Document::new_word_processing(), &mut system);
    assert_eq!(layout.pages.len(), 1);
    assert_eq!(layout.pages[0].lines.len(), 1);
}

#[test]
fn est_02_est_03_lines_start_inside_the_margins() {
    let mut system = TextSystem::new();
    let layout = paginate_texts(setup(100.0), &[para(2, ParaFormat::default())], &mut system);
    let first = &layout.pages[0].lines[0];
    assert_eq!(first.origin.0, 50.0);
    assert!((first.top() - 20.0).abs() < 0.01);
    assert_eq!(first.line.width, 200.0);
    let second = &layout.pages[0].lines[1];
    assert!((second.top() - first.bottom()).abs() < 0.01);
}

#[test]
fn lines_flow_onto_new_pages_and_stay_inside_the_body() {
    let mut system = TextSystem::new();
    let h = line_height(&mut system);
    let body = 10.0 * h + 1.0;
    let texts: Vec<_> = (0..5).map(|_| para(7, ParaFormat::default())).collect();
    let layout = paginate_texts(setup(body), &texts, &mut system);
    assert_eq!(layout.pages.len(), 4);
    for page in &layout.pages[..3] {
        assert_eq!(page.lines.len(), 10);
    }
    assert_eq!(layout.pages[3].lines.len(), 5);
    for page in &layout.pages {
        for line in &page.lines {
            assert!(line.bottom() <= 20.0 + body + 0.01);
        }
        assert!((page.lines[0].top() - 20.0).abs() < 0.01);
    }
}

#[test]
fn fmt_15_the_larger_space_between_paragraphs_applies() {
    let mut system = TextSystem::new();
    let spaced = |before, after| ParaFormat {
        space_before: Length::from_points(before),
        space_after: Length::from_points(after),
        ..ParaFormat::default()
    };
    let texts = [
        para(1, spaced(30, 10)),
        para(1, spaced(4, 0)),
        para(1, spaced(12, 0)),
    ];
    let layout = paginate_texts(setup(500.0), &texts, &mut system);
    let lines = &layout.pages[0].lines;
    // No space before at the top of the page.
    assert!((lines[0].top() - 20.0).abs() < 0.01);
    // max(10, 4) and then max(0, 12).
    assert!((lines[1].top() - lines[0].bottom() - 10.0).abs() < 0.01);
    assert!((lines[2].top() - lines[1].bottom() - 12.0).abs() < 0.01);

    // Documents of other programs add the two (FMT-15).
    let layout = paginate_texts_spaced(setup(500.0), &texts, &mut system, true);
    let lines = &layout.pages[0].lines;
    assert!((lines[0].top() - 20.0).abs() < 0.01);
    assert!((lines[1].top() - lines[0].bottom() - 14.0).abs() < 0.01);
    assert!((lines[2].top() - lines[1].bottom() - 12.0).abs() < 0.01);
}

#[test]
fn fmt_15_space_before_is_dropped_at_the_top_of_a_page() {
    let mut system = TextSystem::new();
    let h = line_height(&mut system);
    let spaced = ParaFormat {
        space_before: Length::from_points(24),
        ..ParaFormat::default()
    };
    let texts = [para(9, ParaFormat::default()), para(2, spaced)];
    let layout = paginate_texts(setup(10.0 * h + 1.0), &texts, &mut system);
    assert_eq!(counts(&layout), [vec![(0, 9)], vec![(1, 2)]]);
    assert!((layout.pages[1].lines[0].top() - 20.0).abs() < 0.01);
}

#[test]
fn est_04_page_break_before() {
    let mut system = TextSystem::new();
    let breaking = ParaFormat {
        page_break_before: true,
        ..ParaFormat::default()
    };
    let texts = [
        para(1, breaking.clone()),
        para(2, ParaFormat::default()),
        para(1, breaking),
    ];
    let layout = paginate_texts(setup(500.0), &texts, &mut system);
    // The first paragraph is already at the top of a page.
    assert_eq!(counts(&layout), [vec![(0, 1), (1, 2)], vec![(2, 1)]]);
}

#[test]
fn est_05_keep_lines_together() {
    let mut system = TextSystem::new();
    let h = line_height(&mut system);
    let together = ParaFormat {
        keep_lines_together: true,
        ..ParaFormat::default()
    };
    let texts = [para(7, ParaFormat::default()), para(5, together.clone())];
    let layout = paginate_texts(setup(10.0 * h + 1.0), &texts, &mut system);
    assert_eq!(counts(&layout), [vec![(0, 7)], vec![(1, 5)]]);

    // Taller than a page: it breaks anyway.
    let texts = [para(3, ParaFormat::default()), para(14, together)];
    let layout = paginate_texts(setup(10.0 * h + 1.0), &texts, &mut system);
    assert_eq!(counts(&layout), [vec![(0, 3), (1, 7)], vec![(1, 7)]]);
}

#[test]
fn est_05_widow_control() {
    let mut system = TextSystem::new();
    let h = line_height(&mut system);
    let body = 10.0 * h + 1.0;
    let widows = ParaFormat {
        widow_control: true,
        ..ParaFormat::default()
    };
    let plain = ParaFormat::default();

    // One line would be left alone at the top of the next page.
    let layout = paginate_texts(
        setup(body),
        &[para(5, plain.clone()), para(6, widows.clone())],
        &mut system,
    );
    assert_eq!(counts(&layout), [vec![(0, 5), (1, 4)], vec![(1, 2)]]);
    let layout = paginate_texts(
        setup(body),
        &[para(5, plain.clone()), para(6, plain.clone())],
        &mut system,
    );
    assert_eq!(counts(&layout), [vec![(0, 5), (1, 5)], vec![(1, 1)]]);

    // One line would be left alone at the bottom of the page.
    let layout = paginate_texts(
        setup(body),
        &[para(9, plain.clone()), para(4, widows.clone())],
        &mut system,
    );
    assert_eq!(counts(&layout), [vec![(0, 9)], vec![(1, 4)]]);

    // Three lines with room for two: moving one leaves the first alone, so
    // all three move.
    let layout = paginate_texts(setup(body), &[para(8, plain), para(3, widows)], &mut system);
    assert_eq!(counts(&layout), [vec![(0, 8)], vec![(1, 3)]]);
}

#[test]
fn est_05_keep_with_next() {
    let mut system = TextSystem::new();
    let h = line_height(&mut system);
    let body = 10.0 * h + 1.0;
    let heading = ParaFormat {
        keep_with_next: true,
        ..ParaFormat::default()
    };
    let plain = ParaFormat::default();
    let together = ParaFormat {
        keep_lines_together: true,
        ..ParaFormat::default()
    };

    // The heading fits, but the paragraph after it does not start there.
    let texts = [
        para(8, plain.clone()),
        para(1, heading.clone()),
        para(3, together),
    ];
    let layout = paginate_texts(setup(body), &texts, &mut system);
    assert_eq!(counts(&layout), [vec![(0, 8)], vec![(1, 1), (2, 3)]]);

    // Two headings in a row move together.
    let texts = [
        para(8, plain.clone()),
        para(1, heading.clone()),
        para(1, heading.clone()),
        para(3, plain.clone()),
    ];
    let layout = paginate_texts(setup(body), &texts, &mut system);
    assert_eq!(
        counts(&layout),
        [vec![(0, 8)], vec![(1, 1), (2, 1), (3, 3)]]
    );

    // When the next paragraph starts on the same page, nothing moves.
    let texts = [
        para(7, plain.clone()),
        para(1, heading.clone()),
        para(3, plain.clone()),
    ];
    let layout = paginate_texts(setup(body), &texts, &mut system);
    assert_eq!(
        counts(&layout),
        [vec![(0, 7), (1, 1), (2, 2)], vec![(2, 1)]]
    );

    // A chain that fills a page from its top breaks normally.
    let texts: Vec<_> = (0..12).map(|_| para(1, heading.clone())).collect();
    let layout = paginate_texts(setup(body), &texts, &mut system);
    assert_eq!(layout.pages.len(), 2);
    assert_eq!(layout.pages[0].lines.len(), 10);
}

#[test]
fn a_line_taller_than_the_page_overflows_it() {
    let mut system = TextSystem::new();
    let texts = [para(3, ParaFormat::default())];
    let layout = paginate_texts(setup(5.0), &texts, &mut system);
    assert_eq!(counts(&layout), [vec![(0, 1)], vec![(0, 1)], vec![(0, 1)]]);
}

#[test]
fn doc_20_lines_count_in_the_document_and_the_selection() {
    let mut system = TextSystem::new();
    let height = line_height(&mut system);
    // Two lines on each page, so the paragraphs break across pages.
    let texts = [
        para(3, ParaFormat::default()),
        para(1, ParaFormat::default()),
        para(2, ParaFormat::default()),
    ];
    let layout = paginate_texts(setup(height * 2.0 + 1.0), &texts, &mut system);
    assert!(layout.pages.len() > 1);
    assert_eq!(layout.line_count(), 6);
    // The whole first paragraph, but not the start of the second.
    assert_eq!(layout.lines_between((0, 0), (1, 0)), 3);
    // The second paragraph and the first letter of the third.
    assert_eq!(layout.lines_between((1, 0), (2, 1)), 2);
    // A selection inside one line.
    assert_eq!(layout.lines_between((0, 1), (0, 2)), 1);
}

fn starting(start: Start) -> ParaFormat {
    ParaFormat {
        start: Some(Arc::new(start)),
        ..ParaFormat::default()
    }
}

fn columns(count: u8) -> Layout {
    Layout {
        columns: Columns::equal(count, Columns::DEFAULT_GAP),
        ..Layout::default()
    }
}

#[test]
fn est_07_text_fills_the_columns_one_after_the_other() {
    let mut system = TextSystem::new();
    let h = line_height(&mut system);
    let mut page = setup(h * 3.0 + 1.0);
    page.layout = columns(2);
    let layout = paginate_texts(page, &[para(8, ParaFormat::default())], &mut system);
    assert_eq!(counts(&layout), [vec![(0, 6)], vec![(0, 2)]]);
    let lines = &layout.pages[0].lines;
    // The body is 200pt wide: two columns of 95pt with a gap of 10pt.
    assert_eq!(lines[0].origin.0, 50.0);
    assert_eq!(lines[3].origin.0, 155.0);
    assert_eq!(lines[3].top(), lines[0].top());
    assert_eq!(lines[3].line.width, lines[0].line.width);
}

/// PXV-60: the text of the body starts in the column at the right, except
/// in vertical text, whose columns are one below the other.
#[test]
fn pxv_60_the_columns_go_from_right_to_left() {
    let mut system = TextSystem::new();
    let h = line_height(&mut system);
    let mut page = setup(h * 3.0 + 1.0);
    page.layout = columns(2);
    page.layout.columns.reversed = true;
    let lefts = |page, system: &mut TextSystem| {
        let layout = paginate_texts(page, &[para(8, ParaFormat::default())], system);
        assert_eq!(counts(&layout), [vec![(0, 6)], vec![(0, 2)]]);
        let lines = &layout.pages[0].lines;
        (lines[0].origin.0, lines[3].origin.0)
    };
    assert_eq!(lefts(page, &mut system), (155.0, 50.0));
    let vertical = desk_model::PageSetup {
        vertical: true,
        ..page
    };
    assert!(!vertical.columns_of(&page.layout).reversed);
}

#[test]
fn est_08_a_column_break_starts_the_next_column() {
    let mut system = TextSystem::new();
    let mut page = setup(500.0);
    page.layout = columns(2);
    let broken = ParaFormat {
        column_break_before: true,
        ..ParaFormat::default()
    };
    let texts = [
        para(1, ParaFormat::default()),
        para(1, broken.clone()),
        para(1, broken),
    ];
    let layout = paginate_texts(page, &texts, &mut system);
    assert_eq!(counts(&layout), [vec![(0, 1), (1, 1)], vec![(2, 1)]]);
    let lines = &layout.pages[0].lines;
    assert_eq!(lines[1].origin.0, 155.0);
    assert_eq!(lines[1].top(), lines[0].top());
}

#[test]
fn est_09_est_10_a_layout_starts_below_the_one_before() {
    let mut system = TextSystem::new();
    let h = line_height(&mut system);
    let mut page = setup(500.0);
    page.layout = Layout {
        after: Length::from_points(10),
        ..columns(2)
    };
    let next = Layout {
        before: Length::from_points(6),
        left: Length::from_points(20),
        right: Length::from_points(30),
        ..Layout::default()
    };
    let texts = [
        para(3, ParaFormat::default()),
        para(1, starting(Start::Layout(next))),
    ];
    let layout = paginate_texts(page, &texts, &mut system);
    assert_eq!(layout.pages.len(), 1);
    let lines = &layout.pages[0].lines;
    // The three lines fill the first column; the next layout starts
    // below it, after the space after and before.
    let below = lines[2].bottom();
    assert!((lines[3].top() - (below + 16.0)).abs() < 0.01, "{h}");
    assert_eq!(lines[3].origin.0, 70.0);
    let new_page = Layout {
        new_page: true,
        ..next
    };
    let texts = [
        para(1, ParaFormat::default()),
        para(1, starting(Start::Layout(new_page))),
    ];
    let layout = paginate_texts(setup(500.0), &texts, &mut system);
    assert_eq!(counts(&layout), [vec![(0, 1)], vec![(1, 1)]]);
    assert!((layout.pages[1].lines[0].top() - 26.0).abs() < 0.01);
}

#[test]
fn est_11_facing_pages_mirror_the_margins() {
    let mut system = TextSystem::new();
    let h = line_height(&mut system);
    let mut page = setup(h + 1.0);
    page.facing_pages = true;
    let layout = paginate_texts(page, &[para(3, ParaFormat::default())], &mut system);
    let x: Vec<f32> = layout.pages.iter().map(|p| p.lines[0].origin.0).collect();
    assert_eq!(x, [50.0, 40.0, 50.0]);
    let left: Vec<bool> = layout.pages.iter().map(|p| p.left).collect();
    assert_eq!(left, [false, true, false]);
    assert_eq!(layout.pages[1].margins, (40.0, 50.0));
}

#[test]
fn est_16_est_18_sections_start_pages_and_number_them() {
    let mut system = TextSystem::new();
    let restart = Section {
        first_number: Some(10),
        ..Section::default()
    };
    // The third page is a right page: a section that starts on a left one
    // leaves it blank.
    let left = Section {
        start: SectionStart::LeftPage,
        ..Section::default()
    };
    let texts = [
        para(1, ParaFormat::default()),
        para(1, starting(Start::Section(restart, Layout::default()))),
        para(1, ParaFormat::default()),
        para(1, starting(Start::Section(left, columns(2)))),
    ];
    let layout = paginate_texts(setup(500.0), &texts, &mut system);
    assert_eq!(
        counts(&layout),
        [vec![(0, 1)], vec![(1, 1), (2, 1)], vec![], vec![(3, 1)]]
    );
    let numbers: Vec<u32> = layout.pages.iter().map(|p| p.number).collect();
    assert_eq!(numbers, [1, 10, 11, 12]);
    let sections: Vec<usize> = layout.pages.iter().map(|p| p.section).collect();
    assert_eq!(sections, [0, 1, 1, 2]);
    let firsts: Vec<bool> = layout.pages.iter().map(|p| p.first_of_section).collect();
    assert_eq!(firsts, [true, true, false, true]);
}

#[test]
fn est_05_keep_with_next_moves_to_the_next_column() {
    let mut system = TextSystem::new();
    let h = line_height(&mut system);
    let mut page = setup(h * 3.0 + 1.0);
    page.layout = columns(2);
    let kept = ParaFormat {
        keep_with_next: true,
        ..ParaFormat::default()
    };
    let texts = [
        para(2, ParaFormat::default()),
        para(1, kept),
        para(2, ParaFormat::default()),
    ];
    let layout = paginate_texts(page, &texts, &mut system);
    assert_eq!(counts(&layout), [vec![(0, 2), (1, 1), (2, 2)]]);
    let lines = &layout.pages[0].lines;
    assert_eq!(lines[2].origin.0, 155.0);
}

/// A document with these paragraphs, the first header of the document
/// and the headers of the sections that start at the given paragraphs.
fn with_headers(
    texts: &[&str],
    header: &str,
    sections: &[(usize, bool, Option<&str>)],
) -> Document {
    use desk_model::{
        Editor, MarginKind, MarginPages, MarginPlace, ParaAttrs, Paragraph, Position, Run,
    };
    let mut editor = Editor::new(Document::new_word_processing());
    let start = editor.document().start();
    editor
        .edit("Setup", |edit| {
            let mut ids = vec![start.paragraph];
            let mut at = edit.insert_text(start, texts[0])?;
            for text in &texts[1..] {
                at = edit.split_paragraph(at)?;
                ids.push(at.paragraph);
                at = edit.insert_text(at, text)?;
            }
            let mut page = setup(200.0);
            page.headers = true;
            page.header_margin = Length::from_points(10);
            edit.set_page_setup(page)?;
            let body = edit.document().styles().default_paragraph();
            let place = MarginPlace::new(MarginKind::Header, MarginPages::Default);
            let paragraph = |edit: &mut desk_model::Edit, text: &str| {
                let id = edit.new_id();
                Paragraph::from_runs(id, body, ParaAttrs::default(), [Run::new(text)])
            };
            let first = paragraph(edit, header)?;
            edit.set_header_footer(place, vec![first])?;
            for &(index, own, text) in sections {
                let id = ids[index];
                edit.set_paragraph_attrs(
                    Position::new(id, 0),
                    Position::new(id, 0),
                    &ParaAttrs {
                        start: Some(Some(Arc::new(Start::Section(
                            Section {
                                own_margins: own,
                                ..Section::default()
                            },
                            Layout::default(),
                        )))),
                        ..ParaAttrs::default()
                    },
                )?;
                if let Some(text) = text {
                    let own = paragraph(edit, text)?;
                    edit.set_section_header_footer(Some(id), place, vec![own])?;
                }
            }
            Ok(())
        })
        .unwrap();
    editor.into_document()
}

/// The words of the header of each page.
fn headers(layout: &DocumentLayout) -> Vec<usize> {
    layout.pages.iter().map(|p| p.margin_lines.len()).collect()
}

#[test]
fn est_12_a_tall_header_pushes_the_body_down() {
    let mut system = TextSystem::new();
    let tall = ["line"; 4].join(&LINE_BREAK.to_string());
    let document = with_headers(&["Text"], &tall, &[]);
    let layout = paginate(&document, &mut system);
    let page = &layout.pages[0];
    let header_bottom = page
        .margin_lines
        .iter()
        .map(|l| l.origin.1 + l.line.top + l.line.height)
        .fold(0.0f32, f32::max);
    assert!(header_bottom > 20.0, "the header reaches past the margin");
    assert!((page.body.0 - header_bottom).abs() < 0.5, "{:?}", page.body);
    assert!(page.lines[0].top() >= header_bottom - 0.01);
    // A shorter header moves the body less, and never above the margin.
    let document = with_headers(&["Text"], "Short", &[]);
    let layout = paginate(&document, &mut system);
    let short = &layout.pages[0];
    let short_bottom = short
        .margin_lines
        .iter()
        .map(|l| l.origin.1 + l.line.top + l.line.height)
        .fold(0.0f32, f32::max);
    assert!(short_bottom < header_bottom);
    assert!(
        (short.body.0 - short_bottom.max(20.0)).abs() < 0.5,
        "{:?}",
        short.body
    );
    assert!(short.body.0 < page.body.0);
}

#[test]
fn est_12_est_16_sections_show_their_own_headers_or_the_ones_before() {
    let mut system = TextSystem::new();
    let two = ["line"; 2].join(&LINE_BREAK.to_string());
    let three = ["line"; 3].join(&LINE_BREAK.to_string());
    let document = with_headers(
        &["One", "Two", "Three", "Four"],
        "Header",
        &[
            (1, true, Some(&two)),
            (2, false, None),
            (3, true, Some(&three)),
        ],
    );
    let layout = paginate(&document, &mut system);
    assert_eq!(layout.pages.len(), 4);
    // The third section uses the headers of the second.
    assert_eq!(headers(&layout), [1, 2, 2, 3]);
}

#[test]
fn est_13_a_long_footnote_goes_on_at_the_foot_of_the_next_page() {
    use desk_model::{CharAttrs, Editor, FIELD_CHARACTER, Field, Note, ParaAttrs, Paragraph, Run};
    let mut editor = Editor::new(Document::new_word_processing());
    let start = editor.document().start();
    let note_lines = 18;
    editor
        .edit("Setup", |edit| {
            edit.set_page_setup(setup(200.0))?;
            let at = edit.insert_text(start, "Text")?;
            let note = edit.new_id();
            let after = edit.insert_text(at, &FIELD_CHARACTER.to_string())?;
            let mark = CharAttrs {
                field: Some(Some(Field::NoteMark { note })),
                ..CharAttrs::default()
            };
            edit.set_character_attrs(at, after, &mark)?;
            let at = edit.split_paragraph(after)?;
            edit.insert_text(at, "More")?;
            let body = edit.document().styles().default_paragraph();
            let text = vec!["note"; note_lines].join(&LINE_BREAK.to_string());
            let id = edit.new_id();
            let paragraph =
                Paragraph::from_runs(id, body, ParaAttrs::default(), [Run::new(&text)])?;
            edit.set_note(
                note,
                Some(Note {
                    id: note,
                    mark: None,
                    paragraphs: vec![paragraph].into(),
                }),
            )
        })
        .unwrap();
    let mut system = TextSystem::new();
    let layout = paginate(editor.document(), &mut system);
    let first = &layout.pages[0];
    let here = first.note_lines.len();
    assert!(here > 0 && here < note_lines, "{here}");
    let bottom = first
        .note_lines
        .iter()
        .map(|l| l.origin.1 + l.line.top + l.line.height)
        .fold(0.0f32, f32::max);
    let tops: Vec<f32> = first
        .note_lines
        .iter()
        .map(|l| l.origin.1 + l.line.top)
        .collect();
    assert!(
        bottom <= first.body.1 + 0.5,
        "{bottom} {:?} {here} {tops:?}",
        first.body
    );
    // The mark and its first lines stay together on the first page.
    assert!(first.lines.iter().any(|l| l.paragraph == 0));
    let second = &layout.pages[1];
    assert_eq!(second.note_lines.first().map(|l| l.index), Some(here));
    assert_eq!(here + second.note_lines.len(), note_lines);
    // Above the body of the page: the rest starts below the rule.
    let rule = second.note_rule.expect("a rule").1;
    assert!(second.note_lines[0].origin.1 + second.note_lines[0].line.top > rule);
}

#[test]
fn est_13_a_note_longer_than_a_page_goes_on_over_several() {
    use desk_model::{CharAttrs, Editor, FIELD_CHARACTER, Field, Note, ParaAttrs, Paragraph, Run};
    let mut editor = Editor::new(Document::new_word_processing());
    let start = editor.document().start();
    let note_lines = 40;
    editor
        .edit("Setup", |edit| {
            edit.set_page_setup(setup(200.0))?;
            let at = edit.insert_text(start, "Text")?;
            let note = edit.new_id();
            let after = edit.insert_text(at, &FIELD_CHARACTER.to_string())?;
            let mark = CharAttrs {
                field: Some(Some(Field::NoteMark { note })),
                ..CharAttrs::default()
            };
            edit.set_character_attrs(at, after, &mark)?;
            let at = edit.split_paragraph(after)?;
            edit.insert_text(at, "More")?;
            let body = edit.document().styles().default_paragraph();
            let text = vec!["note"; note_lines].join(&LINE_BREAK.to_string());
            let id = edit.new_id();
            let paragraph =
                Paragraph::from_runs(id, body, ParaAttrs::default(), [Run::new(&text)])?;
            edit.set_note(
                note,
                Some(Note {
                    id: note,
                    mark: None,
                    paragraphs: vec![paragraph].into(),
                }),
            )
        })
        .unwrap();
    let mut system = TextSystem::new();
    let layout = paginate(editor.document(), &mut system);
    // Every line of the note shows once, in order, on three pages or
    // more, and none goes below the body of its page.
    let shown: Vec<usize> = layout
        .pages
        .iter()
        .flat_map(|p| p.note_lines.iter().map(|l| l.index))
        .collect();
    assert_eq!(shown, (0..note_lines).collect::<Vec<_>>());
    let with_notes = layout
        .pages
        .iter()
        .filter(|p| !p.note_lines.is_empty())
        .count();
    assert!(with_notes >= 3, "{with_notes}");
    for page in &layout.pages {
        for line in &page.note_lines {
            assert!(line.origin.1 + line.line.top + line.line.height <= page.body.1 + 0.5);
        }
    }
    // The text after the mark comes after the note.
    assert!(
        layout
            .pages
            .iter()
            .any(|p| p.lines.iter().any(|l| l.paragraph == 1))
    );
}

#[test]
fn est_13_a_footnote_that_fits_a_page_moves_whole_with_its_mark() {
    use desk_model::{CharAttrs, Editor, FIELD_CHARACTER, Field, Note, ParaAttrs, Paragraph, Run};
    let mut editor = Editor::new(Document::new_word_processing());
    let start = editor.document().start();
    let note_lines = 9;
    editor
        .edit("Setup", |edit| {
            edit.set_page_setup(setup(200.0))?;
            let before = ["line"; 7].join(&LINE_BREAK.to_string());
            let at = edit.insert_text(start, &before)?;
            let at = edit.split_paragraph(at)?;
            let at = edit.insert_text(at, "Text")?;
            let note = edit.new_id();
            let after = edit.insert_text(at, &FIELD_CHARACTER.to_string())?;
            let mark = CharAttrs {
                field: Some(Some(Field::NoteMark { note })),
                ..CharAttrs::default()
            };
            edit.set_character_attrs(at, after, &mark)?;
            let body = edit.document().styles().default_paragraph();
            let text = vec!["note"; note_lines].join(&LINE_BREAK.to_string());
            let id = edit.new_id();
            let paragraph =
                Paragraph::from_runs(id, body, ParaAttrs::default(), [Run::new(&text)])?;
            edit.set_note(
                note,
                Some(Note {
                    id: note,
                    mark: None,
                    paragraphs: vec![paragraph].into(),
                }),
            )
        })
        .unwrap();
    let mut system = TextSystem::new();
    let layout = paginate(editor.document(), &mut system);
    assert_eq!(layout.pages.len(), 2);
    // As in Pages, the line of the mark goes to the next page, and the
    // note goes whole with it.
    let first = &layout.pages[0];
    assert!(first.note_lines.is_empty());
    assert!(first.lines.iter().all(|l| l.paragraph == 0));
    let second = &layout.pages[1];
    assert!(second.lines.iter().any(|l| l.paragraph == 1));
    assert_eq!(second.note_lines.len(), note_lines);
    assert!(second.carried_note.is_none() && first.split_note.is_none());
}

/// A document of one long paragraph on pages of [`setup`], with an object.
fn with_object(wrap: desk_model::Wrap, anchor: Option<usize>) -> Document {
    use desk_model::{Editor, Frame, Object, ObjectKind, Shape};
    let mut editor = Editor::new(Document::new_word_processing());
    let start = editor.document().start();
    editor
        .edit("Setup", |edit| {
            let at = edit.insert_text(start, "First paragraph.")?;
            let at = edit.split_paragraph(at)?;
            let second = at.paragraph;
            edit.insert_text(at, &"words of text that wrap ".repeat(40))?;
            edit.set_page_setup(setup(400.0))?;
            let mut object = Object::new(
                edit.new_id(),
                ObjectKind::Shape(Shape::Rectangle),
                Frame::from_pt(100.0, 60.0, 70.0, 60.0),
            );
            object.wrap = wrap;
            object.wrap_margin = Length::ZERO;
            if anchor.is_some() {
                object.anchor = desk_model::Anchor::Paragraph(second, desk_model::Pin::START);
                object.frame.y = Length::from_points(10);
            }
            edit.add_object(object)
        })
        .unwrap();
    editor.document().clone()
}

/// The left and right of the text of each line on the first page beside
/// heights from `y0` to `y1`.
fn beside(layout: &DocumentLayout, y0: f32, y1: f32) -> Vec<(f32, f32)> {
    layout.pages[0]
        .lines
        .iter()
        .filter(|l| l.bottom() > y0 && l.top() < y1)
        .map(|l| {
            let x = l.origin.0 + l.line.x;
            (x, x + l.line.advance)
        })
        .collect()
}

#[test]
fn obj_17_text_goes_around_a_floating_object() {
    let mut system = TextSystem::new();
    let document = with_object(desk_model::Wrap::Both, None);
    let layout = paginate(&document, &mut system);
    assert_eq!(layout.pages[0].objects.len(), 1);
    let lines = beside(&layout, 60.0, 120.0);
    assert!(!lines.is_empty());
    // Every piece beside the object keeps out of it, and there are pieces
    // on both of its sides.
    assert!(
        lines.iter().all(|&(a, b)| b <= 100.5 || a >= 169.5),
        "{lines:?}"
    );
    assert!(lines.iter().any(|&(_, b)| b <= 100.5));
    assert!(lines.iter().any(|&(a, _)| a >= 169.5));

    // Only on its right: nothing on the left.
    let layout = paginate(&with_object(desk_model::Wrap::Right, None), &mut system);
    let lines = beside(&layout, 60.0, 120.0);
    assert!(
        !lines.is_empty() && lines.iter().all(|&(a, _)| a >= 169.5),
        "{lines:?}"
    );

    // Above and below: no line beside it.
    let layout = paginate(
        &with_object(desk_model::Wrap::AboveAndBelow, None),
        &mut system,
    );
    assert!(beside(&layout, 60.5, 119.5).is_empty());

    // Through it: the lines as without it.
    let mut document = with_object(desk_model::Wrap::Through, None);
    let through = paginate(&document, &mut system).pages[0].lines.len();
    let id = document.objects().iter().next().unwrap().id;
    document
        .apply(desk_model::Op::RemoveObject { object: id })
        .unwrap();
    assert_eq!(
        through,
        paginate(&document, &mut system).pages[0].lines.len()
    );
}

/// The document of [`with_object`] with its object pinned `at` bytes in the
/// second paragraph, on a line `down` points from its top, `below` points
/// under that line.
fn pinned(wrap: desk_model::Wrap, at: u32, down: f64, below: f64) -> Document {
    let mut document = with_object(wrap, Some(1));
    let mut object = document.objects().iter().next().unwrap().clone();
    let desk_model::Anchor::Paragraph(paragraph, _) = object.anchor else {
        panic!("it moves with the text");
    };
    let down = Length::from_pt(down);
    object.anchor = desk_model::Anchor::Paragraph(paragraph, desk_model::Pin { at, down });
    object.frame.y = down + Length::from_pt(below);
    document
        .apply(desk_model::Op::ReplaceObject { object })
        .unwrap();
    document
}

#[test]
fn b313_an_object_goes_from_the_line_of_its_pin() {
    use desk_model::Wrap;
    let mut system = TextSystem::new();
    for wrap in [Wrap::Through, Wrap::Both, Wrap::AboveAndBelow] {
        // Of the fourth line, wherever that line was before.
        let through = paginate(&pinned(Wrap::Through, 0, 0.0, 0.0), &mut system);
        let line = |layout: &DocumentLayout, n: usize| {
            let all = layout.pages.iter().enumerate();
            let mut lines = all.flat_map(|(p, page)| page.lines.iter().map(move |l| (p, l)));
            let (page, line) = lines
                .find(|(_, l)| l.paragraph == 1 && l.index == n)
                .unwrap();
            (page, line.top(), line.bottom(), line.line.range.clone())
        };
        let (_, top, bottom, range) = line(&through, 3);
        let end = u32::try_from(range.end).unwrap();
        for down in [0.0, 100.0] {
            let below = f64::from(bottom - top) + 1.0;
            let layout = paginate(&pinned(wrap, end, down, below), &mut system);
            let object = &layout.pages[0].objects[0];
            let (page, top, bottom, same) = line(&layout, 3);
            assert_eq!((page, same), (0, range.clone()), "{wrap:?}");
            assert!((object.y - bottom - 1.0).abs() < 0.1, "{wrap:?} {top}");
            assert_eq!(object.paragraph, Some(1));
            let lines = beside(&layout, object.y + 0.5, object.y + object.height - 0.5);
            match wrap {
                Wrap::AboveAndBelow => assert!(lines.is_empty(), "{lines:?}"),
                Wrap::Both => assert!(
                    lines.iter().all(|&(a, b)| b <= 100.5 || a >= 169.5),
                    "{lines:?}"
                ),
                _ => {}
            }
            // Every line of the paragraph once, in order.
            let of = |layout: &DocumentLayout| -> Vec<usize> {
                let lines = layout.pages.iter().flat_map(|p| &p.lines);
                let of = lines.filter(|l| l.paragraph == 1);
                of.map(|l| l.line.range.start).collect()
            };
            let starts = of(&layout);
            assert!(starts.windows(2).all(|w| w[0] <= w[1]), "{starts:?}");
            assert_eq!(starts[0], 0);
            assert_eq!(
                layout.pages.iter().map(|p| p.objects.len()).sum::<usize>(),
                1
            );
        }
        // One pinned where the paragraph goes on shows on that page.
        let last = u32::try_from("words of text that wrap ".len() * 40).unwrap();
        let mut editor = desk_model::Editor::new(pinned(wrap, last, 0.0, 20.0));
        editor
            .edit("Setup", |edit| edit.set_page_setup(setup(250.0)))
            .unwrap();
        let layout = paginate(editor.document(), &mut system);
        let on: Vec<usize> = (layout.pages.iter().enumerate())
            .filter(|(_, p)| !p.objects.is_empty())
            .map(|(i, _)| i)
            .collect();
        let end = layout.pages.iter().rposition(|p| !p.lines.is_empty());
        assert_eq!(on, [end.unwrap()], "{wrap:?}");
        assert!(end > Some(0));
        let lines = &layout.pages[on[0]].lines;
        let object = &layout.pages[on[0]].objects[0];
        let line = lines.iter().rfind(|l| l.paragraph == 1).unwrap();
        assert!((object.y - line.top() - 20.0).abs() < 0.1, "{wrap:?}");
    }
}

#[test]
fn b313_a_pin_left_at_the_start_keeps_the_object_at_its_line() {
    // As when the text before the pin goes: 10 points under the first line's
    // top, where it was 10 under that of the line of the pin.
    let mut system = TextSystem::new();
    let layout = paginate(&pinned(desk_model::Wrap::Both, 0, 30.0, 10.0), &mut system);
    let page = &layout.pages[0];
    let first = page.lines.iter().find(|l| l.paragraph == 1).unwrap();
    assert!((page.objects[0].y - first.top() - 10.0).abs() < 0.01);
}

#[test]
fn obj_01_objects_move_with_their_paragraph() {
    let mut system = TextSystem::new();
    let layout = paginate(&with_object(desk_model::Wrap::Both, Some(1)), &mut system);
    let page = &layout.pages[0];
    let object = &page.objects[0];
    assert_eq!(object.paragraph, Some(1));
    let first = page.lines.iter().find(|l| l.paragraph == 1).unwrap();
    assert!((object.y - (first.top() + 10.0)).abs() < 0.01);
    // Its own paragraph goes around it.
    let lines = beside(&layout, object.y, object.y + object.height);
    assert!(
        lines.iter().all(|&(a, b)| b <= 100.5 || a >= 169.5),
        "{lines:?}"
    );
}

/// A document with a text box of many words, as the text box asks.
fn with_text_box(
    columns: desk_model::Columns,
    vertical: desk_model::VerticalAlignment,
    words: usize,
) -> Document {
    use desk_model::{Frame, Object, ObjectKind, ParaAttrs, Paragraph, Run, TextBox};
    let mut document = Document::new_word_processing();
    document
        .transact("Box", |edit| {
            let style = edit.document().styles().default_paragraph();
            let text = vec!["word"; words].join(" ");
            let paragraph = Paragraph::from_runs(
                edit.new_id(),
                style,
                ParaAttrs::default(),
                [Run::new(&text)],
            )?;
            let mut text = TextBox::new(std::sync::Arc::from([paragraph]), Length::from_points(5));
            text.columns = columns;
            text.vertical = vertical;
            let id = edit.new_id();
            let mut object = Object::new(
                id,
                ObjectKind::TextBox(text),
                Frame::from_pt(100.0, 100.0, 300.0, 200.0),
            );
            object.wrap = desk_model::Wrap::Through;
            edit.add_object(object)
        })
        .unwrap();
    document
}

/// Two columns as wide as each other.
fn two() -> Columns {
    Columns::equal(2, Columns::DEFAULT_GAP)
}

#[test]
fn obj_13_obj_16_fmt_13_fmt_19_text_boxes_flow_through_columns_and_sit_where_asked() {
    use desk_model::VerticalAlignment;
    let mut system = TextSystem::new();
    // Enough text to fill one column and go on in the next.
    let layout = paginate(
        &with_text_box(two(), VerticalAlignment::Top, 150),
        &mut system,
    );
    let lines = &layout.pages[0].objects[0].lines;
    let lefts: Vec<f32> = lines.iter().map(|l| l.origin.0).collect();
    // Two columns of (290 - 14.5) / 2 = 137.75 points, 152.25 apart.
    assert!(
        lefts.contains(&105.0) && lefts.contains(&257.25),
        "{lefts:?}"
    );
    let second = lines.iter().find(|l| l.origin.0 == 257.25).unwrap();
    assert!((second.top() - 105.0).abs() < 0.01);
    assert!(
        lines
            .iter()
            .all(|l| l.bottom() <= 295.01 || l.origin.0 == 257.25)
    );
    // From the column at the right (PXV-60).
    let from_right = Columns {
        reversed: true,
        ..two()
    };
    let layout = paginate(
        &with_text_box(from_right, VerticalAlignment::Top, 150),
        &mut system,
    );
    let lines = &layout.pages[0].objects[0].lines;
    assert_eq!((lines[0].origin.0, lines[0].top()), (257.25, 105.0));
    assert_eq!(lines.last().unwrap().origin.0, 105.0);
    // A short text in the middle and at the bottom of the box.
    let top = paginate(
        &with_text_box(Columns::ONE, VerticalAlignment::Top, 3),
        &mut system,
    );
    let line = &top.pages[0].objects[0].lines[0];
    assert!((line.top() - 105.0).abs() < 0.01);
    // Pages centers the text from the top of its first line to the
    // baseline of its last (FMT-19).
    let block = line.baseline() - line.top();
    let middle = paginate(
        &with_text_box(Columns::ONE, VerticalAlignment::Middle, 3),
        &mut system,
    );
    let line = &middle.pages[0].objects[0].lines[0];
    assert!((line.top() - (105.0 + (190.0 - block) / 2.0)).abs() < 0.01);
    let bottom = paginate(
        &with_text_box(Columns::ONE, VerticalAlignment::Bottom, 3),
        &mut system,
    );
    let line = &bottom.pages[0].objects[0].lines[0];
    assert!((line.bottom() - 295.0).abs() < 0.01);
}

/// B-125-text-panes AC-14 (T140, S090): the text of a box, of a header and
/// of a note has the lines and the background of its paragraphs, which take
/// the same space as in the body.
#[test]
fn fmt_21_text_out_of_the_body_has_its_borders() {
    use desk_model::{
        BorderSides, CharAttrs, FIELD_CHARACTER, Field, MarginKind, MarginPages, MarginPlace, Note,
        ParaAttrs, ParaBorder, Paragraph, Run,
    };
    // A paragraph with nothing around it, one with a border, and another.
    let text = |edit: &mut desk_model::Edit, sides: BorderSides| {
        let style = edit.document().styles().default_paragraph();
        [BorderSides::NONE, sides, BorderSides::NONE].map(|sides| {
            let attrs = ParaAttrs {
                border: Some(ParaBorder {
                    sides,
                    width: Length::from_points(2),
                    offset: Length::from_points(4),
                    ..ParaBorder::default()
                }),
                ..ParaAttrs::default()
            };
            Paragraph::from_runs(edit.new_id(), style, attrs, [Run::new("Text")]).unwrap()
        })
    };
    let mut system = TextSystem::new();
    // The lines of the three paragraphs in each place.
    let mut laid = |sides: BorderSides| {
        let mut document = with_text_box(Columns::ONE, desk_model::VerticalAlignment::Top, 1);
        let mut boxed = document.objects().iter().next().unwrap().clone();
        document
            .transact("Lines", |edit| {
                boxed.text_box_mut().unwrap().paragraphs = text(edit, sides).into();
                edit.replace_object(boxed)?;
                let header = MarginPlace::new(MarginKind::Header, MarginPages::Default);
                let own = text(edit, sides);
                edit.set_header_footer(header, own.to_vec())?;
                let start = edit.document().start();
                let end = edit.insert_text(start, &FIELD_CHARACTER.to_string())?;
                let note = edit.new_id();
                let mark = CharAttrs {
                    field: Some(Some(Field::NoteMark { note })),
                    ..CharAttrs::default()
                };
                edit.set_character_attrs(start, end, &mark)?;
                let paragraphs = text(edit, sides).into();
                let mark = None;
                edit.set_note(
                    note,
                    Some(Note {
                        id: note,
                        mark,
                        paragraphs,
                    }),
                )
            })
            .unwrap();
        let mut page = paginate(&document, &mut system).pages.remove(0);
        let boxed = page.objects.remove(0).lines;
        [boxed, page.margin_lines, page.note_lines]
    };
    let plain = laid(BorderSides::NONE);
    let around = laid(BorderSides::AROUND);
    for (plain, around) in plain.iter().zip(&around) {
        assert_eq!((plain.len(), around.len()), (3, 3));
        let blocks =
            |lines: &[PlacedLine]| PlacedBlock::of_lines(&lines.iter().collect::<Vec<_>>());
        assert!(blocks(plain).is_empty());
        let blocks = blocks(around);
        let [block] = &blocks[..] else {
            panic!("{blocks:?}")
        };
        assert!(block.first && block.last);
        // Six points above the text and as many below it.
        let near = |a: f32, b: f32| assert!((a - b).abs() < 0.01, "{a} is not {b}");
        let apart = |lines: &[PlacedLine], n: usize| lines[n + 1].top() - lines[n].bottom();
        near(apart(around, 0), apart(plain, 0) + 6.0);
        near(apart(around, 1), apart(plain, 1) + 6.0);
        near(block.text_top - block.top, 6.0);
        near(block.bottom - block.text_bottom, 6.0);
        near(block.text_top, around[1].top());
        near(block.left, around[1].origin.0);
        near(block.right - block.left, around[1].line.width);
    }
}

#[test]
fn obj_15_text_goes_on_in_linked_boxes() {
    let mut system = TextSystem::new();
    let mut document = with_text_box(Columns::ONE, desk_model::VerticalAlignment::Top, 150);
    let first = document.objects().iter().next().unwrap().id;
    document
        .transact("Link", |edit| {
            let style = edit.document().styles().default_paragraph();
            let empty = desk_model::Paragraph::new(edit.new_id(), style);
            let id = edit.new_id();
            let mut object = desk_model::Object::new(
                id,
                desk_model::ObjectKind::TextBox(desk_model::TextBox::new(
                    Arc::from([empty]),
                    Length::from_points(5),
                )),
                desk_model::Frame::from_pt(100.0, 400.0, 300.0, 200.0),
            );
            object.wrap = desk_model::Wrap::Through;
            edit.add_object(object)?;
            edit.link_text_box(first, id)
        })
        .unwrap();
    let layout = paginate(&document, &mut system);
    let objects = &layout.pages[0].objects;
    let (one, two) = (&objects[0].lines, &objects[1].lines);
    assert!(!one.is_empty() && !two.is_empty());
    // The first box is full, and the second goes on from its top with the
    // lines that follow.
    assert!(one.iter().all(|l| l.bottom() <= 295.01));
    assert!((two[0].top() - 405.0).abs() < 0.01);
    assert_eq!(two[0].paragraph, 0);
    assert_eq!(two[0].index, one.last().unwrap().index + 1);
}

#[test]
fn obj_12_fmt_13_text_sits_in_the_middle_of_a_shape_on_the_left() {
    use desk_model::{Frame, Object, ParaAttrs, Paragraph, Run, TextBox};
    let mut system = TextSystem::new();
    let mut document = Document::new_word_processing();
    document
        .transact("Oval", |edit| {
            let style = edit.document().styles().default_paragraph();
            let paragraph =
                Paragraph::from_runs(edit.new_id(), style, ParaAttrs::default(), [Run::new("Hi")])?;
            let id = edit.new_id();
            let mut object = Object::new(
                id,
                desk_model::Shape::Ellipse.into(),
                Frame::from_pt(100.0, 100.0, 200.0, 100.0),
            );
            object.text = Some(TextBox::in_shape(Arc::from([paragraph])));
            object.wrap = desk_model::Wrap::Through;
            edit.add_object(object)
        })
        .unwrap();
    let layout = paginate(&document, &mut system);
    let lines = &layout.pages[0].objects[0].lines;
    assert_eq!(lines.len(), 1);
    // In the middle of the oval from top to bottom, to the point below,
    // and on the left of the chord of the oval across the top of the line,
    // inside its padding.
    let line = &lines[0];
    let middle = (line.top() + line.bottom()) / 2.0;
    assert!((149.0..=150.0).contains(&middle), "{middle}");
    let dy = (line.top() - 150.0) / 50.0;
    let chord_left = 200.0 - 100.0 * (1.0 - dy * dy).sqrt();
    let left = line.origin.0 + line.line.x;
    assert!(
        left >= chord_left && left < chord_left + 12.0,
        "{left} {chord_left}"
    );
}

/// B-125-text-panes AC-21 (T142): the text of a shape goes through its
/// columns, each inside the outline, and what does not fit does not show.
#[test]
fn t142_the_text_of_an_oval_goes_through_its_columns() {
    use desk_model::{Frame, Object, ParaAttrs, Paragraph, Run, TextBox};
    let mut system = TextSystem::new();
    let mut lay_out = |words: usize| {
        let mut document = Document::new_word_processing();
        document
            .transact("Oval", |edit| {
                let style = edit.document().styles().default_paragraph();
                let runs = [Run::new(&"word ".repeat(words))];
                let paragraph =
                    Paragraph::from_runs(edit.new_id(), style, ParaAttrs::default(), runs)?;
                let mut text = TextBox::in_shape(Arc::from([paragraph]));
                text.columns = two();
                let mut object = Object::new(
                    edit.new_id(),
                    desk_model::Shape::Ellipse.into(),
                    Frame::from_pt(100.0, 100.0, 400.0, 200.0),
                );
                object.text = Some(text);
                object.wrap = desk_model::Wrap::Through;
                edit.add_object(object)
            })
            .unwrap();
        let layout = paginate(&document, &mut system);
        layout.pages[0].objects[0].lines.clone()
    };
    for words in [70, 400] {
        let lines = lay_out(words);
        let left_of = |l: &desk_layout::PlacedLine| l.origin.0 + l.line.x;
        let (first, second): (Vec<_>, Vec<_>) = lines.iter().partition(|l| left_of(l) < 300.0);
        assert!(!first.is_empty() && !second.is_empty(), "{words}");
        for line in &lines {
            let (left, right) = (left_of(line), left_of(line) + line.line.width);
            // Its column, and the oval at the top and at the bottom of it.
            assert!(right <= 300.0 || left >= 300.0, "{left} {right}");
            for y in [line.top(), line.bottom()] {
                let half = 200.0 * (1.0 - ((y - 200.0) / 100.0).powi(2)).max(0.0).sqrt();
                assert!(left >= 299.5 - half && right <= 300.5 + half + 4.0, "{y}");
            }
        }
        let bottom = first.iter().map(|l| l.bottom()).fold(0.0, f32::max);
        assert!(words == 70 || bottom > 250.0, "{bottom}");
        assert!(second[0].top() < 150.0, "{}", second[0].top());
    }
}

#[test]
fn obj_01_an_object_in_the_text_stands_on_its_line() {
    use desk_model::{Frame, Object, Position};
    let mut system = TextSystem::new();
    let mut document = Document::new_word_processing();
    let id = document
        .transact("Inline", |edit| {
            let start = edit.document().start();
            let at = edit.insert_text(start, "Before after")?;
            let object = Object::new(
                edit.new_id(),
                desk_model::Shape::Rectangle.into(),
                Frame::from_pt(0.0, 0.0, 60.0, 50.0),
            );
            let id = object.id;
            edit.insert_object_in_text(Position::new(at.paragraph, 7), object)?;
            Ok(id)
        })
        .unwrap()
        .0;
    let layout = paginate(&document, &mut system);
    let page = &layout.pages[0];
    assert_eq!(page.objects.len(), 1);
    let placed = &page.objects[0];
    assert_eq!(placed.object.id, id);
    let line = &page.lines[0];
    // Where the mark is, on the baseline of the line, which is as tall
    // as the object.
    assert!((placed.x - (line.origin.0 + line.line.caret_x(7))).abs() < 0.01);
    assert!((placed.y + placed.height - line.baseline()).abs() < 0.01);
    assert!(line.line.baseline - line.line.top >= 50.0 - 0.01);
    assert_eq!(layout.pages[0].lines.len(), 1);
}

#[test]
fn obj_17_what_floats_is_over_an_object_in_the_text() {
    use desk_model::{Frame, Object, ObjectKind, ParaAttrs, Paragraph, Position, Run, TextBox};
    let mut system = TextSystem::new();
    let mut document = Document::new_word_processing();
    let (in_text, over) = document
        .transact("Inline", |edit| {
            let start = edit.document().start();
            let body = edit.document().paragraph(start.paragraph)?.style();
            let frame = Frame::from_pt(72.0, 72.0, 90.0, 60.0);
            let shape = || ObjectKind::Shape(desk_model::Shape::Rectangle);
            let words = Paragraph::from_runs(
                edit.new_id(),
                body,
                ParaAttrs::default(),
                [Run::new("Text")],
            )?;
            let inside = TextBox::new([words].into(), Length::ZERO);
            let floats = Object::new(edit.new_id(), ObjectKind::TextBox(inside), frame);
            let in_text = Object::new(edit.new_id(), shape(), frame);
            let ids = (in_text.id, floats.id);
            edit.add_object(floats)?;
            edit.insert_object_in_text(Position::new(start.paragraph, 0), in_text)?;
            Ok(ids)
        })
        .unwrap()
        .0;
    let layout = paginate(&document, &mut system);
    let page = &layout.pages[0];
    let ids: Vec<_> = page.objects.iter().map(|o| o.object.id).collect();
    assert_eq!(ids, [in_text, over]);
    // Its text does not make way for the object under it.
    let line = &page.objects[1].lines[0];
    assert!((line.origin.0 + line.line.x - 72.0).abs() < 0.01);
}

#[test]
fn b124_equations_ac9_an_equation_shares_the_baseline_of_its_line() {
    use desk_model::{Equation, Frame, Object, ObjectKind, Position};
    let mut system = TextSystem::new();
    let mut document = Document::new_word_processing();
    let mathml = "<math><mfrac><mi>a</mi><mi>b</mi></mfrac></math>";
    let equation = Equation::from_mathml(mathml);
    let laid = desk_layout::lay_out_equation(&document, &equation, &mut system).drawing;
    // At twice the size, in a frame that is higher than it needs.
    let (w, h) = (laid.width * 2.0, laid.height * 2.0);
    document
        .transact("Inline", |edit| {
            let start = edit.document().start();
            let at = edit.insert_text(start, "Before after")?;
            let object = Object::new(
                edit.new_id(),
                ObjectKind::Equation(equation.into()),
                Frame::from_pt(0.0, 0.0, f64::from(w), f64::from(h + 6.0)),
            );
            edit.insert_object_in_text(Position::new(at.paragraph, 7), object)?;
            Ok(())
        })
        .unwrap();
    let page = &paginate(&document, &mut system).pages[0];
    let (placed, line) = (&page.objects[0], &page.lines[0]);
    let baseline = placed.y + 3.0 + laid.baseline * 2.0;
    assert!((baseline - line.baseline()).abs() < 0.01);
    assert!(placed.y + placed.height > line.baseline() + 5.0);
    // The line holds all of it.
    assert!(line.top() <= placed.y + 0.01);
    assert!(line.bottom() >= placed.y + placed.height - 0.01);
}

#[test]
fn int_05_master_objects_show_on_every_page_of_their_section_behind_the_text() {
    use desk_model::{
        Anchor, Editor, Frame, Object, ObjectKind, ParaAttrs, Position, Section, Shape,
    };
    let mut editor = Editor::new(Document::new_word_processing());
    let start = editor.document().start();
    let (second, ids) = editor
        .edit("Setup", |edit| {
            edit.set_page_setup(setup(400.0))?;
            let at = edit.insert_text(start, &"words of text that wrap ".repeat(120))?;
            let at = edit.split_paragraph(at)?;
            edit.insert_text(at, "The second section.")?;
            edit.set_paragraph_attrs(
                Position::new(at.paragraph, 0),
                Position::new(at.paragraph, 0),
                &ParaAttrs {
                    start: Some(Some(Arc::new(Start::Section(
                        Section {
                            own_margins: true,
                            ..Section::default()
                        },
                        Layout::default(),
                    )))),
                    ..ParaAttrs::default()
                },
            )?;
            let second = edit.document().body().get(1).unwrap().id();
            let mut ids = Vec::new();
            for section in [None, Some(second)] {
                let mut object = Object::new(
                    edit.new_id(),
                    ObjectKind::Shape(Shape::Rectangle),
                    Frame::from_pt(100.0, 60.0, 200.0, 200.0),
                );
                object.anchor = Anchor::Master(section, desk_model::MarginPages::Default);
                ids.push(object.id);
                edit.add_object(object)?;
            }
            Ok((second, ids))
        })
        .unwrap();
    let mut system = TextSystem::new();
    let layout = paginate(editor.document(), &mut system);
    assert!(layout.pages.len() >= 3, "{}", layout.pages.len());
    let last = layout.pages.len() - 1;
    for (index, page) in layout.pages.iter().enumerate() {
        let shown: Vec<_> = page.objects.iter().map(|o| o.object.id).collect();
        let expected = if index == last { ids[1] } else { ids[0] };
        assert_eq!(shown, [expected], "page {index}");
        assert_eq!(
            layout.section_margins[page.section],
            (index == last).then_some(second)
        );
    }
    // The text does not go around them: it is laid out as without them.
    let mut bare = editor.document().clone();
    let mut edit = Editor::new(bare.clone());
    edit.edit("Remove", |e| {
        for id in &ids {
            e.remove_object(*id)?;
        }
        Ok(())
    })
    .unwrap();
    bare = edit.document().clone();
    let without = paginate(&bare, &mut system);
    let lines = |l: &DocumentLayout| -> Vec<(f32, f32, f32)> {
        l.pages[0]
            .lines
            .iter()
            .map(|l| (l.origin.0 + l.line.x, l.origin.1, l.line.advance))
            .collect()
    };
    assert_eq!(lines(&layout), lines(&without));
}

#[test]
fn est_19_the_first_page_and_the_left_pages_have_masters_of_their_own() {
    use desk_model::{Anchor, Editor, Frame, MarginPages, Object, ObjectKind, Section, Shape};
    let mut editor = Editor::new(Document::new_word_processing());
    let start = editor.document().start();
    let ids = editor
        .edit("Setup", |edit| {
            edit.set_page_setup(PageSetup {
                section: Section {
                    first_page_different: true,
                    left_right_different: true,
                    ..Section::default()
                },
                ..setup(400.0)
            })?;
            edit.insert_text(start, &"words of text that wrap ".repeat(250))?;
            let mut ids = Vec::new();
            for pages in [MarginPages::Default, MarginPages::First, MarginPages::Left] {
                let mut object = Object::new(
                    edit.new_id(),
                    ObjectKind::Shape(Shape::Rectangle),
                    Frame::from_pt(100.0, 60.0, 50.0, 50.0),
                );
                object.anchor = Anchor::Master(None, pages);
                ids.push(object.id);
                edit.add_object(object)?;
            }
            Ok(ids)
        })
        .unwrap();
    let layout = paginate(editor.document(), &mut TextSystem::new());
    assert!(layout.pages.len() >= 4, "{}", layout.pages.len());
    for (index, page) in layout.pages.iter().enumerate() {
        let shown: Vec<_> = page.objects.iter().map(|o| o.object.id).collect();
        // The first page, then left and right pages in turn.
        let expected = match index {
            0 => ids[1],
            i if i % 2 == 1 => ids[2],
            _ => ids[0],
        };
        assert_eq!(shown, [expected], "page {index}");
    }
}

/// The page number and the page count in a text box, in its caption and in
/// a box inside a group are those of the page that they are on (T147).
#[test]
fn t147_the_fields_of_an_object_show_its_page() {
    use desk_model::{
        Anchor, Caption, Captions, CharAttrs, Editor, Field, Frame, Object, ObjectKind, ParaAttrs,
        Paragraph, Run, TextBox,
    };
    let mut editor = Editor::new(Document::new_page_layout());
    editor
        .edit("Pages", |edit| {
            let mut setup = *edit.document().page_setup();
            setup.layout_pages = Some(3);
            edit.set_page_setup(setup)?;
            let style = edit.document().styles().default_paragraph();
            let mut text = || {
                let field = |field| CharAttrs {
                    field: Some(Some(field)),
                    ..CharAttrs::default()
                };
                let runs = [
                    Run::with_attrs("\u{fffc}", None, field(Field::PAGE_NUMBER)),
                    Run::new(" of "),
                    Run::with_attrs("\u{fffc}", None, field(Field::PAGE_COUNT)),
                ];
                Paragraph::from_runs(edit.new_id(), style, ParaAttrs::default(), runs)
                    .map(|paragraph| -> Arc<[Paragraph]> { Arc::from([paragraph]) })
            };
            let (own, caption, inside) = (text()?, text()?, text()?);
            let frame = Frame::from_pt(100.0, 100.0, 200.0, 60.0);
            let text_box = |text| ObjectKind::TextBox(TextBox::new(text, Length::from_points(5)));
            let mut object = Object::new(edit.new_id(), text_box(own), frame);
            object.anchor = Anchor::Page(1);
            object.captions = Some(Arc::new(Captions {
                caption: Caption {
                    shown: true,
                    paragraphs: caption,
                },
                ..Captions::default()
            }));
            edit.add_object(object)?;
            let member = Object::new(edit.new_id(), text_box(inside), frame);
            let mut group = Object::new(edit.new_id(), ObjectKind::Group([member].into()), frame);
            group.anchor = Anchor::Page(1);
            edit.add_object(group)
        })
        .unwrap();
    let layout = paginate(editor.document(), &mut TextSystem::new());
    let [first, group] = &layout.pages[1].objects[..] else {
        panic!("two objects on the second page");
    };
    for lines in [&first.lines, &first.caption, &group.children[0].lines] {
        let runs = lines.iter().flat_map(|line| &line.line.runs);
        let text: String = runs.map(|run| run.text.as_str()).collect();
        assert_eq!(text, "2 of 3");
    }
}

#[test]
fn int_03_a_page_layout_document_has_its_pages_and_no_body_text() {
    use desk_model::{Anchor, Editor, Frame, Object, ObjectKind, Shape};
    let mut editor = Editor::new(Document::new_page_layout());
    let ids = editor
        .edit("Pages", |edit| {
            let mut setup = *edit.document().page_setup();
            setup.layout_pages = Some(3);
            edit.set_page_setup(setup)?;
            let mut ids = Vec::new();
            // The last is on a page past the last, and goes on the last.
            for page in [0, 2, 7] {
                let mut object = Object::new(
                    edit.new_id(),
                    ObjectKind::Shape(Shape::Rectangle),
                    Frame::from_pt(100.0, 100.0, 80.0, 60.0),
                );
                object.anchor = Anchor::Page(page);
                ids.push(object.id);
                edit.add_object(object)?;
            }
            Ok(ids)
        })
        .unwrap();
    let mut system = TextSystem::new();
    let layout = paginate(editor.document(), &mut system);
    assert_eq!(layout.pages.len(), 3);
    let on: Vec<Vec<_>> = layout
        .pages
        .iter()
        .map(|p| p.objects.iter().map(|o| o.object.id).collect())
        .collect();
    assert_eq!(on, [vec![ids[0]], vec![], vec![ids[1], ids[2]]]);
    assert!(layout.pages.iter().all(|p| p.lines.is_empty()));
    let numbers: Vec<u32> = layout.pages.iter().map(|p| p.number).collect();
    assert_eq!(numbers, [1, 2, 3]);
}

#[test]
fn est_12_an_object_in_the_line_of_a_header_shows_on_every_page() {
    use desk_model::{
        Anchor, CharAttrs, Editor, FIELD_CHARACTER, Field, Frame, MarginKind, MarginPages,
        MarginPlace, Object, ObjectKind, ParaAttrs, Paragraph, Run, Shape,
    };
    let mut editor = Editor::new(Document::new_word_processing());
    let start = editor.document().start();
    let logo = editor
        .edit("Header", |edit| {
            edit.set_page_setup(setup(400.0))?;
            edit.insert_text(start, &"words of text that wrap ".repeat(250))?;
            let logo = edit.new_id();
            let style = edit.document().styles().default_paragraph();
            let mark = FIELD_CHARACTER.to_string();
            let header = Paragraph::from_runs(
                edit.new_id(),
                style,
                ParaAttrs::default(),
                vec![
                    Run::new("Logo "),
                    Run::with_attrs(
                        &mark,
                        None,
                        CharAttrs {
                            field: Some(Some(Field::ObjectMark { object: logo })),
                            ..CharAttrs::default()
                        },
                    ),
                ],
            )?;
            edit.set_header_footer(
                MarginPlace::new(MarginKind::Header, MarginPages::Default),
                vec![header],
            )?;
            let mut object = Object::new(
                logo,
                ObjectKind::Shape(Shape::Rectangle),
                Frame::from_pt(0.0, 0.0, 30.0, 12.0),
            );
            object.anchor = Anchor::InText;
            edit.add_object(object)?;
            Ok(logo)
        })
        .unwrap();
    let layout = paginate(editor.document(), &mut TextSystem::new());
    assert!(layout.pages.len() >= 3, "{}", layout.pages.len());
    for (index, page) in layout.pages.iter().enumerate() {
        let placed: Vec<_> = page
            .objects
            .iter()
            .filter(|o| o.object.id == logo)
            .collect();
        assert_eq!(placed.len(), 1, "page {index}");
        let placed = placed[0];
        // After the word, in the line of the header, above the body.
        let line = &page.margin_lines[0];
        assert!(
            placed.x > line.origin.0 + 20.0,
            "page {index}: {}",
            placed.x
        );
        assert!(placed.y >= line.top() - 0.01, "page {index}: {}", placed.y);
        assert!(placed.y + 12.0 <= line.bottom() + 0.01, "page {index}");
        assert!(line.bottom() <= page.lines[0].top() + 0.01, "page {index}");
    }
}

#[test]
fn est_07_est_13_a_note_in_the_second_column_takes_room_from_the_first() {
    use desk_model::{CharAttrs, Editor, FIELD_CHARACTER, Field, Note, ParaAttrs, Paragraph, Run};
    let mut system = TextSystem::new();
    let h = line_height(&mut system);
    let mut editor = Editor::new(Document::new_word_processing());
    let start = editor.document().start();
    editor
        .edit("Setup", |edit| {
            let mut page = setup(h * 10.0 + 1.0);
            page.layout = columns(2);
            edit.set_page_setup(page)?;
            // Ten lines fill the first column; the mark is in the second.
            let text = ["line"; 10].join(&LINE_BREAK.to_string());
            let at = edit.insert_text(start, &text)?;
            let at = edit.split_paragraph(at)?;
            let at = edit.insert_text(at, "Text")?;
            let note = edit.new_id();
            let after = edit.insert_text(at, &FIELD_CHARACTER.to_string())?;
            let mark = CharAttrs {
                field: Some(Some(Field::NoteMark { note })),
                ..CharAttrs::default()
            };
            edit.set_character_attrs(at, after, &mark)?;
            let body = edit.document().styles().default_paragraph();
            let text = ["note"; 2].join(&LINE_BREAK.to_string());
            let id = edit.new_id();
            let paragraph =
                Paragraph::from_runs(id, body, ParaAttrs::default(), [Run::new(&text)])?;
            edit.set_note(
                note,
                Some(Note {
                    id: note,
                    mark: None,
                    paragraphs: vec![paragraph].into(),
                }),
            )
        })
        .unwrap();
    let layout = paginate(editor.document(), &mut system);
    let first = &layout.pages[0];
    assert_eq!(first.note_lines.len(), 2);
    let rule = first.note_rule.expect("a rule").1;
    // The note runs across both columns, so the first column ends above
    // it, and its last lines go to the second column.
    let left: Vec<_> = first.lines.iter().filter(|l| l.origin.0 < 100.0).collect();
    assert!(left.len() < 10, "{}", left.len());
    for line in &left {
        assert!(line.origin.1 + line.line.top + line.line.height <= rule + 0.5);
    }
    assert!(first.lines.iter().any(|l| l.paragraph == 1));
}

#[test]
fn pxv_12_balanced_columns_end_at_the_same_height() {
    let mut system = TextSystem::new();
    let balanced = Layout {
        balanced: true,
        ..columns(2)
    };
    // Six lines in two balanced columns, followed by a layout of one
    // column: three lines in each, and the next layout below them.
    let texts = [
        para(1, ParaFormat::default()),
        para(6, starting(Start::Layout(balanced))),
        para(1, starting(Start::Layout(Layout::default()))),
    ];
    let layout = paginate_texts(setup(500.0), &texts, &mut system);
    assert_eq!(layout.pages.len(), 1);
    let lines = &layout.pages[0].lines;
    let left: Vec<_> = lines
        .iter()
        .filter(|l| l.paragraph == 1 && l.origin.0 == 50.0)
        .collect();
    let right: Vec<_> = lines
        .iter()
        .filter(|l| l.paragraph == 1 && l.origin.0 == 155.0)
        .collect();
    assert_eq!((left.len(), right.len()), (3, 3));
    assert_eq!(left[0].top(), right[0].top());
    let next = lines.iter().find(|l| l.paragraph == 2).unwrap();
    assert!((next.top() - left[2].bottom()).abs() < 0.01);
    // Unbalanced, the same columns fill down the page.
    let texts = [
        para(1, ParaFormat::default()),
        para(6, starting(Start::Layout(columns(2)))),
        para(1, starting(Start::Layout(Layout::default()))),
    ];
    let layout = paginate_texts(setup(500.0), &texts, &mut system);
    let right = layout.pages[0]
        .lines
        .iter()
        .filter(|l| l.paragraph == 1 && l.origin.0 == 155.0)
        .count();
    assert_eq!(right, 0);
}

#[test]
fn est_05_est_13_a_line_fits_a_page_by_the_same_rule_with_footnotes() {
    // Review RV, batch 4: with footnotes, the leading below the last line
    // of a page could stick out of the body, which Pages 15.4 does not let
    // it, and which it did not without them. The first page has no note:
    // a note on the second must not change it.
    use desk_model::{
        CharAttrs, Editor, FIELD_CHARACTER, Field, LineSpacing, Note, ParaAttrs, Paragraph, Run,
    };
    let document = |height: f32, with_note: bool| {
        let mut editor = Editor::new(Document::new_word_processing());
        let start = editor.document().start();
        editor
            .edit("Setup", |edit| {
                edit.set_page_setup(setup(height))?;
                let text = ["line"; 12].join(&LINE_BREAK.to_string());
                let end = edit.insert_text(start, &text)?;
                let spaced = ParaAttrs {
                    line_spacing: Some(LineSpacing::DOUBLE),
                    ..ParaAttrs::default()
                };
                edit.set_paragraph_attrs(start, end, &spaced)?;
                let at = edit.split_paragraph(end)?;
                let broken = ParaAttrs {
                    page_break_before: Some(true),
                    line_spacing: Some(LineSpacing::SINGLE),
                    ..ParaAttrs::default()
                };
                edit.set_paragraph_attrs(at, at, &broken)?;
                let at = edit.insert_text(at, "Text")?;
                if with_note {
                    let note = edit.new_id();
                    let after = edit.insert_text(at, &FIELD_CHARACTER.to_string())?;
                    let mark = CharAttrs {
                        field: Some(Some(Field::NoteMark { note })),
                        ..CharAttrs::default()
                    };
                    edit.set_character_attrs(at, after, &mark)?;
                    let body = edit.document().styles().default_paragraph();
                    let id = edit.new_id();
                    let paragraph =
                        Paragraph::from_runs(id, body, ParaAttrs::default(), [Run::new("note")])?;
                    edit.set_note(
                        note,
                        Some(Note {
                            id: note,
                            mark: None,
                            paragraphs: vec![paragraph].into(),
                        }),
                    )?;
                }
                Ok(())
            })
            .unwrap();
        editor.into_document()
    };
    let mut system = TextSystem::new();
    for height in (100..=200).step_by(2) {
        let height = height as f32;
        let plain = paginate(&document(height, false), &mut system);
        let noted = paginate(&document(height, true), &mut system);
        assert_eq!(
            counts(&plain).first(),
            counts(&noted).first(),
            "body {height}"
        );
    }
}

#[test]
fn est_05_est_13_a_chain_laid_out_again_meets_its_notes_again() {
    // Review RV, batch 4: a chain of paragraphs kept with the next, laid
    // out again in the next column, left the notes it had met where it
    // was first, and a later pass kept their room where they no longer
    // are. Moved by a column break instead, the chain is laid out once:
    // both must give the same pages.
    use desk_model::{CharAttrs, Editor, FIELD_CHARACTER, Field, Note, ParaAttrs, Paragraph, Run};
    let document = |filler: usize, tail: usize, kept: bool| {
        let mut editor = Editor::new(Document::new_word_processing());
        let start = editor.document().start();
        editor
            .edit("Setup", |edit| {
                let mut page = setup(120.0);
                page.layout = columns(2);
                edit.set_page_setup(page)?;
                let text = ["line"; 40][..filler].join(&LINE_BREAK.to_string());
                let at = edit.insert_text(start, &text)?;
                let head = edit.split_paragraph(at)?;
                let at = edit.insert_text(head, "Head")?;
                let attrs = if kept {
                    ParaAttrs {
                        keep_with_next: Some(true),
                        ..ParaAttrs::default()
                    }
                } else {
                    ParaAttrs {
                        column_break_before: Some(true),
                        ..ParaAttrs::default()
                    }
                };
                edit.set_paragraph_attrs(head, head, &attrs)?;
                let body = edit.split_paragraph(at)?;
                let text = ["text"; 40][..tail].join(&LINE_BREAK.to_string());
                let at = edit.insert_text(body, &text)?;
                if kept {
                    let plain = ParaAttrs {
                        keep_with_next: Some(false),
                        ..ParaAttrs::default()
                    };
                    edit.set_paragraph_attrs(body, body, &plain)?;
                }
                let note = edit.new_id();
                let after = edit.insert_text(at, &FIELD_CHARACTER.to_string())?;
                let mark = CharAttrs {
                    field: Some(Some(Field::NoteMark { note })),
                    ..CharAttrs::default()
                };
                edit.set_character_attrs(at, after, &mark)?;
                let style = edit.document().styles().default_paragraph();
                let id = edit.new_id();
                let text = ["note"; 3].join(&LINE_BREAK.to_string());
                let paragraph =
                    Paragraph::from_runs(id, style, ParaAttrs::default(), [Run::new(&text)])?;
                edit.set_note(
                    note,
                    Some(Note {
                        id: note,
                        mark: None,
                        paragraphs: vec![paragraph].into(),
                    }),
                )
            })
            .unwrap();
        editor.into_document()
    };
    let mut system = TextSystem::new();
    let notes = |layout: &DocumentLayout| -> Vec<Vec<usize>> {
        layout
            .pages
            .iter()
            .map(|p| p.note_lines.iter().map(|l| l.index).collect())
            .collect()
    };
    // Where a line is: its page and the left of its column.
    let place = |layout: &DocumentLayout, paragraph: usize, last: bool| {
        let mut found = layout.pages.iter().enumerate().flat_map(|(n, p)| {
            p.lines
                .iter()
                .filter(move |l| l.paragraph == paragraph)
                .map(move |l| (n, l.origin.0 as i32))
        });
        if last { found.last() } else { found.next() }
    };
    let mut moved = 0;
    for filler in 1..20 {
        for tail in 1..30 {
            let kept = paginate(&document(filler, tail, true), &mut system);
            // Only where the chain did move to the next column.
            if place(&kept, 0, true) == place(&kept, 1, false) {
                continue;
            }
            moved += 1;
            let broken = paginate(&document(filler, tail, false), &mut system);
            assert_eq!(counts(&kept), counts(&broken), "{filler} {tail}");
            assert_eq!(notes(&kept), notes(&broken), "{filler} {tail}");
        }
    }
    assert!(moved > 0);
}

/// B-071: in the views of markup without deletions, a paragraph whose
/// break a tracked deletion took shows the next one after it on its line,
/// each with its own places on that line; with the deletions shown, they
/// are paragraphs of their own.
#[test]
fn b_071_a_deleted_break_joins_its_paragraphs_without_deletions() {
    use desk_model::{ChangeKind, Markup, Position};
    let mut document = Document::new_word_processing();
    document
        .transact("Text", |edit| {
            let start = edit.document().start();
            let end = edit.insert_text(start, "one ")?;
            let second = edit.split_paragraph(end)?;
            let end = edit.insert_text(second, "two")?;
            let third = edit.split_paragraph(end)?;
            edit.insert_text(third, "three")?;
            let gone = edit.add_change(ChangeKind::Deletion, "Bo", None)?;
            // The break after "one " and "two" with its break.
            edit.mark_break_change(start.paragraph, Some(gone))?;
            edit.mark_change(second, Position::new(second.paragraph, 3), gone)?;
            edit.mark_break_change(second.paragraph, Some(gone))?;
            Ok(())
        })
        .unwrap();
    let mut system = TextSystem::new();
    let shown = paginate(&document, &mut system);
    let tops: Vec<(usize, f32)> = shown.pages[0]
        .lines
        .iter()
        .map(|l| (l.paragraph, l.top()))
        .collect();
    assert_eq!(tops.len(), 3);
    assert!(tops[1].1 > tops[0].1 && tops[2].1 > tops[1].1);
    document.set_markup(Markup::WithoutDeletions);
    let joined = paginate(&document, &mut system);
    let lines = &joined.pages[0].lines;
    // One line with a part for each paragraph, side by side.
    assert_eq!(
        lines.iter().map(|l| l.paragraph).collect::<Vec<_>>(),
        [0, 1, 2]
    );
    assert!(lines.iter().all(|l| l.top() == lines[0].top()));
    assert!(lines.iter().all(|l| l.index == 0));
    let (one, two, three) = (&lines[0].line, &lines[1].line, &lines[2].line);
    assert_eq!(one.range, 0..4);
    assert_eq!(two.range, 0..3);
    assert_eq!(three.range, 0..5);
    // "two" takes no room, and "three" starts where "one " ends.
    assert_eq!(two.caret_x(0), two.caret_x(3));
    assert_eq!(one.caret_x(4), three.caret_x(0));
    assert!(three.caret_x(5) > three.caret_x(0));
    assert_eq!(three.carets.first().map(|c| c.0), Some(0));
    // The first part draws the glyphs of the line.
    assert!(!one.runs.is_empty() && two.runs.is_empty() && three.runs.is_empty());
}

/// B-071: a joined paragraph that goes on past its first line keeps its
/// own lines after it, numbered from its first.
#[test]
fn b_071_a_joined_paragraph_goes_on_in_lines_of_its_own() {
    use desk_model::{ChangeKind, Markup};
    let mut document = Document::new_word_processing();
    let long = "word ".repeat(60);
    document
        .transact("Text", |edit| {
            let start = edit.document().start();
            let end = edit.insert_text(start, "one ")?;
            let second = edit.split_paragraph(end)?;
            edit.insert_text(second, long.trim_end())?;
            let gone = edit.add_change(ChangeKind::Deletion, "Bo", None)?;
            edit.mark_break_change(start.paragraph, Some(gone))?;
            Ok(())
        })
        .unwrap();
    document.set_markup(Markup::WithoutDeletions);
    let layout = paginate(&document, &mut TextSystem::new());
    let lines = &layout.pages[0].lines;
    assert!(lines.len() >= 3, "{}", lines.len());
    assert_eq!((lines[0].paragraph, lines[0].index), (0, 0));
    assert_eq!(lines[1].top(), lines[0].top());
    for (i, line) in lines[1..].iter().enumerate() {
        assert_eq!((line.paragraph, line.index), (1, i));
    }
    // Its lines follow on from each other, to its end.
    for pair in lines[1..].windows(2) {
        assert_eq!(pair[0].line.range.end, pair[1].line.range.start);
        assert!(pair[1].top() > pair[0].top());
    }
    assert_eq!(lines[1].line.range.start, 0);
    assert_eq!(lines.last().unwrap().line.range.end, long.trim_end().len());
}

/// B-071 review: an object that moves with a paragraph joined to the one
/// before stays on the page, with that one.
#[test]
fn b_071_an_object_of_a_joined_paragraph_stays_on_its_page() {
    use desk_model::{ChangeKind, Markup};
    let mut document = with_object(desk_model::Wrap::Both, Some(1));
    document
        .transact("Delete", |edit| {
            let first = edit.document().start().paragraph;
            let gone = edit.add_change(ChangeKind::Deletion, "Bo", None)?;
            edit.mark_break_change(first, Some(gone))
        })
        .unwrap();
    document.set_markup(Markup::WithoutDeletions);
    let layout = paginate(&document, &mut TextSystem::new());
    let objects: usize = layout.pages.iter().map(|p| p.objects.len()).sum();
    assert_eq!(objects, 1);
    assert_eq!(layout.pages[0].objects[0].paragraph, Some(0));
}

/// B-074: the paragraphs of headers, footers and notes whose deleted
/// breaks do not show join as those of the body do.
#[test]
fn b_074_stories_join_their_paragraphs_without_deletions() {
    use desk_model::{
        ChangeKind, CharAttrs, FIELD_CHARACTER, Field, Markup, Note, Paragraph, Position,
    };
    let mut document = Document::new_word_processing();
    let note = document.new_id();
    document
        .transact("Text", |edit| {
            let start = edit.document().start();
            let end = edit.insert_text(start, "one ")?;
            let second = edit.split_paragraph(end)?;
            let end = edit.insert_text(second, "two")?;
            let third = edit.split_paragraph(end)?;
            edit.insert_text(third, "three")?;
            let gone = edit.add_change(ChangeKind::Deletion, "Bo", None)?;
            edit.mark_break_change(start.paragraph, Some(gone))?;
            edit.mark_change(second, Position::new(second.paragraph, 3), gone)?;
            edit.mark_break_change(second.paragraph, Some(gone))?;
            // A note with the same paragraphs, after "three".
            let body: Vec<Paragraph> = edit.document().body().iter().cloned().collect();
            let mut paragraphs = Vec::new();
            for p in body {
                paragraphs.push(Paragraph::from_runs(
                    edit.new_id(),
                    p.style(),
                    p.attrs().clone(),
                    p.runs().cloned().collect::<Vec<_>>(),
                )?);
            }
            let end = Position::new(third.paragraph, 5);
            let after = edit.insert_text(end, &FIELD_CHARACTER.to_string())?;
            let mark = CharAttrs {
                field: Some(Some(Field::NoteMark { note })),
                ..CharAttrs::default()
            };
            edit.set_character_attrs(end, after, &mark)?;
            edit.set_note(
                note,
                Some(Note {
                    id: note,
                    mark: None,
                    paragraphs: paragraphs.into(),
                }),
            )
        })
        .unwrap();
    document.set_markup(Markup::WithoutDeletions);
    let mut system = TextSystem::new();
    let layout = paginate(&document, &mut system);
    // The note: a part of a line for each of its paragraphs, side by side.
    let page = &layout.pages[0];
    assert_eq!(page.note_parts, [0, 1, 2]);
    assert!(
        page.note_lines
            .iter()
            .all(|l| l.top() == page.note_lines[0].top() && l.paragraph == 0 && l.index == 0)
    );
    let ranges: Vec<_> = page
        .note_lines
        .iter()
        .map(|l| l.line.range.clone())
        .collect();
    assert_eq!(ranges, [0..4, 0..3, 0..5]);
    // A header with the paragraphs of the body.
    let paragraphs: Vec<Paragraph> = document.body().iter().cloned().collect();
    let lines = desk_layout::margin_lines(
        &document,
        &layout,
        0,
        desk_model::MarginPlace::new(
            desk_model::MarginKind::Header,
            desk_model::MarginPages::Default,
        ),
        &paragraphs,
        &mut system,
    );
    assert_eq!(
        lines.iter().map(|l| l.paragraph).collect::<Vec<_>>(),
        [0, 1, 2]
    );
    assert!(lines.iter().all(|l| l.top() == lines[0].top()));
    let ranges: Vec<_> = lines.iter().map(|l| l.line.range.clone()).collect();
    // "three" ends with the mark of the note.
    assert_eq!(ranges, [0..4, 0..3, 0..paragraphs[2].len()]);
    // A text box with them.
    let mut boxed = with_text_box(Columns::ONE, desk_model::VerticalAlignment::Top, 1);
    boxed
        .transact("Text", |edit| {
            let gone = edit.add_change(ChangeKind::Deletion, "Bo", None)?;
            let mut texts = Vec::new();
            for (i, text) in ["one ", "two", "three"].into_iter().enumerate() {
                let mut attrs = desk_model::ParaAttrs::default();
                if i < 2 {
                    attrs.break_change = Some(Some(gone));
                }
                let mut run = desk_model::Run::new(text);
                if i == 1 {
                    run.attrs.change = Some(Some(gone));
                }
                let style = edit.document().styles().default_paragraph();
                texts.push(Paragraph::from_runs(edit.new_id(), style, attrs, [run])?);
            }
            let id = edit.document().objects().iter().next().unwrap().id;
            edit.set_story(desk_model::Story::TextBox(id), texts)
        })
        .unwrap();
    boxed.set_markup(Markup::WithoutDeletions);
    let layout = paginate(&boxed, &mut system);
    let lines = &layout.pages[0].objects[0].lines;
    assert_eq!(
        lines.iter().map(|l| l.paragraph).collect::<Vec<_>>(),
        [0, 1, 2]
    );
    assert!(lines.iter().all(|l| l.top() == lines[0].top()));
}

#[test]
fn w096_a_header_has_three_fields_side_by_side() {
    use desk_model::{
        Editor, MarginField, MarginKind, MarginPages, MarginPlace, ParaAttrs, Paragraph, Run,
    };
    let mut system = TextSystem::new();
    // The left field alone is the free header of Pages '09, as wide as
    // the text.
    let document = with_headers(&["Text"], "Left", &[]);
    let layout = paginate(&document, &mut system);
    let free = &layout.pages[0];
    assert_eq!(free.margin_lines.len(), 1);
    assert_eq!(free.margin_lines[0].origin.0, 50.0);
    let free_top = free.body.0;
    // A centre and a tall right field split it in thirds of the 200pt of
    // the text, and the tallest pushes the body down.
    let mut editor = Editor::new(document);
    let header = MarginPlace::new(MarginKind::Header, MarginPages::Default);
    editor
        .edit("Fields", |edit| {
            let body = edit.document().styles().default_paragraph();
            for (field, text) in [
                (MarginField::Centre, "Mid".to_owned()),
                (MarginField::Right, ["1"; 4].join(&LINE_BREAK.to_string())),
            ] {
                let id = edit.new_id();
                let paragraph =
                    Paragraph::from_runs(id, body, ParaAttrs::default(), [Run::new(&text)])?;
                edit.set_header_footer(header.with_field(field), vec![paragraph])?;
            }
            Ok(())
        })
        .unwrap();
    let layout = paginate(editor.document(), &mut system);
    let page = &layout.pages[0];
    let at = |field| {
        page.margin_lines
            .iter()
            .zip(&page.margin_places)
            .filter(|(_, p)| **p == header.with_field(field))
            .map(|(l, _)| l.origin.0)
            .collect::<Vec<_>>()
    };
    assert_eq!(at(MarginField::Left), [50.0]);
    let third = 200.0 / 3.0;
    assert_eq!(at(MarginField::Centre), [50.0 + third]);
    assert_eq!(at(MarginField::Right), [50.0 + 2.0 * third; 4]);
    assert!(page.body.0 > free_top, "{} {free_top}", page.body.0);
    assert_eq!(desk_layout::field_span(header, false, 200.0), (0.0, 200.0));
    assert_eq!(
        desk_layout::field_span(header.with_field(MarginField::Right), false, 300.0),
        (200.0, 100.0)
    );
}

#[test]
fn w098_each_page_has_the_background_of_its_section() {
    use desk_model::{Editor, Fill, Rgba};
    let mut system = TextSystem::new();
    // Three paragraphs, the second starting a section on a new page.
    let document = with_headers(&["One", "Two", "Three"], "Head", &[(1, false, None)]);
    let mut editor = Editor::new(document);
    let blue = Fill::Color(Rgba::rgb(0, 0, 255));
    editor
        .edit("Background", |edit| {
            let key = edit.document().section_key(1);
            assert!(key.is_some());
            edit.set_section_background(key, Some(blue.clone()))
        })
        .unwrap();
    let layout = paginate(editor.document(), &mut system);
    assert!(layout.pages.len() >= 2);
    assert_eq!(layout.pages[0].background, None);
    assert_eq!(layout.pages.last().unwrap().background, Some(blue.clone()));
    // The first section's background, and undoing it.
    editor
        .edit("Background", |edit| {
            edit.set_section_background(None, Some(Fill::Color(Rgba::WHITE)))
        })
        .unwrap();
    let layout = paginate(editor.document(), &mut system);
    assert_eq!(layout.pages[0].background, Some(Fill::Color(Rgba::WHITE)));
    editor.undo().unwrap();
    assert_eq!(editor.document().section_background(None), None);
}

#[test]
fn w094_a_section_hides_its_headers_on_its_first_page() {
    use desk_model::{Editor, NumberFormat, Position};
    let mut system = TextSystem::new();
    // Three paragraphs, each on a page of its own: the second starts a
    // section that hides its headers on its first page, and numbers its
    // pages in lower roman.
    let document = with_headers(&["One", "Two", "Three"], "Head", &[(1, false, None)]);
    let mut editor = Editor::new(document);
    editor
        .edit("Section", |edit| {
            let doc = edit.document();
            let id = doc.body().get(1).unwrap().id();
            let (_, section) = doc.section_at(1);
            let (_, layout) = doc.layout_at(1);
            edit.set_paragraph_attrs(
                Position::new(id, 0),
                Position::new(id, 0),
                &desk_model::ParaAttrs {
                    start: Some(Some(Arc::new(Start::Section(
                        Section {
                            hide_first: true,
                            number_format: NumberFormat::LowerRoman,
                            ..section
                        },
                        layout,
                    )))),
                    ..desk_model::ParaAttrs::default()
                },
            )?;
            let third = edit.document().body().get(2).unwrap().id();
            edit.set_paragraph_attrs(
                Position::new(third, 0),
                Position::new(third, 0),
                &desk_model::ParaAttrs {
                    page_break_before: Some(true),
                    ..desk_model::ParaAttrs::default()
                },
            )
        })
        .unwrap();
    let layout = paginate(editor.document(), &mut system);
    assert_eq!(layout.pages.len(), 3);
    let shown = headers(&layout);
    assert!(shown[0] > 0);
    assert_eq!(shown[1], 0);
    assert!(shown[2] > 0);
    // The body of that page starts on its top margin.
    assert_eq!(
        layout.pages[1].body.0,
        layout.setup.margin_top.to_pt() as f32
    );
    assert!(desk_layout::hides_margins(&layout, 1));
    assert!(!desk_layout::hides_margins(&layout, 2));
}

#[test]
fn w106_an_object_in_the_text_of_a_box_stands_on_its_line() {
    use desk_model::{Anchor, Editor, Frame, Object, ObjectKind, Position, Story, TextBox};
    let mut system = TextSystem::new();
    let mut editor = Editor::new(Document::new_word_processing());
    let (boxed, inner) = editor
        .edit("Box", |edit| {
            let style = edit.document().styles().default_paragraph();
            let paragraph = desk_model::Paragraph::new(edit.new_id(), style);
            let mut text_box = Object::new(
                edit.new_id(),
                ObjectKind::TextBox(TextBox::new(
                    Arc::from([paragraph]),
                    desk_model::Length::from_points(4),
                )),
                Frame::from_pt(100.0, 100.0, 300.0, 150.0),
            );
            text_box.anchor = Anchor::Page(0);
            let boxed = text_box.id;
            edit.add_object(text_box)?;
            let inner = edit.edit_story(Story::TextBox(boxed), |edit| {
                let start = edit.document().start();
                let at = edit.insert_text(start, "Before after")?;
                let object = Object::new(
                    edit.new_id(),
                    desk_model::Shape::Rectangle.into(),
                    Frame::from_pt(0.0, 0.0, 40.0, 30.0),
                );
                let id = object.id;
                edit.insert_object_in_text(Position::new(at.paragraph, 7), object)?;
                Ok(id)
            })?;
            Ok((boxed, inner))
        })
        .unwrap();
    let layout = paginate(editor.document(), &mut system);
    let page = &layout.pages[0];
    // On the page, only the box: the object is in its text.
    assert_eq!(page.objects.len(), 1);
    let placed = &page.objects[0];
    assert_eq!(placed.object.id, boxed);
    assert_eq!(placed.inline.len(), 1);
    let object = &placed.inline[0];
    assert_eq!(object.object.id, inner);
    let line = &placed.lines[0];
    assert!((object.x - (line.origin.0 + line.line.caret_x(7))).abs() < 0.01);
    assert!((object.y + object.height - line.baseline()).abs() < 0.01);
    // The line is as tall as the object, and the words after it make room.
    assert!(line.line.baseline - line.line.top >= 30.0 - 0.01);
    assert!(
        line.line
            .caret_x(7 + desk_model::FIELD_CHARACTER.len_utf8())
            - line.line.caret_x(7)
            >= 40.0 - 0.01
    );
    // Inside the box.
    assert!(object.x >= 104.0 && object.y >= 104.0);
}

#[test]
fn w106_a_loop_of_objects_in_texts_is_laid_out_to_an_end() {
    use desk_model::{
        Anchor, CharAttrs, Editor, FIELD_CHARACTER, Field, Frame, Object, ObjectKind, ParaAttrs,
        Paragraph, Run, Story, TextBox,
    };
    let mut system = TextSystem::new();
    let mut editor = Editor::new(Document::new_word_processing());
    let start = editor.document().start();
    editor
        .edit("Loop", |edit| {
            let style = edit.document().styles().default_paragraph();
            // A text box in the body, a shape in its text, and the box
            // again in the text of the shape.
            let boxed = Object::new(
                edit.new_id(),
                ObjectKind::TextBox(TextBox::new(
                    Arc::from([Paragraph::new(edit.new_id(), style)]),
                    desk_model::Length::from_points(4),
                )),
                Frame::from_pt(0.0, 0.0, 200.0, 80.0),
            );
            let id = boxed.id;
            edit.insert_object_in_text(start, boxed)?;
            let mut shape = Object::new(
                edit.new_id(),
                desk_model::Shape::Rectangle.into(),
                Frame::from_pt(0.0, 0.0, 60.0, 40.0),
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
            shape.text = Some(TextBox::in_shape(Arc::from([text])));
            shape.anchor = Anchor::InText;
            let shape_id = shape.id;
            edit.add_object(shape)?;
            edit.edit_story(Story::TextBox(id), |edit| {
                let start = edit.document().start();
                edit.put_object_in_text(shape_id, start)
            })
        })
        .unwrap();
    let layout = paginate(editor.document(), &mut system);
    let boxed = layout.pages[0]
        .objects
        .iter()
        .find(|o| matches!(o.object.kind, ObjectKind::TextBox(_)))
        .unwrap();
    // Each in the other, to a depth, and no further.
    let mut depth = 0;
    let mut at = boxed;
    while let Some(inner) = at.inline.first() {
        depth += 1;
        at = inner;
    }
    assert!((1..=16).contains(&depth), "{depth}");
}

#[test]
fn w122_a_title_and_a_caption_stand_above_and_below_their_object_and_the_text_goes_around() {
    use desk_model::{Anchor, Editor, Frame, Object, ObjectKind, Shape, Wrap};
    let mut system = TextSystem::new();
    let mut editor = Editor::new(Document::new_word_processing());
    let text = "Words of the body go around the shape and its caption. ".repeat(40);
    let square = editor
        .edit("Square", |edit| {
            let start = edit.document().start();
            edit.insert_text(start, &text)?;
            let mut square = Object::new(
                edit.new_id(),
                ObjectKind::Shape(Shape::Rectangle),
                Frame::from_pt(72.0, 200.0, 200.0, 100.0),
            );
            square.anchor = Anchor::Page(0);
            square.wrap = Wrap::Both;
            let id = square.id;
            edit.add_object(square)?;
            edit.show_caption(id, true, true)?;
            edit.show_caption(id, false, true)?;
            Ok(id)
        })
        .unwrap();
    let layout = paginate(editor.document(), &mut system);
    let page = &layout.pages[0];
    let placed = page.objects.iter().find(|o| o.object.id == square).unwrap();
    assert_eq!(placed.title.len(), 1);
    assert_eq!(placed.caption.len(), 1);
    let (title, caption) = (&placed.title[0], &placed.caption[0]);
    assert!(
        title.bottom() <= placed.y + 0.01,
        "{} {}",
        title.bottom(),
        placed.y
    );
    assert!(caption.top() >= placed.y + placed.height - 0.01);
    assert!(placed.room.above > 0.0 && placed.room.below > 0.0);
    // Centered under the object, in its width.
    let left = caption.origin.0 + caption.line.caret_x(0);
    let right = caption.origin.0 + caption.line.caret_x("Caption".len());
    assert!(left > placed.x && right < placed.x + placed.width);
    assert!(((left + right) / 2.0 - (placed.x + placed.width / 2.0)).abs() < 1.0);
    // No line of the body runs through the shape or its title or caption.
    let (top, bottom) = (title.top(), caption.bottom());
    for line in &page.lines {
        if line.bottom() > top && line.top() < bottom {
            let x0 = line.origin.0 + line.line.caret_x(line.line.range.start);
            let x1 = line.origin.0 + line.line.caret_x(line.line.range.end);
            assert!(
                x1 <= placed.x + 0.5 || x0 >= placed.x + placed.width - 0.5,
                "a line from {x0} to {x1} at {} crosses the shape",
                line.top()
            );
        }
    }
    // Turned off, the caption takes no room.
    editor
        .edit("Off", |edit| {
            edit.show_caption(square, true, false)?;
            edit.show_caption(square, false, false)
        })
        .unwrap();
    let layout = paginate(editor.document(), &mut system);
    let placed = layout.pages[0]
        .objects
        .iter()
        .find(|o| o.object.id == square)
        .unwrap();
    assert!(placed.title.is_empty() && placed.caption.is_empty());
    assert_eq!(placed.room, desk_layout::CaptionRoom::default());
}

#[test]
fn w122_an_object_in_the_text_makes_its_line_as_tall_as_it_with_its_caption() {
    use desk_model::{Editor, Frame, Object, Shape};
    let mut system = TextSystem::new();
    let mut editor = Editor::new(Document::new_word_processing());
    let circle = editor
        .edit("Circle", |edit| {
            let start = edit.document().start();
            let at = edit.insert_text(start, "Before after")?;
            let circle = Object::new(
                edit.new_id(),
                Shape::Ellipse.into(),
                Frame::from_pt(0.0, 0.0, 40.0, 40.0),
            );
            let id = circle.id;
            edit.insert_object_in_text(desk_model::Position::new(at.paragraph, 7), circle)?;
            Ok(id)
        })
        .unwrap();
    let height = |editor: &Editor, system: &mut TextSystem| {
        let layout = paginate(editor.document(), system);
        let line = layout.pages[0].lines[0].clone();
        let placed = layout.pages[0]
            .objects
            .iter()
            .find(|o| o.object.id == circle)
            .cloned()
            .unwrap();
        (line, placed)
    };
    let (plain, _) = height(&editor, &mut system);
    editor
        .edit("Caption", |edit| edit.show_caption(circle, false, true))
        .unwrap();
    let (line, placed) = height(&editor, &mut system);
    assert!(placed.room.below > 0.0);
    let grown = (line.line.baseline - line.line.top) - (plain.line.baseline - plain.line.top);
    assert!(
        (grown - placed.room.below).abs() < 0.5,
        "{grown} {:?}",
        placed.room
    );
    // The caption stands on the baseline, the circle on it.
    let caption = placed.caption.last().unwrap();
    assert!(caption.bottom() <= line.baseline() + 0.5);
    assert!((placed.y + placed.height + placed.room.below - line.baseline()).abs() < 0.01);
}

#[test]
fn b_055_many_balanced_sections_take_time_in_step_with_their_count() {
    // Balancing tried each height on a copy of every page laid out so far:
    // twice the sections took four times as long. It keeps only the page
    // being balanced now, so twice the sections take about twice as long.
    let mut system = TextSystem::new();
    let balanced = Layout {
        balanced: true,
        ..columns(2)
    };
    let mut time = |sections: usize| {
        let mut texts = vec![para(1, ParaFormat::default())];
        for _ in 0..sections {
            texts.push(para(6, starting(Start::Layout(balanced))));
        }
        // The quickest of three tries, so that a pause of the machine does
        // not count.
        let mut pages = 0;
        let quickest = (0..3)
            .map(|_| {
                let start = std::time::Instant::now();
                pages = paginate_texts(setup(500.0), &texts, &mut system)
                    .pages
                    .len();
                start.elapsed()
            })
            .min()
            .unwrap();
        (quickest, pages)
    };
    time(50);
    let (short, pages) = time(400);
    let (long, more) = time(1600);
    assert!(more > pages * 3, "{pages} {more}");
    eprintln!("{short:?} {long:?}");
    assert!(long < short * 8, "{short:?} {long:?}");
}

/// Each sheet of a spreadsheet is a page as large as what is on it, with
/// its own objects (AC-12 of docs/specs/B-170-one-surface.md).
#[test]
fn t172_a_sheet_is_as_large_as_what_is_on_it() {
    let mut editor = Editor::new(Document::new_spreadsheet("Sheet", "Table"));
    let second = editor
        .edit("Add", |edit| {
            let sheet = edit.add_sheet(None, "Sheet", "Table")?;
            let id = edit.new_id();
            let mut shape = desk_model::Object::new(
                id,
                desk_model::Shape::Rectangle.into(),
                desk_model::Frame::from_pt(1500.0, 40.0, 100.0, 50.0),
            );
            shape.anchor = edit.document().anchor_on(1);
            edit.add_object(shape)?;
            Ok(sheet)
        })
        .unwrap();
    let document = editor.document();
    assert_eq!(document.anchor_on(1), desk_model::Anchor::Sheet(second));
    let layout = paginate(document, &mut TextSystem::new());
    let on: Vec<usize> = layout.pages.iter().map(|p| p.objects.len()).collect();
    assert_eq!(on, [1, 2]);
    // The table of the Blank template ends 13 inches from its corner.
    assert_eq!(layout.size_of(&layout.pages[0]).0, 36.0 + 13.0 * 72.0);
    assert_eq!(layout.size_of(&layout.pages[1]).0, 1600.0);
}

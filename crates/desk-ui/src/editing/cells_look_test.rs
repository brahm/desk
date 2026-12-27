// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The tests of the look of the text of whole cells, on a page, on a sheet
//! and on a slide (B-317-text-of-cells AC-13 to AC-17).

use std::rc::Rc;

use desk_model::table::{Content, HAlign, Locale};
use desk_model::{
    Alignment, BorderSides, CELL_STYLE, CaseChange, CharAttrs, Direction, Fill, FontWeight, Length,
    LineSpacing, NodeId, ParaAttrs, ParaBorder, Paragraph, Rgba, RichText, Run, Shadow, StyleId,
    TabStop, TabStops, Table,
};

use gtk::prelude::*;

use super::surfaces_test::{changes, last, on_every_surface, pick, select_cells};
use super::{LetterMark, LetterStep, NewShape, TextEditor};
use crate::text_nav::{Selection, Spot};

fn letters(change: impl FnOnce(&mut CharAttrs)) -> CharAttrs {
    let mut attrs = CharAttrs::default();
    change(&mut attrs);
    attrs
}

fn paragraphs(change: impl FnOnce(&mut ParaAttrs)) -> ParaAttrs {
    let mut attrs = ParaAttrs::default();
    change(&mut attrs);
    attrs
}

/// A test with a table: "plain" in B2, "one two" with "two" in bold in C2,
/// and 1.5 in B3.
fn with_table(test: impl Fn(&TextEditor, &str, NodeId)) {
    on_every_surface(|editor, surface| {
        editor.insert_table();
        let id = last(editor);
        editor.change_table("Typing", |table, _| {
            table.type_text(1, 1, "plain", &Locale::en_us());
            table.type_text(2, 1, "1.5", &Locale::en_us());
            let bold = letters(|l| l.weight = Some(FontWeight::BOLD));
            let runs = [Run::new("one "), Run::with_attrs("two", None, bold)];
            let id = NodeId::new(1).unwrap();
            let text = Paragraph::from_runs(id, CELL_STYLE, ParaAttrs::default(), runs);
            let text = RichText::from_paragraphs([text.unwrap()]);
            table.cell_mut(1, 2).content = Content::Text(text);
        });
        test(editor, surface, id);
    });
}

fn table(editor: &TextEditor, id: NodeId) -> std::sync::Arc<Table> {
    editor.table_of(id).unwrap()
}

/// What is set over the letters of a cell.
fn set(editor: &TextEditor, id: NodeId, row: u32, col: u32) -> CharAttrs {
    let table = table(editor, id);
    table.cell(row, col).style.text.letters().clone()
}

/// The runs of the text of C2, with their weight and italic.
fn parts(editor: &TextEditor, id: NodeId) -> Vec<(String, Option<FontWeight>, Option<bool>)> {
    let table = table(editor, id);
    let Content::Text(text) = &table.cell(1, 2).content else {
        panic!("C2 holds a text");
    };
    let paragraphs = text.paragraphs();
    let runs = paragraphs.iter().flat_map(|p| p.runs());
    runs.map(|run| (run.text().to_owned(), run.attrs.weight, run.attrs.italic))
        .collect()
}

fn style_named(editor: &TextEditor, name: &str) -> StyleId {
    let styles = editor.document();
    let mut styles = styles.styles().iter();
    styles.find(|style| style.name() == name).unwrap().id()
}

/// T133, T139 (AC-13): a mark, a font and a color go to the cells, and to the
/// letters inside that had their own for the same thing.
#[test]
fn t133_t139_the_look_of_letters_goes_to_whole_cells() {
    crate::with_gtk(|| {
        with_table(|editor, surface, id| {
            let on = |mark| editor.has_mark(mark, &editor.format());
            select_cells(editor, id, (1, 2), (1, 2));
            assert!(!on(LetterMark::Bold), "a part of it is, on a {surface}");
            let format = editor.format();
            assert!(format.characters_differ(|c| c.weight), "on a {surface}");
            assert!(!format.characters_differ(|c| c.italic), "on a {surface}");
            changes(editor, surface, || {
                editor.set_mark(LetterMark::Italic, true);
            });
            let bold = Some(FontWeight::BOLD);
            let own = [
                ("one ".to_owned(), None, None),
                ("two".to_owned(), bold, None),
            ];
            assert_eq!(parts(editor, id), own, "on a {surface}");
            assert!(on(LetterMark::Italic), "on a {surface}");
            changes(editor, surface, || editor.set_mark(LetterMark::Bold, true));
            assert_eq!(parts(editor, id).len(), 1, "one look on a {surface}");
            assert_eq!(set(editor, id, 1, 2).weight, bold);
            assert!(on(LetterMark::Bold), "on a {surface}");

            // The commands that a text box has (NS-0416, NS-0418, NS-0420).
            select_cells(editor, id, (1, 1), (2, 1));
            let [red, blue] = [Rgba::rgb(200, 0, 0), Rgba::rgb(0, 0, 200)];
            let gradient = Fill::Gradient {
                from: red,
                to: blue,
                angle: 0,
            };
            for (what, attrs) in [
                (
                    "family",
                    letters(|l| l.font_family = Some("Liberation Mono".into())),
                ),
                ("fill", letters(|l| l.fill = Some(Some(gradient.clone())))),
                (
                    "shadow",
                    letters(|l| l.shadow = Some(Some(Shadow::default()))),
                ),
                (
                    "background",
                    letters(|l| l.background = Some(Some(Rgba::rgb(255, 255, 0)))),
                ),
            ] {
                let what = format!("{what} on a {surface}");
                changes(editor, &what, || editor.set_character_attrs("Look", &attrs));
            }
            for step in [
                LetterStep::Loosen,
                LetterStep::Superscript,
                LetterStep::Bigger,
            ] {
                changes(editor, &format!("{step:?} on a {surface}"), || {
                    editor.step_letters(step);
                });
            }
            let (text, number) = (set(editor, id, 1, 1), set(editor, id, 2, 1));
            assert_eq!(text, number, "on a {surface}");
            assert_eq!(text.tracking, Some(10));
            assert_eq!(text.font_size, Some(Length::from_pt(11.0)));
            let shown = editor.format().character;
            assert_eq!(&*shown.font_family, "Liberation Mono", "on a {surface}");
        });
    });
}

/// T140 (AC-13, NS-0423, NS-0426, NS-0428 to NS-0430, NS-1747): spacing,
/// indents, tab stops, lines, background and direction of the paragraphs.
#[test]
fn t140_t148_the_look_of_paragraphs_goes_to_whole_cells() {
    crate::with_gtk(|| {
        with_table(|editor, surface, id| {
            select_cells(editor, id, (1, 1), (1, 2));
            let border = ParaBorder {
                sides: BorderSides::AROUND,
                ..ParaBorder::default()
            };
            let spaced = paragraphs(|p| {
                p.line_spacing = Some(LineSpacing::Multiple { percent: 150 });
                p.space_before = Some(Length::from_points(6));
            });
            let stops = TabStops::new([TabStop::left(Length::from_points(20))]);
            for (what, attrs, shows) in [
                ("spacing", spaced, true),
                ("line", paragraphs(|p| p.border = Some(border)), true),
                (
                    "background",
                    paragraphs(|p| p.background = Some(Some(Rgba::rgb(9, 99, 9)))),
                    true,
                ),
                ("tabs", paragraphs(|p| p.tab_stops = Some(stops)), false),
            ] {
                let what = format!("{what} on a {surface}");
                let set = || editor.set_paragraph_attrs("Look", &attrs);
                if shows {
                    changes(editor, &what, set);
                } else {
                    set();
                }
                let table = table(editor, id);
                for col in [1, 2] {
                    let held = table.cell(1, col).style.text.paragraph().attrs().clone();
                    let mut with = held.clone();
                    with.merge(&attrs);
                    assert_eq!(with, held, "{what}");
                }
            }
            // The two buttons of the indent stay within the column.
            assert!(!editor.can_outdent(), "on a {surface}");
            changes(editor, &format!("indent on a {surface}"), || {
                editor.indent(false)
            });
            assert!(editor.can_outdent(), "on a {surface}");
            for _ in 0..200 {
                editor.indent(false);
            }
            let room = f64::from(table(editor, id).width(1)) / 1000.0;
            let indent = editor.format().paragraph.left_indent.to_pt();
            assert!(indent > 0.0 && indent < room, "{indent} on a {surface}");
            editor.indent(true);
            assert!(editor.format().paragraph.left_indent.to_pt() < indent);

            changes(editor, &format!("direction on a {surface}"), || {
                editor.set_paragraph_direction(Direction::RightToLeft);
            });
            assert_eq!(editor.format().paragraph.direction, Direction::RightToLeft);
        });
    });
}

/// T140, S125 (AC-13, NS-0427): the row Inside Margin sets the room around
/// the text of the cells, or of all of them, and the rows grow with it.
#[test]
fn t140_s125_a_cell_has_an_inside_margin_of_its_own() {
    crate::with_gtk(|| {
        with_table(|editor, surface, id| {
            let of = editor.clone();
            let pane = crate::table_pane::TableGroups::new(Rc::new(move || Some(of.clone())));
            let inset = |row, col| table(editor, id).cell(row, col).style.inset;
            select_cells(editor, id, (1, 1), (1, 1));
            pane.show(editor);
            assert_eq!(pane.inset().value(), 4.0, "on a {surface}");
            changes(editor, &format!("a margin on a {surface}"), || {
                pane.inset().set_value(15.0);
            });
            assert_eq!((inset(1, 1), inset(1, 2)), (Some(15_000), None));
            select_cells(editor, id, (1, 1), (1, 2));
            pane.show(editor);
            assert!(!pane.inset().get_visible(), "they differ on a {surface}");
            // That of the table is no margin of the cell.
            editor.select_objects(vec![id]);
            pane.show(editor);
            editor.set_cell_inset(4_000);
            assert_eq!((inset(1, 1), inset(3, 3)), (None, None), "on a {surface}");
        });
    });
}

/// T133 to T137, T139, T140, S125 (AC-9): the letters and the paragraph
/// selected while the text of a cell is edited take each look, and the rest
/// of the cell keeps its own (B-323, B-324).
#[test]
fn t133_t139_t140_the_text_selected_in_a_cell_takes_each_look() {
    crate::with_gtk(|| {
        with_table(|editor, surface, id| {
            let title = style_named(editor, "Title");
            let strong = style_named(editor, "Strikethrough");
            // The first letters of the first of two lines, in B2.
            let edit = || {
                editor.select_cell(id, (1, 1));
                // With no look of what was there.
                editor.clear_cells(false);
                editor.edit_cell(Some("One"));
                editor.split();
                editor.type_text("Two");
                let (anchor, focus) = (Spot::new(0, 0), Spot::new(0, 2));
                editor.select(Selection { anchor, focus });
            };
            // The first letters, those after them, and the second line.
            let held = || {
                editor.leave_story(None);
                let table = table(editor, id);
                let Content::Text(text) = &table.cell(1, 1).content else {
                    panic!("B2 holds a text");
                };
                let paragraphs = text.paragraphs().to_vec();
                assert_eq!(paragraphs.len(), 2, "on a {surface}");
                paragraphs
            };
            let gradient = Fill::Gradient {
                from: Rgba::BLACK,
                to: Rgba::WHITE,
                angle: 90,
            };
            for (what, attrs) in [
                (
                    "font",
                    letters(|l| l.font_family = Some("Liberation Mono".into())),
                ),
                (
                    "size",
                    letters(|l| l.font_size = Some(Length::from_points(20))),
                ),
                ("fill", letters(|l| l.fill = Some(Some(gradient.clone())))),
                (
                    "shadow",
                    letters(|l| l.shadow = Some(Some(Shadow::default()))),
                ),
                ("spacing", letters(|l| l.tracking = Some(10))),
                (
                    "background",
                    letters(|l| l.background = Some(Some(Rgba::rgb(255, 255, 0)))),
                ),
            ] {
                edit();
                editor.set_character_attrs("Look", &attrs);
                let paragraphs = held();
                let runs: Vec<_> = paragraphs[0].runs().collect();
                assert_eq!(runs[0].text(), "On", "{what} on a {surface}");
                assert_eq!(runs[0].attrs, attrs, "{what} on a {surface}");
                assert!(runs[1].attrs.is_empty(), "{what} on a {surface}");
            }
            let border = ParaBorder {
                sides: BorderSides::AROUND,
                ..ParaBorder::default()
            };
            let stops = TabStops::new([TabStop::left(Length::from_points(20))]);
            for (what, attrs) in [
                (
                    "spacing",
                    paragraphs(|p| p.space_after = Some(Length::from_points(6))),
                ),
                ("line", paragraphs(|p| p.border = Some(border))),
                (
                    "background",
                    paragraphs(|p| p.background = Some(Some(Rgba::rgb(9, 99, 9)))),
                ),
                ("tabs", paragraphs(|p| p.tab_stops = Some(stops))),
                (
                    "alignment",
                    paragraphs(|p| p.alignment = Some(Alignment::Right)),
                ),
            ] {
                edit();
                editor.set_paragraph_attrs("Look", &attrs);
                let paragraphs = held();
                assert_eq!(*paragraphs[0].attrs(), attrs, "{what} on a {surface}");
                assert!(paragraphs[1].attrs().is_empty(), "{what} on a {surface}");
            }
            edit();
            editor.indent(false);
            assert!(editor.can_outdent(), "on a {surface}");
            editor.set_paragraph_direction(Direction::RightToLeft);
            let paragraphs = held();
            let attrs = paragraphs[0].attrs();
            assert_eq!(attrs.direction, Some(Direction::RightToLeft));
            assert!(attrs.left_indent.or(attrs.right_indent) > Some(Length::ZERO));

            edit();
            editor.set_paragraph_style(title);
            editor.set_character_style(Some(strong));
            assert_eq!(editor.format().style, Some(title), "on a {surface}");
            let paragraphs = held();
            assert_eq!(paragraphs[0].style(), title, "on a {surface}");
            assert_eq!(paragraphs[0].runs().next().unwrap().style, Some(strong));
            assert_eq!(paragraphs[1].style(), CELL_STYLE, "on a {surface}");
        });
    });
}

/// T139, S125 (AC-13 to AC-15): a paragraph style sets the whole look of the
/// cells, the alignment too, and a character style that of their letters.
#[test]
fn t139_s125_cells_take_the_styles_of_the_text() {
    crate::with_gtk(|| {
        with_table(|editor, surface, id| {
            let (title, strong) = (
                style_named(editor, "Title"),
                style_named(editor, "Strikethrough"),
            );
            select_cells(editor, id, (1, 1), (2, 2));
            assert_eq!(editor.format().style, None, "on a {surface}");
            assert_eq!(editor.character_style(), None);
            editor.align("right");
            editor.set_mark(LetterMark::Underline, true);
            changes(editor, &format!("style on a {surface}"), || {
                editor.set_paragraph_style(title)
            });
            let format = editor.format();
            assert_eq!(format.style, Some(title), "on a {surface}");
            assert!(!editor.has_mark(LetterMark::Underline, &format));
            assert_eq!(table(editor, id).cell(1, 1).style.h_align, HAlign::Auto);
            assert_eq!(parts(editor, id).len(), 1, "a clean look on a {surface}");
            assert_eq!(editor.overrides(), Default::default(), "on a {surface}");
            assert_eq!(table(editor, id).cell(3, 3).style.text, Default::default());

            // A change over the style, which Update then takes.
            let red = Rgba::rgb(200, 0, 0);
            editor.set_character_attrs("Color", &letters(|l| l.color = Some(red)));
            assert!(editor.overrides().paragraph, "on a {surface}");
            let updated = editor.text_edit("Redefine Style", |edit, from, to| {
                edit.redefine_style(title, from, to)
            });
            assert!(updated.is_ok(), "{updated:?} on a {surface}");
            assert!(!editor.overrides().paragraph, "on a {surface}");
            assert_eq!(set(editor, id, 1, 1).color, None, "on a {surface}");
            assert_eq!(editor.format().character.color, red);

            changes(editor, &format!("letters on a {surface}"), || {
                editor.set_character_style(Some(strong))
            });
            assert_eq!(editor.character_style(), Some(strong), "on a {surface}");

            // A new style takes the look of the first cell.
            let size = editor.format().character.font_size;
            let made = editor.text_edit("New Style", |edit, from, to| {
                edit.new_paragraph_style("Mine", from, to, true)
            });
            let made = made.unwrap();
            assert_eq!(editor.format().style, Some(made), "on a {surface}");
            assert_eq!(editor.format().character.font_size, size);
            assert!(editor.document().styles().get(CELL_STYLE).is_none());
        });
    });
}

/// T133, T139 (AC-14): with the whole table selected, the Text tab changes
/// every cell, and the table takes the size it has with them.
#[test]
fn t133_t139_the_text_of_a_whole_table_changes() {
    crate::with_gtk(|| {
        with_table(|editor, surface, id| {
            editor.select_objects(vec![id]);
            assert!(editor.selected_cells().is_none(), "on a {surface}");
            assert!(editor.selected_objects_have_text() && editor.formats_cells());
            let height = |editor: &TextEditor| {
                let document = editor.document();
                document.objects().get(id).unwrap().frame.height
            };
            let before = height(editor);
            let large = letters(|l| l.font_size = Some(Length::from_points(40)));
            changes(editor, surface, || {
                editor.set_character_attrs("Font Size", &large);
            });
            let table = table(editor, id);
            for (row, col) in [(0, 0), (1, 1), (table.rows() - 1, table.cols() - 1)] {
                assert_eq!(set(editor, id, row, col), large, "on a {surface}");
            }
            assert!(height(editor) > before, "on a {surface}");
            editor.undo();
            assert_eq!(height(editor), before, "on a {surface}");
            editor.align("center");
            assert_eq!(editor.alignment(&editor.format()), "center");

            // A locked table keeps its look.
            editor.select_objects(vec![id]);
            editor.set_object("Lock", |object| object.locked = true);
            let held = editor.document();
            assert!(!editor.formats_cells(), "on a {surface}");
            editor.set_mark(LetterMark::Bold, true);
            assert!(editor.document().objects() == held.objects());
        });
    });
}

/// S085, S125 (AC-15): the style of a text goes to cells.
#[test]
fn s085_s125_the_style_of_a_text_goes_to_cells() {
    crate::with_gtk(|| {
        with_table(|editor, surface, id| {
            editor.insert_shape(NewShape::TextBox);
            let text = last(editor);
            editor.edit_text_box(text, 0, None);
            editor.replace_selection("Typing", "Words");
            pick(editor, (0, 0), (0, 5));
            editor.set_mark(LetterMark::Bold, true);
            editor.align("center");
            editor.copy_style();
            editor.leave_story(None);
            select_cells(editor, id, (1, 1), (1, 1));
            assert!(editor.can_paste_style(), "on a {surface}");
            changes(editor, surface, || editor.paste_style());
            let format = editor.format();
            assert!(editor.has_mark(LetterMark::Bold, &format), "on a {surface}");
            assert_eq!(format.paragraph.alignment, Alignment::Center);
            assert!(format.style.is_some(), "on a {surface}");
        });
    });
}

/// T135, S084 (AC-13, AC-17): the commands that change the letters change
/// the text of the cells, and those of lists do nothing on whole cells.
#[test]
fn t135_s084_letters_of_cells_change_and_whole_cells_take_no_list() {
    crate::with_gtk(|| {
        with_table(|editor, surface, id| {
            select_cells(editor, id, (1, 1), (2, 2));
            editor.change_case(CaseChange::Upper);
            let locale = Locale::en_us();
            let text = |row, col| {
                let table = table(editor, id);
                let shown = table.shown(&table.values(0.0, &locale), row, col, &locale);
                shown.text.clone()
            };
            assert_eq!(text(1, 1), "PLAIN", "on a {surface}");
            assert_eq!(text(1, 2), "ONE TWO", "on a {surface}");
            assert_eq!(parts(editor, id).len(), 2, "with its looks on a {surface}");
            assert_eq!(text(2, 1), "1.5", "a number on a {surface}");
            editor.undo();
            assert_eq!(text(1, 1), "plain", "on a {surface}");

            let held = editor.document();
            let list = style_named(editor, "Bullet");
            editor.set_list_style(Some(list));
            assert!(
                editor.document().objects() == held.objects(),
                "on a {surface}"
            );
        });
    });
}

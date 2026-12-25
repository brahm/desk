// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Model tests for lists (LST-01 to LST-05). Each test name starts with
//! the row ID.

use desk_model::{
    Direction, Document, Editor, Length, ListLabel, ListStyle, NumberFormat, ParaAttrs, ParaFormat,
    ParagraphStyle, Position, Style, StyleFamily, StyleId,
};

/// A document with five paragraphs, "a" to "e".
fn editor() -> Editor {
    let mut editor = Editor::new(Document::new_word_processing());
    let start = editor.document().start();
    editor
        .edit("Setup", |edit| edit.insert_text(start, "a\nb\nc\nd\ne"))
        .unwrap();
    editor
}

fn at(editor: &Editor, index: usize) -> Position {
    Position::new(editor.document().body().get(index).unwrap().id(), 0)
}

fn add(editor: &mut Editor, make: fn(StyleId, &str) -> ListStyle, name: &str) -> StyleId {
    editor
        .edit("List", |edit| edit.list_style_or_add(name, make))
        .unwrap()
}

/// The labels of the paragraphs, empty for those outside a list.
fn labels(editor: &Editor) -> Vec<String> {
    let document = editor.document();
    document
        .styles()
        .list_items(document.body().iter())
        .into_iter()
        .map(|item| item.map(|i| i.label).unwrap_or_default())
        .collect()
}

fn levels(editor: &Editor) -> Vec<u8> {
    let document = editor.document();
    document
        .body()
        .iter()
        .map(|p| {
            document
                .styles()
                .resolve_paragraph(p.style(), p.attrs())
                .list_level
        })
        .collect()
}

#[test]
fn lst_01_a_marker_makes_a_list() {
    let mut editor = Editor::new(Document::new_word_processing());
    let start = editor.document().start();
    editor
        .edit("Typing", |edit| edit.insert_text(start, "3. third\n- dash"))
        .unwrap();
    let first = at(&editor, 0).paragraph;
    let second = at(&editor, 1).paragraph;
    let removed = editor
        .edit("List", |edit| edit.list_from_marker(first))
        .unwrap();
    assert_eq!(removed, Some(3));
    editor
        .edit("List", |edit| edit.list_from_marker(second))
        .unwrap();
    let document = editor.document();
    assert_eq!(document.body().get(0).unwrap().text(), "third");
    assert_eq!(labels(&editor), ["3.", "-"]);
    let styles = document.styles();
    assert!(styles.by_name(StyleFamily::List, "Numbered").is_some());
    assert!(styles.by_name(StyleFamily::List, "Dash").is_some());
    // A paragraph already in a list keeps its text.
    let again = editor
        .edit("List", |edit| edit.list_from_marker(first))
        .unwrap();
    assert_eq!(again, None);
}

#[test]
fn lst_02_tab_moves_items_with_their_children() {
    let mut editor = editor();
    let bullet = add(&mut editor, ListStyle::bullet, "Bullet");
    let (a, e) = (at(&editor, 0), at(&editor, 4));
    editor
        .edit("List", |edit| edit.set_list_style(a, e, Some(bullet)))
        .unwrap();
    // b and c one level in, c one more.
    let (b, c) = (at(&editor, 1), at(&editor, 2));
    editor
        .edit("Level", |edit| edit.change_list_level(b, c, 1, false))
        .unwrap();
    editor
        .edit("Level", |edit| edit.change_list_level(c, c, 1, false))
        .unwrap();
    assert_eq!(levels(&editor), [0, 1, 2, 0, 0]);
    // Tab on b takes c, its child, along; Option-Tab would not.
    editor
        .edit("Level", |edit| edit.change_list_level(b, b, 1, true))
        .unwrap();
    assert_eq!(levels(&editor), [0, 2, 3, 0, 0]);
    editor
        .edit("Level", |edit| edit.change_list_level(b, b, -1, false))
        .unwrap();
    assert_eq!(levels(&editor), [0, 1, 3, 0, 0]);
    // Levels stay between the first and the ninth.
    editor
        .edit("Level", |edit| edit.change_list_level(a, a, -1, false))
        .unwrap();
    assert_eq!(levels(&editor)[0], 0);
    // Out of the list: the paragraph has no label.
    editor
        .edit("No list", |edit| edit.set_list_style(e, e, None))
        .unwrap();
    assert_eq!(labels(&editor)[4], "");
    // Return in an item makes another item.
    let end = Position::new(a.paragraph, 1);
    editor
        .edit("Return", |edit| edit.split_paragraph(end))
        .unwrap();
    assert_eq!(labels(&editor)[1], "\u{2022}");
}

/// B-125-text-panes AC-5 (T140, S088).
#[test]
fn lst_02_fmt_18_an_indent_moves_items_a_level_and_other_paragraphs_a_tab() {
    let mut editor = editor();
    let bullet = add(&mut editor, ListStyle::bullet, "Bullet");
    let (a, b, c, d) = (
        at(&editor, 0),
        at(&editor, 1),
        at(&editor, 2),
        at(&editor, 3),
    );
    let pt = Length::from_points;
    let formats = |editor: &Editor| {
        let document = editor.document();
        let styles = document.styles();
        let paragraphs = document.body().iter();
        paragraphs
            .map(|p| styles.resolve_paragraph(p.style(), p.attrs()))
            .collect::<Vec<ParaFormat>>()
    };
    editor
        .edit("Setup", |edit| {
            edit.set_list_style(a, a, Some(bullet))?;
            // A hanging first line, and a paragraph from right to left.
            let hanging = ParaAttrs {
                left_indent: Some(pt(20)),
                first_line_indent: Some(pt(-20)),
                ..ParaAttrs::default()
            };
            edit.set_paragraph_attrs(c, c, &hanging)?;
            edit.set_paragraph_direction(d, d, Direction::RightToLeft)
        })
        .unwrap();
    let before = editor.document().clone();
    let can = |editor: &Editor| {
        let styles = editor.document().styles();
        let formats = formats(editor);
        formats
            .iter()
            .map(|f| styles.can_outdent(f))
            .collect::<Vec<_>>()
    };
    assert_eq!(can(&editor), [false; 5]);
    // Nothing goes out of its first place.
    editor
        .edit("Indent", |edit| edit.indent_paragraphs(a, d, true, pt(400)))
        .unwrap();
    assert!(editor.document().body() == before.body());

    editor
        .edit("Indent", |edit| {
            edit.indent_paragraphs(a, d, false, pt(400))
        })
        .unwrap();
    let after = formats(&editor);
    assert_eq!(levels(&editor), [1, 0, 0, 0, 0]);
    assert_eq!(after[1].left_indent, pt(36));
    assert_eq!(
        (after[2].left_indent, after[2].first_line_indent),
        (pt(56), pt(-20))
    );
    assert_eq!(
        (after[3].left_indent, after[3].right_indent),
        (pt(0), pt(36))
    );
    assert_eq!(can(&editor), [true, true, true, true, false]);
    // It stops at the widest one, and leaves a wider one there.
    editor
        .edit("Indent", |edit| edit.indent_paragraphs(b, c, false, pt(50)))
        .unwrap();
    assert_eq!(formats(&editor)[1].left_indent, pt(50));
    assert_eq!(formats(&editor)[2].left_indent, pt(56));
    for _ in 0..3 {
        editor
            .edit("Indent", |edit| edit.indent_paragraphs(a, d, true, pt(400)))
            .unwrap();
    }
    let out = formats(&editor);
    assert_eq!(levels(&editor), [0; 5]);
    let indents: Vec<_> = out
        .iter()
        .map(|f| (f.left_indent, f.right_indent))
        .collect();
    assert_eq!(
        indents[1..4],
        [(pt(0), pt(0)), (pt(20), pt(0)), (pt(0), pt(0))]
    );
    assert_eq!(can(&editor), [false; 5]);
}

#[test]
fn lst_03_bullets_take_any_text() {
    let mut editor = editor();
    let bullet = add(&mut editor, ListStyle::bullet, "Bullet");
    let (a, b) = (at(&editor, 0), at(&editor, 1));
    let mut level = editor.document().styles().list(bullet).unwrap().levels[0].clone();
    level.label = ListLabel::bullet("+");
    level.size = 150;
    editor
        .edit("Bullet", |edit| {
            edit.set_list_style(a, b, Some(bullet))?;
            edit.set_list_level(bullet, 0, level.clone())
        })
        .unwrap();
    assert_eq!(&labels(&editor)[..2], ["+", "+"]);
    let items = editor
        .document()
        .styles()
        .list_items(editor.document().body().iter());
    assert_eq!(items[0].as_ref().unwrap().definition.size, 150);
}

#[test]
fn lst_04_numbers_count_on_and_start_again() {
    let mut editor = editor();
    let numbered = add(&mut editor, ListStyle::numbered, "Numbered List");
    let (a, b, d, e) = (
        at(&editor, 0),
        at(&editor, 1),
        at(&editor, 3),
        at(&editor, 4),
    );
    editor
        .edit("List", |edit| {
            edit.set_list_style(a, b, Some(numbered))?;
            edit.set_list_style(d, e, Some(numbered))
        })
        .unwrap();
    // The list after the paragraph outside it continues from the first.
    assert_eq!(labels(&editor), ["1.", "2.", "", "3.", "4."]);
    editor
        .edit("Start", |edit| edit.set_list_start(d.paragraph, Some(1)))
        .unwrap();
    assert_eq!(labels(&editor), ["1.", "2.", "", "1.", "2."]);
    // Roman numbers and letters, with a prefix and a suffix.
    let mut level = editor.document().styles().list(numbered).unwrap().levels[0].clone();
    level.label = ListLabel::Number {
        format: NumberFormat::UpperRoman,
        prefix: "(".into(),
        suffix: ")".into(),
        tiered: false,
    };
    level.start = 3;
    editor
        .edit("Roman", |edit| edit.set_list_level(numbered, 0, level))
        .unwrap();
    editor
        .edit("Start", |edit| edit.set_list_start(d.paragraph, None))
        .unwrap();
    assert_eq!(labels(&editor), ["(III)", "(IV)", "", "(V)", "(VI)"]);
    // Return keeps counting.
    editor
        .edit("Return", |edit| {
            edit.set_list_start(a.paragraph, Some(1))?;
            edit.split_paragraph(Position::new(a.paragraph, 1))
        })
        .unwrap();
    assert_eq!(&labels(&editor)[..3], ["(I)", "(II)", "(III)"]);
}

#[test]
fn lst_05_tiered_numbers_take_the_label_above() {
    let mut editor = editor();
    let legal = add(&mut editor, ListStyle::legal, "Legal");
    let (a, e) = (at(&editor, 0), at(&editor, 4));
    editor
        .edit("List", |edit| {
            edit.set_list_style(a, e, Some(legal))?;
            for (index, by) in [(1, 1), (2, 2), (3, 1)] {
                let p = Position::new(edit.document().body().get(index).unwrap().id(), 0);
                edit.change_list_level(p, p, by, false)?;
            }
            Ok(())
        })
        .unwrap();
    assert_eq!(labels(&editor), ["1.", "1.1.", "1.1.1.", "1.2.", "2."]);

    let harvard = add(&mut editor, ListStyle::harvard, "Harvard");
    editor
        .edit("Harvard", |edit| edit.set_list_style(a, e, Some(harvard)))
        .unwrap();
    assert_eq!(labels(&editor), ["I.", "A.", "1.", "B.", "II."]);
}

#[test]
fn sty_01_list_styles_are_a_family_of_their_own() {
    let mut editor = editor();
    let bullet = add(&mut editor, ListStyle::bullet, "Bullet");
    // A paragraph style that names a list style makes lists.
    let id = editor
        .edit("Style", |edit| {
            let id = edit.new_id();
            let mut style = ParagraphStyle::new(id, "Bulleted");
            style.paragraph.list_style = Some(Some(bullet));
            edit.apply(desk_model::Op::PutStyle {
                style: style.into(),
            })?;
            let a = Position::new(edit.document().body().get(0).unwrap().id(), 0);
            edit.set_paragraph_style(a, a, id)?;
            Ok(id)
        })
        .unwrap();
    assert_eq!(labels(&editor)[0], "\u{2022}");
    // The list style cannot go while it is used, and deleting it takes
    // the lists out.
    let result = editor.edit("Remove", |edit| {
        edit.apply(desk_model::Op::RemoveStyle { style: bullet })
    });
    assert!(result.is_err());
    editor
        .edit("Delete", |edit| edit.delete_style(bullet, None))
        .unwrap();
    assert_eq!(labels(&editor)[0], "");
    assert!(matches!(
        editor.document().styles().get(id),
        Some(Style::Paragraph(_))
    ));
    // A paragraph style cannot name a paragraph style as its list.
    let result = editor.edit("Wrong", |edit| {
        let mut style = edit.document().styles().paragraph(id).unwrap().clone();
        style.paragraph.list_style = Some(Some(id));
        edit.apply(desk_model::Op::PutStyle {
            style: style.into(),
        })
    });
    assert!(result.is_err());
}

#[test]
fn sty_08_10_list_styles_travel_with_the_styles_that_name_them() {
    let mut source = editor();
    let bullet = add(&mut source, ListStyle::bullet, "Bullet");
    let style = source
        .edit("Style", |edit| {
            let id = edit.new_id();
            let mut style = ParagraphStyle::new(id, "Bulleted");
            style.paragraph.list_style = Some(Some(bullet));
            edit.apply(desk_model::Op::PutStyle {
                style: style.into(),
            })?;
            let a = Position::new(edit.document().body().get(0).unwrap().id(), 0);
            edit.set_paragraph_style(a, a, id)?;
            Ok(id)
        })
        .unwrap();
    let source = source.document().clone();

    // Import.
    let mut target = editor();
    let imported = target
        .edit("Import", |edit| {
            edit.import_styles(&source, &[style], false)
        })
        .unwrap();
    let styles = target.document().styles();
    let list = styles.by_name(StyleFamily::List, "Bullet").unwrap().id();
    assert_eq!(
        styles.paragraph(imported[0]).unwrap().paragraph.list_style,
        Some(Some(list))
    );

    // Copy and paste the style of an item.
    let mut target = editor();
    let copied = source.copy_style(source.start()).unwrap();
    let a = at(&target, 2);
    target
        .edit("Paste", |edit| edit.paste_style(a, a, &copied))
        .unwrap();
    assert_eq!(labels(&target)[2], "\u{2022}");
}

#[test]
fn lst_03_items_change_over_their_list_style() {
    let mut editor = editor();
    let bullet = add(&mut editor, ListStyle::bullet, "Bullet");
    let (a, c) = (at(&editor, 0), at(&editor, 2));
    editor
        .edit("List", |edit| edit.set_list_style(a, c, Some(bullet)))
        .unwrap();
    // The second item gets a bullet of its own; the style stays.
    let b = at(&editor, 1);
    editor
        .edit("Bullet", |edit| {
            edit.change_list_items(b, b, |level| level.label = ListLabel::bullet("+"))
        })
        .unwrap();
    assert_eq!(&labels(&editor)[..3], ["\u{2022}", "+", "\u{2022}"]);
    let style = editor.document().styles().list(bullet).unwrap().clone();
    assert_eq!(style.levels[0].label, ListLabel::bullet("\u{2022}"));
    let overrides = |editor: &Editor, at: Position| editor.document().overrides(at, at).unwrap();
    assert!(overrides(&editor, b).list);
    assert!(!overrides(&editor, a).list);
    // Tab keeps its bullet, at the indents of the deeper level.
    editor
        .edit("Tab", |edit| edit.change_list_level(b, b, 1, false))
        .unwrap();
    let items = editor
        .document()
        .styles()
        .list_items(editor.document().body().iter());
    let item = items[1].as_ref().unwrap();
    assert_eq!(item.label, "+");
    assert_eq!(item.definition.label_indent, style.levels[1].label_indent);
    editor
        .edit("Tab", |edit| edit.change_list_level(b, b, -1, false))
        .unwrap();
    // Redefining the style from the item gives every item its bullet.
    editor
        .edit("Redefine", |edit| edit.redefine_style(bullet, b, b))
        .unwrap();
    assert_eq!(&labels(&editor)[..3], ["+", "+", "+"]);
    assert!(!overrides(&editor, b).list);
    // An item changed back to its style has nothing of its own.
    editor
        .edit("Bullet", |edit| {
            edit.change_list_items(a, a, |level| level.size = 150)
        })
        .unwrap();
    assert!(overrides(&editor, a).list);
    editor
        .edit("Revert", |edit| edit.revert_to_list_style(a, a))
        .unwrap();
    assert!(!overrides(&editor, a).list);
    editor
        .edit("Bullet", |edit| {
            edit.change_list_items(a, a, |level| level.size = 150)?;
            edit.change_list_items(a, a, |level| level.size = 100)
        })
        .unwrap();
    assert!(!overrides(&editor, a).list);
}

#[test]
fn sty_02_a_paragraph_style_chosen_takes_the_place_of_a_list() {
    let mut editor = editor();
    let bullet = add(&mut editor, ListStyle::bullet, "Bullet");
    let (a, b) = (at(&editor, 0), at(&editor, 1));
    let heading = editor
        .edit("Style", |edit| {
            let id = edit.new_id();
            edit.apply(desk_model::Op::PutStyle {
                style: ParagraphStyle::new(id, "Heading 2").into(),
            })?;
            edit.set_list_style(a, b, Some(bullet))?;
            Ok(id)
        })
        .unwrap();
    assert_eq!(labels(&editor)[..2], ["\u{2022}", "\u{2022}"]);
    // As in Pages, the heading is no longer an item; the other one is.
    editor
        .edit("Paragraph Style", |edit| {
            edit.apply_paragraph_style(a, a, heading)
        })
        .unwrap();
    assert_eq!(labels(&editor)[..2], ["", "\u{2022}"]);
}

#[test]
fn pxv_11_a_dragged_item_moves_with_the_items_under_it() {
    let mut editor = editor();
    let bullet = add(&mut editor, ListStyle::bullet, "Bullet");
    let (a, e) = (at(&editor, 0), at(&editor, 4));
    editor
        .edit("List", |edit| edit.set_list_style(a, e, Some(bullet)))
        .unwrap();
    // b with c under it.
    let c = at(&editor, 2);
    editor
        .edit("Level", |edit| edit.change_list_level(c, c, 1, false))
        .unwrap();
    assert_eq!(levels(&editor), [0, 0, 1, 0, 0]);
    assert_eq!(editor.document().list_item_range(1), 1..3);
    assert_eq!(editor.document().list_item_range(3), 3..4);
    let texts = |editor: &Editor| -> Vec<String> {
        editor.document().body().iter().map(|p| p.text()).collect()
    };
    // b and c go after d, one level in: c stays one level under b.
    let moved = editor
        .edit("Move", |edit| edit.move_list_item(1, 4, 1))
        .unwrap();
    assert_eq!(moved, 2..4);
    assert_eq!(texts(&editor), ["a", "d", "b", "c", "e"]);
    assert_eq!(levels(&editor), [0, 0, 1, 2, 0]);
    // Back to the top, at the first level.
    let moved = editor
        .edit("Move", |edit| edit.move_list_item(2, 0, 0))
        .unwrap();
    assert_eq!(moved, 0..2);
    assert_eq!(texts(&editor), ["b", "c", "a", "d", "e"]);
    assert_eq!(levels(&editor), [0, 1, 0, 0, 0]);
    // A drop at its own place only changes the level.
    let moved = editor
        .edit("Move", |edit| edit.move_list_item(3, 4, 1))
        .unwrap();
    assert_eq!(moved, 3..4);
    assert_eq!(texts(&editor), ["b", "c", "a", "d", "e"]);
    assert_eq!(levels(&editor), [0, 1, 0, 1, 0]);
}

/// The names of the list styles of a document, in their order.
fn list_names(editor: &Editor) -> Vec<String> {
    let styles = editor.document().styles();
    styles
        .iter()
        .filter(|s| s.family() == StyleFamily::List)
        .map(|s| s.name().to_owned())
        .collect()
}

#[test]
fn b125_lists_a_new_document_starts_with_the_ready_list_styles() {
    let mut document = Document::new_word_processing();
    document.add_list_styles(None);
    let mut editor = Editor::new(document);
    let ready = [
        "Bullet",
        "Big Bullet",
        "Dash",
        "Numbered",
        "Lettered",
        "Harvard",
        "Note Taking",
    ];
    assert_eq!(list_names(&editor), ready);
    // What is typed takes the ready style of its kind, and makes none.
    let start = editor.document().start();
    editor
        .edit("Typing", |edit| {
            edit.insert_text(start, "1. one\n- two\nA. three\n\u{2022} four")
        })
        .unwrap();
    for index in 0..4 {
        let id = at(&editor, index).paragraph;
        editor
            .edit("List", |edit| edit.list_from_marker(id))
            .unwrap();
    }
    assert_eq!(labels(&editor), ["1.", "\u{2013}", "A.", "\u{2022}"]);
    assert_eq!(list_names(&editor), ready);
    // A small letter is another kind of number than Lettered.
    let last = Position::new(at(&editor, 3).paragraph, 4);
    editor
        .edit("Typing", |edit| edit.insert_text(last, "\na. five"))
        .unwrap();
    let id = at(&editor, 4).paragraph;
    editor
        .edit("List", |edit| {
            edit.set_list_style(Position::new(id, 0), Position::new(id, 0), None)?;
            edit.list_from_marker(id)
        })
        .unwrap();
    assert_eq!(labels(&editor)[4], "a.");
    assert_eq!(list_names(&editor)[7..], ["Lower Lettered"]);
}

#[test]
fn b125_lists_a_new_list_takes_a_style_of_its_kind() {
    let mut editor = editor();
    // A document of an older Desk or of Pages '09 names it another way.
    let old = add(&mut editor, ListStyle::numbered, "Numbered List");
    let found = editor
        .edit("List", |edit| {
            edit.list_style_or_add("Numbered", ListStyle::numbered)
        })
        .unwrap();
    assert_eq!(found, old);
    // A Bullet that the user made a number is no bullet any more.
    let bullet = add(&mut editor, ListStyle::bullet, "Bullet");
    let number = editor.document().styles().list(old).unwrap().levels[0].clone();
    editor
        .edit("Redefine", |edit| edit.set_list_level(bullet, 0, number))
        .unwrap();
    let found = editor
        .edit("List", |edit| {
            edit.list_style_or_add("Bullet", ListStyle::bullet)
        })
        .unwrap();
    assert_ne!(found, bullet);
    assert_eq!(list_names(&editor)[2..], ["Bullet 2"]);
}

#[test]
fn b125_lists_an_item_with_no_label_keeps_its_indents() {
    let mut editor = editor();
    let numbered = add(&mut editor, ListStyle::numbered, "Numbered");
    let (a, b, c) = (at(&editor, 0), at(&editor, 1), at(&editor, 2));
    editor
        .edit("List", |edit| {
            edit.set_list_style(a, c, Some(numbered))?;
            edit.change_list_items(b, b, |level| level.label = ListLabel::None)
        })
        .unwrap();
    // It takes no number, and the numbers go on after it.
    assert_eq!(labels(&editor)[..3], ["1.", "", "2."]);
    let document = editor.document();
    let items = document.styles().list_items(document.body().iter());
    let item = items[1].as_ref().expect("it is still an item");
    assert_eq!(item.number, None);
    assert_eq!(item.definition.text_indent, Length::from_points(18));
    // A paragraph with no list and no indents is no item.
    assert!(items[3].is_none());
    // Another list style takes its place with nothing left of its own.
    editor
        .edit("List", |edit| edit.set_list_style(b, b, Some(numbered)))
        .unwrap();
    assert_eq!(labels(&editor)[..3], ["1.", "2.", "3."]);

    // A paragraph outside a list takes the indents of one through None.
    let none = add(&mut editor, ListStyle::none, "None");
    let d = at(&editor, 3);
    editor
        .edit("Indent", |edit| {
            edit.set_list_style(d, d, Some(none))?;
            edit.change_list_items(d, d, |level| {
                level.label_indent = Length::from_points(20);
            })
        })
        .unwrap();
    let document = editor.document();
    let items = document.styles().list_items(document.body().iter());
    let item = items[3].as_ref().expect("its indents make it one");
    assert_eq!(item.definition.label_indent, Length::from_points(20));
    // Return and Tab do not take it for an item of a list.
    assert_eq!(document.list_level(3), None);
}

#[test]
fn b125_lists_a_style_is_made_and_redefined_from_the_selection() {
    let mut editor = editor();
    let bullet = add(&mut editor, ListStyle::bullet, "Bullet");
    let numbered = add(&mut editor, ListStyle::numbered, "Numbered");
    let a = at(&editor, 0);
    let made = editor
        .edit("Style", |edit| {
            edit.set_list_style(a, a, Some(bullet))?;
            edit.change_list_items(a, a, |level| level.label = ListLabel::bullet("+"))?;
            edit.new_list_style("Plus", a)
        })
        .unwrap();
    let label = |editor: &Editor, id, level: usize| {
        let styles = editor.document().styles();
        styles.list(id).unwrap().levels[level].label.clone()
    };
    // The level that the item has of its own, and the others of its list.
    assert_eq!(label(&editor, made, 0), ListLabel::bullet("+"));
    assert_eq!(label(&editor, made, 1), ListLabel::bullet("\u{2022}"));
    // Another style takes the look of the list at the selection, which
    // keeps the one it has.
    editor
        .edit("Redefine", |edit| edit.redefine_style(numbered, a, a))
        .unwrap();
    assert_eq!(label(&editor, numbered, 0), ListLabel::bullet("+"));
    assert_eq!(label(&editor, numbered, 1), ListLabel::bullet("\u{2022}"));
    assert_eq!(label(&editor, bullet, 0), ListLabel::bullet("\u{2022}"));
    assert!(editor.document().overrides(a, a).unwrap().list);
    // Outside a list, there is nothing to take.
    let b = at(&editor, 1);
    editor
        .edit("Redefine", |edit| edit.redefine_style(numbered, b, b))
        .unwrap();
    assert_eq!(label(&editor, numbered, 0), ListLabel::bullet("+"));
}

/// PXV-45: the numbers and letters of Chinese, Japanese and Korean, as
/// LibreOffice writes them from the lists of a Word file. It writes the
/// amounts of Japanese digit by digit, and Desk writes their places, as the
/// `japanese-formal` of CSS does. The letters go on after the last one as aa.
#[test]
fn pxv_45_numbers_are_written_in_the_sequences_of_east_asia() {
    use NumberFormat::*;
    let of = |numbers: &[u32], format: NumberFormat| {
        let written: Vec<_> = numbers.iter().map(|n| format.write(*n)).collect();
        written.join(" ")
    };
    const FAR: [u32; 16] = [
        1, 2, 3, 9, 10, 11, 20, 21, 99, 100, 101, 110, 111, 1001, 1010, 12345,
    ];
    for (format, expected) in [
        (
            Counting,
            "一 二 三 九 十 十一 二十 二十一 九十九 一百 一百零一 一百一十 一百一十一 \
             一千零一 一千零一十 一万二千三百四十五",
        ),
        (
            SimplifiedFormal,
            "壹 贰 叁 玖 壹拾 壹拾壹 贰拾 贰拾壹 玖拾玖 壹佰 壹佰零壹 壹佰壹拾 壹佰壹拾壹 \
             壹仟零壹 壹仟零壹拾 壹万贰仟叁佰肆拾伍",
        ),
        (
            TraditionalFormal,
            "壹 貳 參 玖 壹拾 壹拾壹 貳拾 貳拾壹 玖拾玖 壹佰 壹佰零壹 壹佰壹拾 壹佰壹拾壹 \
             壹仟零壹 壹仟零壹拾 壹萬貳仟參佰肆拾伍",
        ),
        (
            JapaneseFormal,
            "壱 弐 参 九 壱拾 壱拾壱 弐拾 弐拾壱 九拾九 壱百 壱百壱 壱百壱拾 壱百壱拾壱 \
             壱阡壱 壱阡壱拾 壱萬弐阡参百四拾伍",
        ),
        (
            Korean,
            "일 이 삼 구 십 십일 이십 이십일 구십구 백 백일 백십 백십일 천일 천십 \
             만이천삼백사십오",
        ),
    ] {
        assert_eq!(of(&FAR, format), expected);
    }
    const NEAR: [u32; 9] = [1, 2, 3, 10, 11, 14, 15, 46, 49];
    for (format, expected) in [
        (Circled, "① ② ③ ⑩ ⑪ ⑭ ⑮ ㊻ ㊾"),
        (Stems, "甲 乙 丙 癸 11 14 15 46 49"),
        (Branches, "子 丑 寅 酉 戌 14 15 46 49"),
        (Katakana, "ア イ ウ コ サ セ ソ ン アウ"),
        (Iroha, "イ ロ ハ ヌ ル カ ヨ セ イイ"),
        (Hangul, "가 나 다 차 카 하 가가 다라 다사"),
        (Consonants, "ㄱ ㄴ ㄷ ㅊ ㅋ ㅎ ㄱㄱ ㄷㄹ ㄷㅅ"),
    ] {
        assert_eq!(of(&NEAR, format), expected);
    }
    // The ends of what each can write.
    assert_eq!(
        of(&[0, 20, 21, 35, 36, 50, 51], Circled),
        "0 ⑳ ㉑ ㉟ ㊱ ㊿ 51"
    );
    assert_eq!(of(&[0, 10_001, 100_000], Counting), "0 一万零一 十万");
    assert_eq!(of(&[10_000, 110_000], Korean), "만 십일만");
    assert_eq!(
        of(&[99_999_999, 100_000_000], Korean),
        "구천구백구십구만구천구백구십구 100000000"
    );
    assert_eq!(of(&[0, 12, 13], Branches), "0 亥 13");
}

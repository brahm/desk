// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Tables laid out: the fills of the parts of a table and of alternating
//! rows, text that does not fit in its cell, comments and sizes.

use std::sync::Arc;

use desk_layout::{
    CellLayout, CellMark, EditedCell, TableLayout, lay_out_table, table_size, with_edited_cell,
};
use desk_model::table::{ErrorKind, Format, Locale, Rgba, VAlign};
use desk_model::{Document, Table};
use desk_text::TextSystem;

fn lay_out(table: &Table) -> TableLayout {
    let document = Document::new_word_processing();
    lay_out_table(
        &document,
        table,
        &mut TextSystem::new(),
        &Locale::pt_br(),
        0.0,
        &desk_text::FieldValues::default(),
    )
}

fn cell(layout: &TableLayout, row: u32, col: u32) -> &desk_layout::CellLayout {
    layout
        .cells
        .iter()
        .find(|c| c.row == row && c.col == col)
        .expect("the cell is laid out")
}

#[test]
fn tab_14_alternating_rows_take_their_color() {
    let mut table = Table::new(5, 3);
    let gray = Rgba::rgb(0xee, 0xee, 0xee);
    table.style.alternating = Some(gray);
    let layout = lay_out(&table);
    // The first row of the body keeps its fill, the second takes the
    // color, the third does not.
    let fills: Vec<bool> = (1..4)
        .map(|r| {
            cell(&layout, r, 1)
                .fill
                .as_ref()
                .and_then(desk_model::Fill::one_color)
                .is_some_and(|f| f.r == 0xee && f.g == 0xee)
        })
        .collect();
    assert_eq!(fills, [false, true, false]);
}

/// B-122, T061 (AC-15): rows that keep their height cut the text after its
/// first lines, and the one being typed in grows.
#[test]
fn b122_ac15_rows_that_keep_their_height_cut_their_text() {
    let pt = Locale::pt_br();
    let mut table = Table::new(4, 2);
    table.type_text(1, 1, &"palavra ".repeat(40), &pt);
    let grown = lay_out(&table).height();
    table.options.fixed_rows = true;
    for (align, name) in [(VAlign::Top, "top"), (VAlign::Middle, "middle")] {
        table.cell_mut(1, 1).style.v_align = align;
        let laid = lay_out(&table);
        let text = cell(&laid, 1, 1);
        let height = table.height(1) as f32 / 1000.0;
        assert!((text.rect.3 - height).abs() < 0.01, "{name}");
        assert!(text.overflow, "{name}");
        // Its first line shows.
        assert!(text.lines[0].origin.1 >= text.rect.1, "{name}");
    }
    assert!(lay_out(&table).height() < grown);
    // What each row needs, whatever it is set to be.
    table.set_height(3, 90_000);
    let document = Document::new_word_processing();
    let needs = desk_layout::row_needs(&document, &table, &mut TextSystem::new());
    assert!(needs[1] > 60.0 && needs[3] < 30.0, "{needs:?}");
    // The row being typed in grows, and the others do not.
    let mut editor = desk_model::Editor::new(document);
    (editor.edit("Table", |edit| {
        let frame = desk_model::Frame::from_pt(50.0, 50.0, 300.0, 100.0);
        let kind = desk_model::ObjectKind::Table(Arc::new(table));
        let id = edit.new_id();
        edit.add_object(desk_model::Object::new(id, kind, frame))
    }))
    .unwrap();
    let (_, laid) = typed(editor.document(), (2, 0), &"word ".repeat(60));
    let height = |row: usize| laid.rows[row + 1] - laid.rows[row];
    assert!(height(2) > 60.0 && height(1) < 30.0, "{:?}", laid.rows);
    assert!(!cell(&laid, 2, 0).overflow);
}

#[test]
fn tab_20_text_too_long_for_its_cell_is_marked() {
    let mut table = Table::new(3, 3);
    let pt = Locale::pt_br();
    table.type_text(1, 1, &"palavra ".repeat(40), &pt);
    // Text that does not wrap runs into the empty cell beside it, and is
    // cut with the mark when that cell is not empty.
    let mut cut = table.clone();
    cut.cell_mut(1, 1).style.wrap = false;
    assert!(!cell(&lay_out(&cut), 1, 1).overflow);
    cut.type_text(1, 2, "7", &pt);
    assert!(cell(&lay_out(&cut), 1, 1).overflow);
    // With the text wrapped the row grows to hold it.
    let wrapped = lay_out(&table);
    let short = lay_out(&Table::new(3, 3));
    let height = |l: &TableLayout| l.rows[2] - l.rows[1];
    assert!(height(&wrapped) > height(&short) * 2.0);
    assert!(!cell(&wrapped, 1, 1).overflow);
}

#[test]
fn tab_03_a_table_scaled_by_its_handle_keeps_its_proportions() {
    let document = Document::new_word_processing();
    let mut system = TextSystem::new();
    let mut table = Table::new(3, 3);
    table.set_width(0, 40_000);
    let (w, _) = table_size(&document, &table, &mut system);
    table.scale_width((w * 2000.0) as u32);
    let (w2, _) = table_size(&document, &table, &mut system);
    assert!((w2 - 2.0 * w).abs() < 1.0, "{w} {w2}");
    assert_eq!(table.width(1), table.width(2));
    assert!(table.width(0) < table.width(1));
}

#[test]
fn tab_04_each_part_of_the_table_takes_the_fill_of_its_style() {
    let mut table = Table::new(5, 3);
    table.set_footer_rows(1).unwrap();
    let (header_row, header_col, footer, body) = (
        Rgba::rgb(0x10, 0x20, 0x30),
        Rgba::rgb(0x40, 0x50, 0x60),
        Rgba::rgb(0x70, 0x80, 0x90),
        Rgba::rgb(0xa0, 0xb0, 0xc0),
    );
    table.style.header_row_fill = Some(header_row);
    table.style.header_column_fill = Some(header_col);
    table.style.footer_fill = Some(footer);
    table.style.body_fill = Some(body);
    // A cell with a fill of its own keeps it over the style.
    let own = Rgba::rgb(0xff, 0x00, 0x00);
    table.cell_mut(2, 2).style.fill = Some(desk_model::table::CellFill::Color(own));
    let layout = lay_out(&table);
    let fill = |r, c| {
        let fill = cell(&layout, r, c).fill.as_ref()?.one_color()?;
        Some((fill.r, fill.g, fill.b))
    };
    let rgb = |c: Rgba| Some((c.r, c.g, c.b));
    assert_eq!(fill(0, 1), rgb(header_row));
    assert_eq!(fill(2, 0), rgb(header_col));
    assert_eq!(fill(4, 1), rgb(footer));
    assert_eq!(fill(1, 1), rgb(body));
    assert_eq!(fill(2, 2), rgb(own));
}

#[test]
fn pxv_15_the_title_shows_centered_and_outlined() {
    let mut table = Table::new(3, 3);
    table.name = "Table 1".into();
    table.options.show_name = true;
    // As the name of Desk Tables: at the left, with no line around it.
    let left = lay_out(&table);
    let first = &left.name[0];
    assert!(first.origin.0 + first.line.x < 1.0);
    assert_eq!(left.name_outline, None);
    // As the title of Pages 15: in the middle, the line around it with
    // Outline Table Title, and the cells below both.
    table.options.name_centered = true;
    table.options.name_outline = true;
    let titled = lay_out(&table);
    let line = &titled.name[0];
    let (start, end) = (
        line.origin.0 + line.line.x,
        line.origin.0 + line.line.x + line.line.width,
    );
    let width = titled.width();
    assert!(((start + end) / 2.0 - width / 2.0).abs() < 2.0);
    let (x, y, w, h) = titled.name_outline.expect("a line around the title");
    assert_eq!((x, y, w), (0.0, 0.0, width));
    assert!(h > 0.0 && h <= titled.rows[0]);
}

#[test]
fn tab_23_merged_cells_down_are_lines_of_one_paragraph() {
    // Pages 15.4 joins the texts of merged cells down with a line break
    // (W131): two lines in the cell, one paragraph in the file.
    let pt = Locale::pt_br();
    let mut table = Table::new(3, 2);
    table.type_text(1, 0, "um", &pt);
    table.type_text(2, 0, "dois", &pt);
    table
        .merge(desk_model::table::Area::between((1, 0), (2, 0)), &pt)
        .unwrap();
    assert_eq!(table.source_text(1, 0, &pt), "um\u{2028}dois");
    let layout = lay_out(&table);
    assert_eq!(cell(&layout, 1, 0).lines.len(), 2);
}

#[test]
fn w106_objects_in_a_cell_go_under_its_text_no_wider_than_it() {
    use desk_model::{Anchor, Frame, Object, ObjectKind, Shape};
    let mut document = Document::new_word_processing();
    let mut wide = Object::new(
        document.new_id(),
        ObjectKind::Shape(Shape::Rectangle),
        Frame::from_pt(0.0, 0.0, 300.0, 150.0),
    );
    wide.anchor = Anchor::InText;
    let mut small = Object::new(
        document.new_id(),
        ObjectKind::Shape(Shape::Ellipse),
        Frame::from_pt(0.0, 0.0, 20.0, 10.0),
    );
    small.anchor = Anchor::InText;
    let (wide_id, small_id) = (wide.id, small.id);
    for object in [wide, small] {
        let index = document.objects().len();
        document
            .apply(desk_model::Op::InsertObject { index, object })
            .unwrap();
    }
    let mut table = Table::new(2, 2);
    table.type_text(1, 1, "Texto", &Locale::pt_br());
    let plain = lay_out_table(
        &document,
        &table,
        &mut TextSystem::new(),
        &Locale::pt_br(),
        0.0,
        &desk_text::FieldValues::default(),
    );
    table.cell_mut(1, 1).objects = [wide_id.nonzero(), small_id.nonzero()].into();
    let layout = lay_out_table(
        &document,
        &table,
        &mut TextSystem::new(),
        &Locale::pt_br(),
        0.0,
        &desk_text::FieldValues::default(),
    );
    let laid = cell(&layout, 1, 1);
    let ids: Vec<_> = laid.objects.iter().map(|(id, _)| *id).collect();
    assert_eq!(ids, [wide_id, small_id]);
    let (_, (x, y, w, h)) = laid.objects[0];
    let (left, right) = (layout.cols[1], layout.cols[2]);
    // The wide one takes the width of the cell, keeping its shape.
    assert!(x >= left && x + w <= right + 0.01, "{x} {w} {left} {right}");
    assert!((w / h - 2.0).abs() < 0.01, "{w} {h}");
    // Under the text, the small one under it, and the row grows to hold
    // them both.
    let text_bottom = laid.lines.iter().map(|l| l.origin.1).fold(0.0f32, f32::max);
    assert!(y > text_bottom, "{y} {text_bottom}");
    assert!(laid.objects[1].1.1 >= y + h);
    let grown = layout.rows[2] - layout.rows[1];
    let before = plain.rows[2] - plain.rows[1];
    assert!(grown >= before + h + 10.0, "{grown} {before}");
}

#[test]
fn w139_a_table_from_right_to_left_has_its_first_column_on_the_right() {
    // Columns of 72, 100 and 50 points, with a cell merged over the last
    // two in the second row: from right to left, each is as far from the
    // right edge as it is from the left from left to right.
    let mut ltr = Table::new(3, 3);
    ltr.set_width(1, 100_000);
    ltr.set_width(2, 50_000);
    ltr.type_text(0, 0, "um", &Locale::pt_br());
    ltr.merge(
        desk_model::table::Area::between((1, 1), (1, 2)),
        &Locale::pt_br(),
    )
    .unwrap();
    let mut rtl = ltr.clone();
    rtl.options.right_to_left = true;
    let (left, right) = (lay_out(&ltr), lay_out(&rtl));
    let width = left.width();
    assert_eq!(right.width(), width);
    for c in &left.cells {
        let (x, y, w, h) = c.rect;
        let mirrored = cell(&right, c.row, c.col).rect;
        assert!((mirrored.0 - (width - x - w)).abs() < 0.01, "{c:?}");
        assert_eq!((mirrored.1, mirrored.2, mirrored.3), (y, w, h));
    }
    // The text of the first cell moves with it; the edges of the columns
    // go from the right, and a cell is found where it is drawn.
    let text = &cell(&right, 0, 0).lines[0];
    assert!(text.origin.0 >= width - 72.0, "{}", text.origin.0);
    assert_eq!(right.col_x(0), width);
    assert_eq!(right.col_x(3), 0.0);
    assert_eq!(right.cell_at(width - 1.0, 1.0), Some((0, 0)));
    assert_eq!(right.cell_at(1.0, 1.0), Some((0, 2)));
    assert_eq!(
        right.cell_rect(0, 2),
        Some((0.0, right.rows[0], 50.0, 20.0))
    );
}

#[test]
fn w139_text_of_a_table_from_right_to_left_starts_on_the_right() {
    // Text starts on the right of its cell and numbers end on its left;
    // text too long for its cell runs on into the empty cell on its
    // left, as it runs into the one on its right from left to right.
    let mut table = Table::new(2, 3);
    table.options.right_to_left = true;
    table.type_text(1, 0, "um", &Locale::pt_br());
    table.type_text(1, 1, "12", &Locale::pt_br());
    table.type_text(
        0,
        0,
        "uma legenda longa demais para a coluna",
        &Locale::pt_br(),
    );
    table.cell_mut(0, 0).style.wrap = false;
    let layout = lay_out(&table);
    let pad = table.style.padding as f32 / 1000.0;
    let ends = |row, col| {
        let c = cell(&layout, row, col);
        // Where the glyphs of its first line start and end.
        let line = &c.lines[0];
        let start = line.line.runs.iter().map(|r| r.x).fold(f32::MAX, f32::min);
        let end = line
            .line
            .runs
            .iter()
            .map(|r| r.x + r.advance)
            .fold(0.0, f32::max);
        (c.rect, line.origin.0 + start, line.origin.0 + end)
    };
    let (rect, _, end) = ends(1, 0);
    assert!(
        (end - (rect.0 + rect.2 - pad)).abs() < 0.5,
        "{end} {rect:?}"
    );
    let (rect, start, _) = ends(1, 1);
    assert!((start - (rect.0 + pad)).abs() < 0.5, "{start} {rect:?}");
    let long = cell(&layout, 0, 0);
    assert!(!long.overflow);
    let (rect, start, end) = ends(0, 0);
    assert!(start < rect.0 && (end - (rect.0 + rect.2 - pad)).abs() < 0.5);
}

/// B-317 (B-317-text-of-cells AC-5), T082. A cell lays out its paragraphs as
/// a box of text does, each with its look, over that of the cell.
#[test]
fn b317_ac5_a_cell_lays_out_its_paragraphs() {
    use desk_model::table::Content;
    use desk_model::{
        Alignment, CELL_STYLE, CharAttrs, Length, NodeId, ParaAttrs, Paragraph, RichText, Run,
    };
    let paragraph = |text, attrs, size: Option<i32>| {
        let letters = CharAttrs {
            font_size: size.map(Length::from_millipoints),
            ..CharAttrs::default()
        };
        let runs = [Run::with_attrs(text, None, letters)];
        Paragraph::from_runs(NodeId::new(1).unwrap(), CELL_STYLE, attrs, runs).unwrap()
    };
    let centered = ParaAttrs {
        alignment: Some(Alignment::Center),
        ..ParaAttrs::default()
    };
    let mut table = Table::new(3, 2);
    table.type_text(1, 1, "Rice\nBeans", &Locale::pt_br());
    let plain = lay_out(&table);
    let text = RichText::from_paragraphs([
        paragraph("Rice", ParaAttrs::default(), None),
        paragraph("Beans", centered, Some(20_000)),
    ]);
    table.set_content(1, 1, Content::Text(text));
    let layout = lay_out(&table);
    let (before, after) = (cell(&plain, 1, 1), cell(&layout, 1, 1));
    assert_eq!(after.lines.len(), 2);
    // The first paragraph looks as the cell, so it is where it was.
    assert_eq!(after.lines[0].origin, before.lines[0].origin);
    let (left, _, width, _) = after.rect;
    let line = &after.lines[1];
    let start = line.origin.0 + line.line.caret_x(line.line.range.start);
    let end = line.origin.0 + line.line.caret_x(line.line.range.end);
    let middle = (start + end) / 2.0;
    assert!((middle - left - width / 2.0).abs() < 0.5, "{start} {end}");
    // The row grows with the letters of 20 points.
    let height = |layout: &TableLayout| layout.rows[2] - layout.rows[1];
    assert!(height(&layout) > height(&plain) + 8.0);
}

/// B-317 (B-317-text-of-cells AC-3), NS-1747. A cell set from right to left
/// starts its text on the right and ends its numbers on the left, and its
/// paragraphs have the space set between them.
#[test]
fn b317_ac3_a_cell_has_a_direction_and_spacing_of_its_own() {
    use desk_model::{CellLook, Direction, Length, ParaAttrs, cell_sample};
    let mut table = Table::new(3, 3);
    let locale = Locale::pt_br();
    table.type_text(1, 1, "Rice\nBeans", &locale);
    table.type_text(2, 1, "12", &locale);
    let before = lay_out(&table);
    for row in 1..3 {
        let style = &mut table.cell_mut(row, 1).style;
        let sample = cell_sample(style).with_attrs(&ParaAttrs {
            direction: Some(Direction::RightToLeft),
            space_before: Some(Length::from_points(9)),
            ..ParaAttrs::default()
        });
        style.text = CellLook::of(&sample);
    }
    let after = lay_out(&table);
    // How far the text is from the left side of its cell and from the right.
    let sides = |layout: &TableLayout, row| {
        let cell = cell(layout, row, 1);
        let line = &cell.lines[0];
        let x = |at| line.origin.0 + line.line.caret_x(at);
        let (a, b) = (x(line.line.range.start), x(line.line.range.end));
        let (left, _, width, _) = cell.rect;
        (a.min(b) - left, left + width - a.max(b))
    };
    let ((left, _), (_, right)) = (sides(&before, 1), sides(&after, 1));
    assert!((left - right).abs() < 0.5, "text: {left} {right}");
    let ((_, right), (left, _)) = (sides(&before, 2), sides(&after, 2));
    assert!((left - right).abs() < 0.5, "number: {left} {right}");
    let height = |layout: &TableLayout| layout.rows[2] - layout.rows[1];
    let more = height(&after) - height(&before);
    assert!((more - 9.0).abs() < 0.5, "{more}");
}

/// B-317, NS-0427. The room between the borders of a cell and its text is its
/// own, or that of the table, and its row grows with it.
#[test]
fn b317_a_cell_has_an_inset_of_its_own() {
    let mut table = Table::new(2, 2);
    for col in 0..2 {
        table.type_text(1, col, "Rice", &Locale::pt_br());
    }
    let before = lay_out(&table);
    table.cell_mut(1, 1).style.inset = Some(20_000);
    let after = lay_out(&table);
    let moved = |col| {
        let at = |layout: &TableLayout| cell(layout, 1, col).lines[0].origin;
        (at(&after).0 - at(&before).0, at(&after).1 - at(&before).1)
    };
    assert_eq!((moved(0), moved(1)), ((0.0, 0.0), (16.0, 16.0)));
    let height = |layout: &TableLayout| layout.rows[2] - layout.rows[1];
    assert!(height(&after) > 40.0 && height(&after) > height(&before));
    // No file makes one without end.
    table.cell_mut(1, 1).style.inset = Some(u32::MAX);
    assert_eq!(table.inset(1, 1), desk_model::table::MAX_INSET);
}

/// The document with a table on its page, laid out while `text` is typed in
/// a cell.
fn typed(document: &Document, cell: (u32, u32), text: &str) -> (Arc<EditedCell>, TableLayout) {
    let object = document.objects().iter().next().unwrap();
    let desk_model::ObjectKind::Table(table) = &object.kind else {
        panic!("a table")
    };
    let edited = Arc::new(EditedCell {
        table: object.id,
        cell,
        text: desk_model::RichText::Plain(text.into()),
        values: Arc::new(table.values(0.0, &document.locale())),
        numeric: false,
    });
    let layout = with_edited_cell(edited.clone(), || {
        desk_layout::paginate(document, &mut TextSystem::new())
    });
    let mut objects = layout.pages[0].objects.iter();
    let laid = objects.find_map(|o| o.table.clone()).unwrap();
    (edited, (*laid).clone())
}

/// The length of the text that a cell shows, and where its lines are.
fn shown(layout: &TableLayout, at: (u32, u32)) -> (usize, Vec<(f32, f32)>) {
    let lines = &cell(layout, at.0, at.1).lines;
    let length = lines.iter().map(|line| line.line.range.len()).sum();
    (length, lines.iter().map(|line| line.origin).collect())
}

/// B-317-text-of-cells AC-3, AC-8: a letter typed in a cell changes that cell
/// alone while the row keeps its height, and the formulas wait.
#[test]
fn b317_a_letter_typed_lays_out_its_cell_alone() {
    let mut table = Table::new(4, 3);
    let us = Locale::en_us();
    table.type_text(1, 1, "5", &us);
    table.type_text(2, 1, "=B2*2", &us);
    table.type_text(3, 0, &"long text ".repeat(6), &us);
    table.cell_mut(3, 0).style.wrap = false;
    let mut editor = desk_model::Editor::new(Document::new_page_layout());
    (editor.edit("Table", |edit| {
        let frame = desk_model::Frame::from_pt(50.0, 50.0, 300.0, 100.0);
        let kind = desk_model::ObjectKind::Table(Arc::new(table));
        let mut object = desk_model::Object::new(edit.new_id(), kind, frame);
        object.anchor = desk_model::Anchor::Page(0);
        edit.insert_object(0, object)
    }))
    .unwrap();
    let document = editor.document();
    let object = document.objects().iter().next().unwrap();
    let desk_model::ObjectKind::Table(table) = &object.kind else {
        panic!("a table")
    };
    let retype = |layout: &mut Arc<TableLayout>, edited: &EditedCell| {
        let numbers = desk_text::FieldValues::default();
        layout.retype(document, table, edited, &numbers, &mut TextSystem::new())
    };
    let mut layout = Arc::new(typed(document, (1, 1), "57").1);
    // What reads the cell shows its value from before.
    assert_eq!(shown(&layout, (1, 1)).0, 2);
    assert_eq!(shown(&layout, (2, 1)).0, "10".len());
    let (edited, whole) = typed(document, (1, 1), "57 apples");
    assert!(retype(&mut layout, &edited));
    for at in [(1, 1), (2, 1), (3, 0)] {
        assert_eq!(shown(&layout, at), shown(&whole, at));
    }
    // A text that wraps makes its row grow, and moves the others.
    let (edited, whole) = typed(document, (1, 1), &"57 apples ".repeat(8));
    assert!(!retype(&mut layout, &edited));
    assert!(whole.height() > layout.height());
    // One in an empty cell cuts the text that ran into it.
    let mut layout = Arc::new(typed(document, (3, 1), "").1);
    assert!(!cell(&layout, 3, 0).overflow);
    let (edited, whole) = typed(document, (3, 1), "x");
    assert!(!retype(&mut layout, &edited));
    assert!(cell(&whole, 3, 0).overflow);
}

/// B-343: an edit of a large table lays out the cells that it changed, and the
/// table is as one laid out whole.
#[test]
fn b343_an_edit_lays_out_the_cells_that_it_changed() {
    use desk_model::table::{Area, Content};
    use desk_model::{Anchor, Editor, Frame, Object, ObjectKind, Picture};
    type Change = (&'static str, fn(&mut Table));

    let us = Locale::en_us();
    let mut table = Table::new(200, 4);
    for row in 1..200 {
        for col in 0..3 {
            let text = format!(
                "Word {row} of {col} {}",
                "and more ".repeat(row as usize % 4)
            );
            table.set_content(row, col, Content::Text(text.as_str().into()));
        }
        table.type_text(row, 3, &format!("=LEN(A{})", row + 1), &us);
    }
    table.style.alternating = Some(desk_model::Rgba::rgb(9, 9, 9));
    let mut editor = Editor::new(Document::new_page_layout());
    let id = editor
        .edit("Table", |edit| {
            let id = edit.new_id();
            let frame = Frame::from_pt(50.0, 50.0, 300.0, 100.0);
            let mut object = Object::new(id, ObjectKind::Table(Arc::new(table)), frame);
            object.anchor = Anchor::Page(0);
            edit.insert_object(0, object)?;
            let svg = "<svg xmlns='http://www.w3.org/2000/svg' width='40' height='90'/>";
            let picture = Picture::from_svg(svg.as_bytes().to_vec(), 40.0, 90.0).unwrap();
            let frame = Frame::from_pt(0.0, 0.0, 40.0, 90.0);
            let mut picture = Object::new(edit.new_id(), ObjectKind::Image(picture), frame);
            picture.anchor = Anchor::Page(0);
            let held = picture.id;
            edit.insert_object(1, picture)?;
            edit.put_object_in_cell(held, id, (5, 1))?;
            Ok(id)
        })
        .unwrap();
    let laid = |document: &Document, system: &mut TextSystem| {
        let layout = desk_layout::paginate(document, system);
        let placed = layout.pages[0].objects.iter().find(|o| o.object.id == id);
        placed.unwrap().table.clone().unwrap()
    };
    // Another text system has other fonts, and takes nothing from the first.
    let (mut one, mut other) = (TextSystem::new(), TextSystem::new());
    let mut before = laid(editor.document(), &mut one);
    let kept = |now: &TableLayout, before: &TableLayout| {
        let same = |cell: &Arc<CellLayout>| before.cells.iter().any(|was| Arc::ptr_eq(cell, was));
        now.cells.iter().filter(|cell| same(cell)).count()
    };
    // All but the one with the picture.
    assert_eq!(kept(&laid(editor.document(), &mut one), &before), 799);
    let text = |layout: &TableLayout, at: (u32, u32)| -> String {
        let lines = cell(layout, at.0, at.1).lines.iter();
        let runs = lines.flat_map(|line| &line.line.runs);
        runs.map(|run| run.text.as_str()).collect()
    };
    let changes: [Change; 19] = [
        ("a picture in another cell", |t| {
            let held = t.cell(5, 1).objects.clone();
            assert_eq!(held.len(), 1);
            t.cell_mut(6, 1).objects = held;
            t.cell_mut(5, 1).objects = [].into();
        }),
        ("a picture deleted", |t| {
            t.cell_mut(6, 1).objects = [].into()
        }),
        ("a text", |t| {
            t.set_content(50, 1, Content::Text("Other".into()))
        }),
        ("the fill of a column", |t| {
            let blue = desk_model::Fill::Color(desk_model::Rgba::rgb(0, 0, 255));
            for row in 1..200 {
                t.cell_mut(row, 1).style.fill = Some(blue.clone());
            }
        }),
        ("the format of a column", |t| {
            for row in 1..200 {
                let format = Format::Percent {
                    decimals: Some(1),
                    thousands: false,
                    negative: desk_model::table::Negative::Minus,
                };
                t.cell_mut(row, 3).set_format(format, &Locale::en_us());
            }
        }),
        ("a result", |t| {
            t.set_content(62, 0, Content::Text("yy".into()))
        }),
        ("a row added at the top", |t| t.insert_rows(1, 1).unwrap()),
        ("a row deleted at the top", |t| t.delete_rows(2, 1).unwrap()),
        ("a text of a formula", |t| {
            t.set_content(60, 0, Content::Text("x".into()))
        }),
        ("a taller row", |t| {
            let text = "tall ".repeat(60);
            t.set_content(70, 2, Content::Text(text.as_str().into()));
        }),
        ("rows added", |t| t.insert_rows(80, 3).unwrap()),
        ("rows deleted", |t| t.delete_rows(20, 2).unwrap()),
        ("the height of a row", |t| t.set_height(90, 60_000)),
        ("a look", |t| t.cell_mut(100, 1).style.wrap = false),
        ("the text beside it", |t| {
            t.set_content(100, 2, Content::Empty)
        }),
        ("a header", |t| t.set_header_rows(3).unwrap()),
        ("the look of the table", |t| t.style.font_size = 14_000),
        ("a width", |t| t.set_width(1, 40_000)),
        ("merged cells", |t| {
            let area = Area {
                row: 110,
                col: 1,
                rows: 3,
                cols: 2,
            };
            t.merge(area, &Locale::en_us()).unwrap();
        }),
    ];
    for (what, change) in changes {
        editor
            .edit("Change", |edit| {
                let mut object = edit.document().objects().get(id).unwrap().clone();
                let ObjectKind::Table(table) = &mut object.kind else {
                    unreachable!()
                };
                change(Arc::make_mut(table));
                edit.replace_object(object)
            })
            .unwrap();
        let now = laid(editor.document(), &mut one);
        let whole = laid(editor.document(), &mut other);
        assert_eq!(now.cells.len(), whole.cells.len(), "{what}");
        for (cell, right) in now.cells.iter().zip(&whole.cells) {
            let at = (cell.row, cell.col);
            assert_eq!(at, (right.row, right.col), "{what}");
            assert_eq!(
                (&cell.fill, cell.overflow, cell.objects.len()),
                (&right.fill, right.overflow, right.objects.len()),
                "{what} {at:?}"
            );
            let near = |a: f32, b: f32| (a - b).abs() < 0.01;
            assert!(near(cell.rect.1, right.rect.1) && near(cell.rect.3, right.rect.3));
            let (lines, rights) = (shown(&now, at), shown(&whole, at));
            assert_eq!(lines.0, rights.0, "{what} {at:?}");
            assert_eq!(text(&now, at), text(&whole, at), "{what} {at:?}");
            let places = lines.1.iter().zip(&rights.1);
            for (line, right) in places {
                assert!(
                    near(line.0, right.0) && near(line.1, right.1),
                    "{what} {at:?}"
                );
            }
        }
        // The other cells of the rows are the same, and not ones like them.
        let same = match what {
            "a text" => 799,
            "the fill of a column" | "the format of a column" => 601,
            "a result" => 798,
            _ => 0,
        };
        assert!(kept(&now, &before) >= same, "{what}");
        before = now;
    }
}

/// T088, T089 (B-122-cell-formats AC-19): a checkbox and stars take the
/// place of the value, at the size of the letters, and no more than their
/// cell has room for.
#[test]
fn b122_t088_t089_a_checkbox_and_stars_show_in_place_of_the_value() {
    let en = Locale::en_us();
    let mut table = Table::new(3, 2);
    table.cell_mut(1, 0).set_format(Format::Checkbox, &en);
    table.type_text(1, 0, "1", &en);
    table.cell_mut(1, 1).set_format(Format::Rating, &en);
    table.type_text(1, 1, "2.5", &en);
    let laid = lay_out(&table);
    let mark = |laid: &TableLayout, col| {
        let cell = cell(laid, 1, col);
        assert!(cell.lines.is_empty() && !cell.overflow);
        (cell.mark.unwrap(), cell.rect)
    };
    let (check, rect) = mark(&laid, 0);
    assert_eq!(check.mark, CellMark::Checkbox(true));
    let (x, _, w, h) = check.rect;
    assert!((w - h).abs() < 0.01 && w > 8.0, "{check:?}");
    // In the middle of its cell, and the stars at its start.
    assert!((x + w / 2.0 - rect.2 / 2.0).abs() < 0.01);
    let (stars, rect) = mark(&laid, 1);
    assert_eq!(stars.mark, CellMark::Stars(2.5));
    assert!((stars.rect.0 - 4.0).abs() < 0.01 && stars.rect.2 > 40.0);
    let at = |along: f32| {
        let x = rect.0 + stars.rect.0 + stars.rect.2 * along;
        cell(&laid, 1, 1).along_mark(x, rect.1 + rect.3 / 2.0)
    };
    assert!((at(0.5).unwrap() - 0.5).abs() < 0.001);
    assert_eq!((at(-0.1), at(1.1)), (None, None));
    // In a narrow column they get smaller, and larger letters make both and
    // their row larger.
    table.set_width(1, 30_000);
    let narrow = mark(&lay_out(&table), 1).0;
    assert!((narrow.rect.2 - 22.0).abs() < 0.01, "{narrow:?}");
    table.cell_mut(1, 0).style.text = desk_model::CellLook::default();
    table.cell_mut(1, 0).style.text.change_letters(|letters| {
        letters.font_size = Some(desk_model::Length::from_pt(40.0));
    });
    let large = lay_out(&table);
    assert!((mark(&large, 0).0.rect.2 - 44.0).abs() < 0.01);
    assert!(mark(&large, 0).1.3 >= 52.0);
    // The result of a formula shows as the control, and an error as itself.
    table.type_text(1, 0, "=1=1", &en);
    assert_eq!(mark(&lay_out(&table), 0).0.mark, CellMark::Checkbox(true));
    table.type_text(1, 0, "=1/0", &en);
    let error = CellMark::Error(ErrorKind::DivisionByZero);
    assert_eq!(mark(&lay_out(&table), 0).0.mark, error);
}

/// T109 AC-1, T109 AC-2, T109 AC-8 (docs/specs/T109-formula-errors.md): an
/// error takes the place of the value, in the middle of the cell whatever its
/// alignment, and a warning stands in the corner beside the value.
#[test]
fn t109_an_error_and_a_warning_show_their_marks() {
    let en = Locale::en_us();
    let mut table = Table::new(3, 3);
    table.type_text(1, 1, "=1/0", &en);
    table.cell_mut(1, 1).style.v_align = VAlign::Top;
    table.set_height(1, 60_000);
    table.type_text(1, 2, "=DURATION(0,1)+1", &en);
    let laid = lay_out(&table);
    let error = cell(&laid, 1, 1);
    let mark = error.mark.unwrap();
    assert_eq!(mark.mark, CellMark::Error(ErrorKind::DivisionByZero));
    assert!(error.lines.is_empty() && !error.overflow && !error.warns);
    let (x, y, w, h) = mark.rect;
    assert!((x + w / 2.0 - error.rect.2 / 2.0).abs() < 0.01);
    assert!((y + h / 2.0 - error.rect.3 / 2.0).abs() < 0.01);
    let middle = (error.rect.0 + x + w / 2.0, error.rect.1 + y + h / 2.0);
    assert!(error.on_message(middle.0, middle.1));
    assert!(!error.on_message(error.rect.0 + 1.0, error.rect.1 + 1.0));
    let warned = cell(&laid, 1, 2);
    assert!(warned.warns && warned.mark.is_none() && !warned.lines.is_empty());
    assert!(warned.on_message(warned.rect.0 + 1.0, warned.rect.1 + 1.0));
    assert!(!warned.on_message(warned.rect.0 + 20.0, warned.rect.1 + 5.0));
}

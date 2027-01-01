// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Spreadsheets saved as ODS and read back (SF-13).

use std::sync::Arc;

use desk_chart::{Chart, ChartKind};
use desk_filters::{read_ods, read_odt, write_ods_with_thumbnail, write_odt};
use desk_model::{Anchor, Document, Editor, Frame, NodeId, Object, ObjectKind, Shape};
use desk_odf as odf;
use desk_table::{Content, Locale};

/// A spreadsheet of two sheets: the first with two tables, the second
/// with a table, a chart and a shape in front of the table.
fn spreadsheet() -> Document {
    let mut editor = Editor::new(Document::new_spreadsheet("Sheet", "Table"));
    let first = editor.document().sheets().unwrap()[0].id;
    let id = |editor: &Editor, sheet: NodeId| editor.document().sheet_objects(sheet)[0].id;
    let table = id(&editor, first);
    editor
        .edit("Fill", |edit| {
            edit.rename_table(table, "Costs")?;
            edit.add_sheet(Some(first), "Sheet", "Table")?;
            edit.insert_table(first, "Table", 3, 2)
        })
        .unwrap();
    let second = editor.document().sheets().unwrap()[1].id;
    let mut document = editor.document().clone();
    // Values, a formula and a merged cell in the first table.
    let object = document.objects().get(table).unwrap().clone();
    let ObjectKind::Table(cells) = &object.kind else {
        unreachable!()
    };
    let mut cells = desk_model::Table::clone(cells);
    let locale = Locale::en_us();
    cells.type_text(1, 1, "12.5", &locale);
    cells.type_text(2, 1, "7", &locale);
    cells.type_text(1, 0, "Rent", &locale);
    cells.set_content(3, 1, Content::Formula("=SUM(B2:B3)".into()));
    let mut object = object.clone();
    object.kind = ObjectKind::Table(Arc::new(cells));
    document
        .apply(desk_model::Op::ReplaceObject { object })
        .unwrap();
    let mut editor = Editor::new(document);
    editor
        .edit("Objects", |edit| {
            let mut chart = Object::new(
                edit.new_id(),
                ObjectKind::Chart(Arc::new(Chart::new(ChartKind::Bar))),
                Frame::from_pt(400.0, 40.0, 300.0, 200.0),
            );
            chart.anchor = Anchor::Sheet(second);
            edit.add_object(chart)?;
            let mut shape = Object::new(
                edit.new_id(),
                ObjectKind::Shape(Shape::Rectangle),
                Frame::from_pt(50.0, 60.0, 100.0, 40.0),
            );
            shape.anchor = Anchor::Sheet(second);
            edit.add_object(shape)
        })
        .unwrap();
    editor.document().clone()
}

/// An object of a sheet, by kind, place and size, with its table.
type Kept = (String, Frame, Option<desk_model::Table>);

/// What a spreadsheet holds that saving keeps: each sheet by name, with
/// its objects in order.
fn content(document: &Document) -> Vec<(String, Vec<Kept>)> {
    document
        .sheets()
        .unwrap()
        .iter()
        .map(|sheet| {
            let objects = document
                .sheet_objects(sheet.id)
                .iter()
                .map(|o| {
                    let (kind, table) = match &o.kind {
                        ObjectKind::Table(t) => ("table", Some(desk_model::Table::clone(t))),
                        ObjectKind::Chart(_) => ("chart", None),
                        ObjectKind::Shape(_) => ("shape", None),
                        _ => ("other", None),
                    };
                    (kind.to_owned(), o.frame, table)
                })
                .collect();
            (sheet.name.clone(), objects)
        })
        .collect()
}

/// Keeps a written file for ci/validate-odf.sh, which validates it against
/// the ODF schemas, when `DESK_ODF_OUT` names a directory.
fn keep(name: &str, bytes: &[u8]) {
    if let Some(dir) = std::env::var_os("DESK_ODF_OUT") {
        std::fs::write(std::path::Path::new(&dir).join(name), bytes).unwrap();
    }
}

#[test]
fn sf13_ac1_a_spreadsheet_comes_back_as_it_was_saved() {
    let document = spreadsheet();
    let bytes = write_ods_with_thumbnail(&document, None).unwrap();
    keep("spreadsheet.ods", &bytes);
    // A sheet with nothing on it is still a grid of one cell.
    let mut empty = Editor::new(Document::new_spreadsheet("Sheet", "Table"));
    let sheet = empty.document().sheets().unwrap()[0].id;
    let table = empty.document().sheet_objects(sheet)[0].id;
    empty
        .edit("Delete", |edit| edit.delete_objects(&[table]))
        .unwrap();
    let blank = write_ods_with_thumbnail(empty.document(), None).unwrap();
    keep("empty-sheet.ods", &blank);
    let read = read_ods(&blank, "Sheet", "Table").unwrap();
    assert!(read.sheet_objects(read.sheets().unwrap()[0].id).is_empty());
    let read = read_ods(&bytes, "Sheet", "Table").unwrap();
    assert!(read.is_spreadsheet());
    assert_eq!(content(&read), content(&document));
    // The objects keep their order, from back to front, across sheets.
    let kinds = |d: &Document| -> Vec<String> {
        d.objects()
            .iter()
            .map(|o| format!("{:?}", std::mem::discriminant(&o.kind)))
            .collect()
    };
    assert_eq!(kinds(&read), kinds(&document));
    // Saved again and read, it is still the same.
    let again = write_ods_with_thumbnail(&read, None).unwrap();
    assert_eq!(
        content(&read_ods(&again, "Sheet", "Table").unwrap()),
        content(&document)
    );
}

/// The guides of the sheets are saved with them (T171).
#[test]
fn t171_the_guides_of_a_sheet_come_back() {
    let mut editor = Editor::new(spreadsheet());
    let guide = |page, vertical, at| desk_model::FixedGuide {
        page: Some(page),
        vertical,
        at: desk_model::Length::from_pt(at),
    };
    let guides = vec![guide(0, true, 90.0), guide(1, false, 45.0)];
    // One on a sheet that no document has is left out.
    let mut written = guides.clone();
    written.push(guide(u32::MAX - 1, true, 10.0));
    editor
        .edit("Guides", |edit| edit.set_guides(written))
        .unwrap();
    let bytes = write_ods_with_thumbnail(editor.document(), None).unwrap();
    let read = read_ods(&bytes, "Sheet", "Table").unwrap();
    let mut back = read.text_settings().guides.clone();
    back.sort();
    let mut sorted = guides;
    sorted.sort();
    assert_eq!(back, sorted);
}

/// A spreadsheet whose first table, which it names, has all that an
/// object has: a title and a caption, a lock, a link, a shape in a cell
/// and a line that joins it to a shape.
fn full_table() -> (Document, NodeId) {
    let mut editor = Editor::new(Document::new_spreadsheet("Sheet", "Table"));
    let sheet = editor.document().sheets().unwrap()[0].id;
    let table = editor.document().sheet_objects(sheet)[0].id;
    let square = |edit: &mut desk_model::Edit, x: f64| {
        let mut square = Object::new(
            edit.new_id(),
            ObjectKind::Shape(Shape::Rectangle),
            Frame::from_pt(x, 10.0, 30.0, 20.0),
        );
        square.anchor = Anchor::Sheet(sheet);
        square
    };
    editor
        .edit("Table", |edit| {
            edit.insert_table(sheet, "Table", 3, 2)?;
            edit.show_caption(table, true, true)?;
            edit.show_caption(table, false, true)?;
            // A shape in a cell, and one joined to the table by a line.
            let inside = square(edit, 0.0);
            let id = inside.id;
            edit.add_object(inside)?;
            edit.put_object_in_cell(id, table, (2, 1))?;
            let beside = square(edit, 500.0);
            let end = beside.id;
            edit.add_object(beside)?;
            let mut line = square(edit, 400.0);
            line.kind = ObjectKind::Shape(Shape::Connection(desk_model::Connection {
                start: Some(table),
                end: Some(end),
                from: (0, 0),
                to: (desk_model::POLYGON_SCALE, 0),
                ..desk_model::Connection::default()
            }));
            edit.add_object(line)?;
            let mut object = edit.document().objects().get(table).unwrap().clone();
            object.locked = true;
            object.origin = Some(7);
            object.link = Some("https://example.org/".into());
            edit.replace_object(object)
        })
        .unwrap();
    (editor.document().clone(), table)
}

#[test]
fn s193_a_table_of_a_sheet_keeps_all_that_an_object_has() {
    let (document, table) = full_table();
    let bytes = write_ods_with_thumbnail(&document, None).unwrap();
    keep("table-of-a-sheet.ods", &bytes);
    let read = read_ods(&bytes, "Sheet", "Table").unwrap();
    let sheet = read.sheets().unwrap()[0].id;
    let objects = read.sheet_objects(sheet);
    // The two tables, the shape beside the first and the line.
    assert_eq!(objects.len(), 4);
    let (before, after) = (document.objects().get(table).unwrap(), &objects[0]);
    assert_eq!(after.frame, before.frame);
    assert!(after.locked);
    assert_eq!(
        (after.origin, after.link.as_deref()),
        (Some(7), Some("https://example.org/"))
    );
    let captions = |o: &Object| -> Option<Vec<(bool, String)>> {
        let captions = o.captions.as_deref()?;
        Some(
            [&captions.title, &captions.caption]
                .map(|c| (c.shown, c.paragraphs.iter().map(|p| p.text()).collect()))
                .to_vec(),
        )
    };
    assert_eq!(captions(after), captions(before));
    assert_eq!(captions(after).map(|c| c.len()), Some(2));
    let ObjectKind::Table(cells) = &after.kind else {
        unreachable!()
    };
    let held = cells.cell(2, 1).objects.iter().map(|&id| {
        let object = read.objects().get(NodeId::from_nonzero(id)).unwrap();
        (object.anchor, object.frame.width)
    });
    assert!(held.eq([(Anchor::InText, Frame::from_pt(0.0, 0.0, 30.0, 0.0).width)]));
    let joined = objects.iter().find_map(|o| match &o.kind {
        ObjectKind::Shape(Shape::Connection(line)) => Some((line.start, line.end)),
        _ => None,
    });
    assert_eq!(joined, Some((Some(after.id), Some(objects[2].id))));
    // A table with nothing of its own needs no shape to stand for it: the
    // sheet has that of the first table, the square and the line.
    let source = odf::read_ods_document(&bytes).unwrap();
    assert_eq!(source.sheets.unwrap()[0].shapes.len(), 3);
}

#[test]
fn sf13_ac2_other_programs_read_a_grid_with_named_tables() {
    let document = spreadsheet();
    let bytes = write_ods_with_thumbnail(&document, None).unwrap();
    let source = odf::read_ods_document(&bytes).unwrap();
    // Each sheet is a table:table, as the mail merge reads it.
    let sheets = odf::read_package_sheets(&bytes).unwrap();
    let names: Vec<&str> = sheets.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(names, ["Sheet 1", "Sheet 2"]);
    // The first table, then an empty row, then the second.
    let first = &sheets[0];
    assert_eq!(first.rows[1][..2], ["Rent".to_owned(), "12.5".to_owned()]);
    assert_eq!(first.rows[3][1], "19.5");
    let ranges: Vec<(String, String)> = source
        .named_ranges
        .iter()
        .map(|r| (r.name.clone(), r.address()))
        .collect();
    assert_eq!(
        ranges,
        [
            // In the order of the objects, from back to front.
            ("Costs".to_owned(), "$'Sheet 1'.$A$1:.$G$22".to_owned()),
            ("Table 1".to_owned(), "$'Sheet 2'.$A$1:.$E$10".to_owned()),
            // The first free name on its sheet.
            ("Table 1".to_owned(), "$'Sheet 1'.$A$24:.$B$26".to_owned()),
        ]
    );
    // The chart and the shape are shapes of the second sheet.
    let shapes = &source.sheets.as_ref().unwrap()[1].shapes;
    assert_eq!(shapes.len(), 2);
    assert!(shapes.iter().all(|s| s.anchor.is_none()));
}

#[test]
fn b_266_the_formulas_of_a_second_table_read_its_own_cells() {
    let document = spreadsheet();
    let first = document.sheets().unwrap()[0].id;
    // The second table of the first sheet, which starts in row 24 of the
    // grid, with formulas that read its rows.
    let object = document.sheet_objects(first)[1].clone();
    let formulas = ["=SUM(B1:B2)", "=$B$2*A2+ROW(B1)"];
    let ObjectKind::Table(cells) = &object.kind else {
        unreachable!()
    };
    let mut cells = desk_model::Table::clone(cells);
    cells.type_text(1, 1, "4", &Locale::en_us());
    for (col, formula) in formulas.iter().enumerate() {
        cells.type_text(2, col as u32, formula, &Locale::en_us());
    }
    let mut document = document.clone();
    document
        .apply(desk_model::Op::ReplaceObject {
            object: Object {
                kind: ObjectKind::Table(Arc::new(cells)),
                ..object
            },
        })
        .unwrap();
    let bytes = write_ods_with_thumbnail(&document, None).unwrap();
    keep("second-table.ods", &bytes);
    let mut source = odf::read_ods_document(&bytes).unwrap();
    let grid = &source.sheets.as_ref().unwrap()[0].grid;
    let written: Vec<&str> = grid.rows[25].cells[..2]
        .iter()
        .filter_map(|c| c.formula.as_deref())
        .collect();
    assert_eq!(
        written,
        ["of:=SUM([.B24:.B25])", "of:=[.$B$25]*[.A25]+ROW([.B24])"]
    );
    // The prefix of the formulas is declared, or LibreOffice shows an error
    // in place of each.
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(&bytes)).unwrap();
    let content = std::io::read_to_string(zip.by_name("content.xml").unwrap()).unwrap();
    assert!(content.contains(r#" xmlns:of="urn:oasis:names:tc:opendocument:xmlns:of:1.2""#));
    // It compares texts as Desk does only when the file says so (T106).
    assert!(content.contains(r#" table:use-wildcards="true""#));
    // The first table starts where the grid does.
    assert_eq!(
        grid.rows[3].cells[1].formula.as_deref(),
        Some("of:=SUM([.B2:.B3])")
    );
    // Read from the grid, as when the copy of Desk does not agree with it,
    // they are as they were.
    for range in &mut source.named_ranges {
        range.desk = Some("x".to_owned());
    }
    let read = desk_filters::odt::import_spreadsheet(&source, "Sheet", "Table").unwrap();
    let object = read.sheet_objects(read.sheets().unwrap()[0].id)[1];
    let ObjectKind::Table(table) = &object.kind else {
        unreachable!()
    };
    for (col, formula) in formulas.iter().enumerate() {
        assert_eq!(
            table.cell(2, col as u32).content,
            Content::Formula((*formula).into())
        );
    }
}

/// T108 (T108-references AC-16): a formula that reads other tables goes with
/// the cells that they have in their sheets, and its text comes back.
#[test]
fn t108_formulas_of_other_tables_go_as_cells_of_their_sheets() {
    let mut editor = Editor::new(spreadsheet());
    let sheets: Vec<NodeId> = editor
        .document()
        .sheets()
        .unwrap()
        .iter()
        .map(|s| s.id)
        .collect();
    let table = |editor: &Editor, sheet: usize, at: usize| {
        editor.document().sheet_objects(sheets[sheet])[at].clone()
    };
    let write = |editor: &mut Editor, mut object: Object, cells: &[(u32, u32, &str)]| {
        let ObjectKind::Table(table) = &mut object.kind else {
            unreachable!()
        };
        let table = Arc::make_mut(table);
        for (row, col, text) in cells {
            table.type_text(*row, *col, text, &Locale::en_us());
        }
        let done = editor.edit("Type", |edit| edit.replace_object(object));
        done.unwrap();
    };
    // The second table of the first sheet starts in row 24 of the grid.
    let small = table(&editor, 0, 1);
    write(
        &mut editor,
        small,
        &[(0, 1, "Paid"), (1, 1, "4"), (2, 1, "5")],
    );
    let formulas = [
        "=SUM(Sheet 1::Table 1::Paid)+Sheet 1::Costs::B2",
        "=SUM(Sheet 1::Table 1::$B$2:B3,B)",
        "=Nothing::B2",
    ];
    let other = table(&editor, 1, 0);
    let cells: Vec<_> = (1..)
        .zip(formulas)
        .map(|(row, text)| (row, 2, text))
        .collect();
    write(&mut editor, other, &[(1, 1, "100"), (2, 1, "200")]);
    let other = table(&editor, 1, 0);
    write(&mut editor, other, &cells);
    let costs = table(&editor, 0, 0);
    write(&mut editor, costs, &[(5, 1, "=Table 1::B3*2")]);
    let document = editor.document();
    let bytes = write_ods_with_thumbnail(document, None).unwrap();
    keep("references.ods", &bytes);
    assert_eq!(
        content(&read_ods(&bytes, "Sheet", "Table").unwrap()),
        content(document)
    );
    let mut source = odf::read_ods_document(&bytes).unwrap();
    let grids = source.sheets.as_ref().unwrap();
    let written = |sheet: usize, row: usize, col: usize| {
        grids[sheet].grid.rows[row].cells[col]
            .formula
            .clone()
            .unwrap()
    };
    assert_eq!(written(0, 5, 1), "of:=[$'Sheet 1'.B26]*2");
    assert_eq!(
        written(1, 1, 2),
        "of:=SUM([$'Sheet 1'.B$25:.B$26])+[$'Sheet 1'.B2]"
    );
    assert_eq!(
        written(1, 2, 2),
        "of:=SUM([$'Sheet 1'.$B$25:.B26];[.B$2:.B$10])"
    );
    assert_eq!(written(1, 3, 2), "of:=#REF!");
    // Read from the grid alone they read the same cells.
    for range in &mut source.named_ranges {
        range.desk = Some("x".to_owned());
    }
    let read = desk_filters::odt::import_spreadsheet(&source, "Sheet", "Table").unwrap();
    let sheet = |n: usize| read.sheets().unwrap()[n].id;
    let text = |object: &Object, row, col| {
        let ObjectKind::Table(table) = &object.kind else {
            unreachable!()
        };
        let values = read.table_values(table, 0.0, &Locale::en_us());
        let shown = table.shown(&values, row, col, &Locale::en_us()).text;
        (table.source_text(row, col, &Locale::en_us()), shown)
    };
    let of = |text: &str, shown: &str| (text.to_owned(), shown.to_owned());
    let other = read.sheet_objects(sheet(1))[0];
    assert_eq!(
        text(other, 1, 2),
        of("=SUM(Sheet 1::Table 1::B$2:B$3)+Sheet 1::Costs::B2", "21.5")
    );
    assert_eq!(
        text(other, 2, 2),
        of("=SUM(Sheet 1::Table 1::$B$2:B3,B$2:B$10)", "309")
    );
    let costs = read.sheet_objects(sheet(0))[0];
    assert_eq!(text(costs, 5, 1), of("=Table 1::B3*2", "10"));
}

/// T108 (T108-references AC-17): a formula of a file of another program that
/// reads another sheet reads the table of that sheet.
#[test]
fn t108_another_sheet_of_another_program_is_its_table() {
    let content = r#"<?xml version="1.0" encoding="UTF-8"?>
<office:document-content xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:table="urn:oasis:names:tc:opendocument:xmlns:table:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" xmlns:of="urn:oasis:names:tc:opendocument:xmlns:of:1.2" office:version="1.3">
<office:body><office:spreadsheet>
<table:table table:name="Total"><table:table-row><table:table-cell table:formula="of:=SUM([$'My Data'.A1:.A9];[.B1])" office:value-type="float" office:value="7"><text:p>7</text:p></table:table-cell><table:table-cell office:value-type="float" office:value="2"><text:p>2</text:p></table:table-cell><table:table-cell table:formula="of:=['file:///x.ods'#$S.A1]+[Gone.A1]" office:value-type="float" office:value="7"><text:p>7</text:p></table:table-cell></table:table-row></table:table>
<table:table table:name="My Data"><table:table-row><table:table-cell office:value-type="float" office:value="5"><text:p>5</text:p></table:table-cell></table:table-row></table:table>
</office:spreadsheet></office:body></office:document-content>"#;
    let source = odf::read_streams(content, None, None).unwrap();
    let document = desk_filters::odt::import_spreadsheet(&source, "Sheet", "Table").unwrap();
    let table = first_table(&document);
    let en = Locale::en_us();
    let formula = |col| table.source_text(0, col, &en);
    assert_eq!(formula(0), "=SUM(My Data::Table 1::A1:A9,B1)");
    assert_eq!(formula(2), "='file:///x.ods'::S::A1+#REF!");
    let id = document.sheet_objects(document.sheets().unwrap()[0].id)[0].id;
    let Some(ObjectKind::Table(held)) = document.objects().get(id).map(|o| &o.kind) else {
        unreachable!()
    };
    let values = document.table_values(held, 0.0, &en);
    assert_eq!(table.shown(&values, 0, 0, &en).text, "7");
}

/// The first table of the first sheet.
fn first_table(document: &Document) -> desk_model::Table {
    let sheet = document.sheets().unwrap()[0].id;
    match &document.sheet_objects(sheet)[0].kind {
        ObjectKind::Table(table) => desk_model::Table::clone(table),
        _ => unreachable!(),
    }
}

/// The columns and the rows that a formula fills in a file.
type Matrix = Option<(u32, u32)>;

#[test]
fn t107_arrays_fill_their_cells_in_a_file_too() {
    let mut document = spreadsheet();
    let sheet = document.sheets().unwrap()[0].id;
    let mut object = document.sheet_objects(sheet)[0].clone();
    let mut table = first_table(&document);
    let locale = Locale::en_us();
    // Each formula, the columns and rows it fills, and its first value.
    let formulas: [(u32, u32, &str, Matrix, &str); 10] = [
        (5, 0, "=B2:B3*2", Some((1, 2)), "25"),
        (5, 2, "=TRANSPOSE(B2:B3)", Some((2, 1)), "12.5"),
        (6, 2, "=SUM(B2:B3*{1;10})", Some((1, 1)), "82.5"),
        (7, 2, "=MMULT({1,2;3,4},{1,0;0,1})", Some((2, 2)), "1"),
        (7, 4, "=@A6:A9", None, ""),
        (6, 4, "=@A6:A9*2", None, "28"),
        (
            9,
            0,
            "=HYPERLINK(\"https://example.com/a\",\"A\")",
            None,
            "A",
        ),
        (10, 0, "=SUM(B2:B3)", None, "19.5"),
        // No room beside it.
        (4, 2, "=B2:B4", Some((1, 1)), "#SPILL!"),
        (11, 0, "=FORMULATEXT(B4)", None, "=SUM(B2:B3)"),
    ];
    for (row, col, formula, ..) in formulas {
        table.type_text(row, col, formula, &locale);
    }
    let shown = |table: &desk_model::Table| -> Vec<String> {
        let values = table.values(0.0, &locale);
        let cells = (0..12).flat_map(|r| (0..5).map(move |c| (r, c)));
        cells
            .map(|(r, c)| table.shown(&values, r, c, &locale).text)
            .collect()
    };
    let before = shown(&table);
    object.kind = ObjectKind::Table(Arc::new(table));
    document
        .apply(desk_model::Op::ReplaceObject { object })
        .unwrap();
    let bytes = write_ods_with_thumbnail(&document, None).unwrap();
    keep("arrays.ods", &bytes);
    let mut source = odf::read_ods_document(&bytes).unwrap();
    let grid = &source.sheets.as_ref().unwrap()[0].grid;
    for (row, col, formula, matrix, first) in formulas {
        let cell = &grid.rows[row as usize].cells[col as usize];
        assert!(cell.formula.is_some(), "{formula}");
        assert_eq!(cell.matrix, matrix, "{formula}");
        assert_eq!(before[(row * 5 + col) as usize], first, "{formula}");
    }
    // Other programs take one cell of a range by themselves.
    let single = grid.rows[7].cells[4].formula.as_deref();
    assert_eq!(single, Some("of:=[.A6:.A9]"));
    // The cells it fills have their values, for other programs.
    assert_eq!(grid.rows[6].cells[0].value.as_deref(), Some("14"));
    let link = &grid.rows[9].cells[0].paragraphs[0].spans[0].link;
    assert_eq!(link.as_deref(), Some("https://example.com/a"));
    // Read from the grid, those cells are empty and filled again.
    for range in &mut source.named_ranges {
        range.desk = Some("x".to_owned());
    }
    let read = desk_filters::odt::import_spreadsheet(&source, "Sheet", "Table").unwrap();
    let read = first_table(&read);
    for (row, col, formula, ..) in formulas {
        assert_eq!(
            read.cell(row, col).content,
            Content::Formula(formula.into())
        );
    }
    assert_eq!(read.cell(6, 0).content, Content::Empty);
    assert_eq!(shown(&read), before);
}

#[test]
fn t107_a_formula_of_another_program_that_is_no_array_gives_one_value() {
    let content = r#"<?xml version="1.0" encoding="UTF-8"?>
<office:document-content xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:table="urn:oasis:names:tc:opendocument:xmlns:table:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" xmlns:of="urn:oasis:names:tc:opendocument:xmlns:of:1.2" office:version="1.3">
<office:body><office:spreadsheet>
<table:table table:name="Data">
<table:table-row><table:table-cell office:value-type="float" office:value="1"/><table:table-cell table:formula="of:=[.A1:.A3]*10" office:value-type="float" office:value="10"/><table:table-cell table:formula="of:=[.A1:.A3]*10" table:number-matrix-columns-spanned="1" table:number-matrix-rows-spanned="3" office:value-type="float" office:value="10"/></table:table-row>
<table:table-row><table:table-cell office:value-type="float" office:value="2"/><table:table-cell table:formula="of:=[.A1:.A3]*10" office:value-type="float" office:value="20"/><table:table-cell office:value-type="float" office:value="20"/></table:table-row>
<table:table-row><table:table-cell office:value-type="float" office:value="3"/><table:table-cell table:formula="of:=SUMPRODUCT([.A1:.A3]*[.A1:.A3])" office:value-type="float" office:value="14"/><table:table-cell office:value-type="float" office:value="30"/></table:table-row>
</table:table></office:spreadsheet></office:body></office:document-content>"#;
    let source = odf::read_streams(content, None, None).unwrap();
    let document = desk_filters::odt::import_spreadsheet(&source, "Sheet", "Table").unwrap();
    let table = first_table(&document);
    let values = table.values(0.0, &Locale::en_us());
    for (row, wanted) in [[10.0, 10.0], [20.0, 20.0], [14.0, 30.0]]
        .iter()
        .enumerate()
    {
        for (col, wanted) in wanted.iter().enumerate() {
            let value = values.get(row as u32, col as u32 + 1);
            assert_eq!(value, &desk_table::Value::Number(*wanted), "{row} {col}");
        }
    }
    assert_eq!(
        table.cell(1, 1).content,
        Content::Formula("=@A1:A3*10".into())
    );
    assert_eq!(table.cell(1, 2).content, Content::Empty);
}

#[test]
fn sf13_ac3_a_sheet_of_another_program_becomes_one_table() {
    // The content of a spreadsheet as another program writes it: a used
    // area, and empty rows and cells repeated to the end of the sheet.
    let content = r#"<?xml version="1.0" encoding="UTF-8"?>
<office:document-content xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:table="urn:oasis:names:tc:opendocument:xmlns:table:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" office:version="1.3">
<office:body><office:spreadsheet>
<table:table table:name="Data">
<table:table-column table:number-columns-repeated="1024"/>
<table:table-row><table:table-cell office:value-type="string"><text:p>Item</text:p></table:table-cell><table:table-cell office:value-type="float" office:value="3"><text:p>3</text:p></table:table-cell><table:table-cell table:number-columns-repeated="1022"/></table:table-row>
<table:table-row table:number-rows-repeated="1048575"><table:table-cell table:number-columns-repeated="1024"/></table:table-row>
</table:table>
<table:table table:name="Empty"><table:table-row><table:table-cell/></table:table-row></table:table>
</office:spreadsheet></office:body></office:document-content>"#;
    let source = odf::read_streams(content, None, None).unwrap();
    let document = desk_filters::odt::import_spreadsheet(&source, "Sheet", "Table").unwrap();
    // Each sheet, with the rows, the columns and the name of its tables.
    type Tables = Vec<(u32, u32, String)>;
    let found = |d: &Document| -> Vec<(String, Tables)> {
        d.sheets()
            .unwrap()
            .iter()
            .map(|s| {
                let tables = d
                    .sheet_objects(s.id)
                    .iter()
                    .filter_map(|o| match &o.kind {
                        ObjectKind::Table(t) => Some((t.rows(), t.cols(), t.name.clone())),
                        _ => None,
                    })
                    .collect();
                (s.name.clone(), tables)
            })
            .collect()
    };
    assert_eq!(
        found(&document),
        [
            ("Data".to_owned(), vec![(1, 2, "Table 1".to_owned())]),
            ("Empty".to_owned(), vec![]),
        ]
    );
    let table = document.sheet_objects(document.sheets().unwrap()[0].id)[0];
    let (x, y) = desk_model::FIRST_TABLE_ORIGIN;
    assert_eq!(table.frame.x.to_pt(), x);
    assert_eq!(table.frame.y.to_pt(), y);
}

#[test]
fn sf13_ac6_a_text_document_and_a_spreadsheet_are_not_mixed() {
    let sheets = write_ods_with_thumbnail(&spreadsheet(), None).unwrap();
    assert!(read_odt(&sheets).is_err());
    let text = write_odt(&Document::new_word_processing()).unwrap();
    assert!(read_ods(&text, "Sheet", "Table").is_err());
}

#[test]
fn sf13_ac1_ac8_a_password_and_the_most_sheets() {
    let document = spreadsheet();
    let bytes = write_ods_with_thumbnail(&document, None).unwrap();
    let locked = odf::encrypt_package(&bytes, "secret", None).unwrap();
    assert!(matches!(
        read_ods(&locked, "Sheet", "Table"),
        Err(desk_filters::FilterError::Odf(odf::OdfError::Encrypted))
    ));
    let open = odf::decrypt_package(&locked, "secret").unwrap();
    assert_eq!(
        content(&read_ods(&open, "Sheet", "Table").unwrap()),
        content(&document)
    );
    // Sheets past the most read are left out, and said so.
    let many = "<table:table/>".repeat(odf::MAX_SHEETS + 2);
    let content = format!(
        r#"<office:document-content xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:table="urn:oasis:names:tc:opendocument:xmlns:table:1.0"><office:body><office:spreadsheet>{many}</office:spreadsheet></office:body></office:document-content>"#
    );
    let source = odf::read_streams(&content, None, None).unwrap();
    assert_eq!(source.sheets.as_ref().unwrap().len(), odf::MAX_SHEETS);
    assert_eq!(source.skipped, [("table".to_owned(), 2)]);
}

#[test]
fn sf13_ac8_what_desk_writes_imports_and_writes_the_same() {
    // The rule of the fuzzing of the readers, on a spreadsheet: a document
    // imported once exports, and imports and exports again the same.
    let cycle = |document: &Document| {
        let written = odf::write_streams(&desk_filters::odt::export(document));
        let read = odf::read_streams(&written.content, Some(&written.styles), Some(&written.meta))
            .unwrap();
        let again = desk_filters::odt::import_spreadsheet(&read, "Sheet", "Table").unwrap();
        (written, again)
    };
    for document in [spreadsheet(), full_table().0] {
        let (_, imported) = cycle(&document);
        let (written, again) = cycle(&imported);
        let (rewritten, _) = cycle(&again);
        assert!(rewritten.content == written.content, "content.xml changed");
        assert!(rewritten.styles == written.styles, "styles.xml changed");
    }
}

#[test]
fn sf13_ac8_many_ranges_over_one_grid_copy_it_within_the_budget() {
    // A grid of 100 by 100 cells, and 200 tables of Desk over all of it.
    let row = format!(
        "<table:table-row>{}</table:table-row>",
        r#"<table:table-cell office:value-type="float" office:value="1"/>"#.repeat(100)
    );
    let range = r#"<table:named-range table:name="T" table:cell-range-address="$'S'.$A$1:.$CV$100" desk:table="x"/>"#;
    let content = format!(
        r#"<office:document-content xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:table="urn:oasis:names:tc:opendocument:xmlns:table:1.0" xmlns:desk="https://brahm.com.br/ns/desk/1.0"><office:body><office:spreadsheet><table:table table:name="S">{}</table:table><table:named-expressions>{}</table:named-expressions></office:spreadsheet></office:body></office:document-content>"#,
        row.repeat(100),
        range.repeat(200)
    );
    let source = odf::read_streams(&content, None, None).unwrap();
    assert_eq!(source.named_ranges.len(), 200);
    let document = desk_filters::odt::import_spreadsheet(&source, "Sheet", "Table").unwrap();
    // As many as the cells of a document pay for.
    assert_eq!(document.objects().len(), odf::MAX_DOCUMENT_CELLS / 10_000);
}

#[test]
fn sf13_ac2_a_range_finds_its_sheet_by_the_name_in_the_file() {
    // Two sheets whose names differ only in case: the document renames the
    // second, and the table of its range stays on it.
    let content = r#"<office:document-content xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:table="urn:oasis:names:tc:opendocument:xmlns:table:1.0" xmlns:desk="https://brahm.com.br/ns/desk/1.0"><office:body><office:spreadsheet><table:table table:name="Data"><table:table-row><table:table-cell/></table:table-row></table:table><table:table table:name="data"><table:table-row><table:table-cell office:value-type="float" office:value="7"/></table:table-row></table:table><table:named-expressions><table:named-range table:name="T" table:cell-range-address="$'data'.$A$1:.$A$1" desk:table="x"/></table:named-expressions></office:spreadsheet></office:body></office:document-content>"#;
    let source = odf::read_streams(content, None, None).unwrap();
    let document = desk_filters::odt::import_spreadsheet(&source, "Sheet", "Table").unwrap();
    let sheets = document.sheets().unwrap();
    assert_ne!(sheets[1].name, "data");
    assert!(document.sheet_objects(sheets[0].id).is_empty());
    assert_eq!(document.sheet_objects(sheets[1].id).len(), 1);
}

/// The name of a sheet can have the signs that an address has.
#[test]
fn sf13_ac2_the_tables_of_a_sheet_named_with_a_colon_come_back() {
    let mut editor = Editor::new(spreadsheet());
    let sheet = editor.document().sheets().unwrap()[0].id;
    editor
        .edit("Rename", |edit| edit.rename_sheet(sheet, "Rob's: $A$1:.B2"))
        .unwrap();
    let document = editor.document();
    let bytes = write_ods_with_thumbnail(document, None).unwrap();
    let read = read_ods(&bytes, "Sheet", "Table").unwrap();
    assert_eq!(content(&read), content(document));
}

#[test]
fn sf13_ac8_ranges_past_the_used_columns_pay_for_their_tables() {
    // A column of 10,000 values, and many tables of Desk over the column
    // after it, where the grid has no cell.
    let row = r#"<table:table-row><table:table-cell office:value-type="float" office:value="1"/></table:table-row>"#;
    let range = r#"<table:named-range table:name="T" table:cell-range-address="$'S'.$B$1:.$B$10000" desk:table="x"/>"#;
    let content = format!(
        r#"<office:document-content xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:table="urn:oasis:names:tc:opendocument:xmlns:table:1.0" xmlns:desk="https://brahm.com.br/ns/desk/1.0"><office:body><office:spreadsheet><table:table table:name="S">{}</table:table><table:named-expressions>{}</table:named-expressions></office:spreadsheet></office:body></office:document-content>"#,
        row.repeat(10_000),
        range.repeat(1_000)
    );
    let source = odf::read_streams(&content, None, None).unwrap();
    let document = desk_filters::odt::import_spreadsheet(&source, "Sheet", "Table").unwrap();
    assert!(document.objects().len() <= odf::MAX_DOCUMENT_CELLS / 10_000);
}

/// An ODS package of `content`, as another program writes one.
fn package(content: &str) -> Vec<u8> {
    use std::io::Write;
    let mut file = Vec::new();
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(&mut file));
    let stored =
        zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    zip.start_file("mimetype", stored).unwrap();
    zip.write_all(odf::SPREADSHEET_TYPE.as_bytes()).unwrap();
    zip.start_file("content.xml", stored).unwrap();
    zip.write_all(content.as_bytes()).unwrap();
    zip.finish().unwrap();
    file
}

/// How many of `content` the log of a read says were left out.
fn left_out(log: &desk_filters::ImportLog, content: desk_filters::log::Content) -> Option<usize> {
    let warning = desk_filters::log::Warning::Content(content);
    log.entries()
        .iter()
        .find(|e| e.warning == warning)
        .map(|e| e.count)
}

#[test]
fn sf13_ac8_rows_past_the_most_read_are_said_to_be_left_out() {
    let row = r#"<table:table-row><table:table-cell office:value-type="float" office:value="1"/></table:table-row>"#;
    let content = format!(
        r#"<office:document-content xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:table="urn:oasis:names:tc:opendocument:xmlns:table:1.0"><office:body><office:spreadsheet><table:table table:name="S">{}<table:table-row table:number-rows-repeated="1000"><table:table-cell office:value-type="float" office:value="2"/></table:table-row></table:table></office:spreadsheet></office:body></office:document-content>"#,
        row.repeat(odf::MAX_ROWS + 500)
    );
    let (_, log) = desk_filters::read_ods_logged(&package(&content), "Sheet", "Table").unwrap();
    assert_eq!(
        left_out(&log, desk_filters::log::Content::Rows),
        Some(1_500)
    );
}

#[test]
fn sf13_ac7_cells_outside_the_tables_are_said_to_be_left_out() {
    // A table of Desk over A1:B2, and two values another program typed
    // beside it and below it.
    let content = r#"<office:document-content xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:table="urn:oasis:names:tc:opendocument:xmlns:table:1.0" xmlns:desk="https://brahm.com.br/ns/desk/1.0"><office:body><office:spreadsheet><table:table table:name="S"><table:table-row><table:table-cell office:value-type="float" office:value="1"/><table:table-cell/><table:table-cell office:value-type="float" office:value="2"/></table:table-row><table:table-row><table:table-cell/></table:table-row><table:table-row><table:table-cell office:value-type="float" office:value="3"/></table:table-row></table:table><table:named-expressions><table:named-range table:name="T" table:cell-range-address="$'S'.$A$1:.$B$2" desk:table="x"/></table:named-expressions></office:spreadsheet></office:body></office:document-content>"#;
    let (_, log) = desk_filters::read_ods_logged(&package(content), "Sheet", "Table").unwrap();
    assert_eq!(left_out(&log, desk_filters::log::Content::Cells), Some(2));
}

#[test]
fn s193_a_turned_table_of_a_sheet_stays_in_its_place() {
    let mut editor = Editor::new(Document::new_spreadsheet("Sheet", "Table"));
    let sheet = editor.document().sheets().unwrap()[0].id;
    let mut object = editor.document().sheet_objects(sheet)[0].clone();
    object.rotation = 3000;
    editor
        .edit("Turn", |edit| edit.replace_object(object.clone()))
        .unwrap();
    let bytes = write_ods_with_thumbnail(editor.document(), None).unwrap();
    let read = read_ods(&bytes, "Sheet", "Table").unwrap();
    let after = read.sheet_objects(read.sheets().unwrap()[0].id)[0];
    assert_eq!(after.rotation, object.rotation);
    for (after, before) in [
        (after.frame.x, object.frame.x),
        (after.frame.y, object.frame.y),
        (after.frame.width, object.frame.width),
        (after.frame.height, object.frame.height),
    ] {
        assert!((after.to_pt() - before.to_pt()).abs() < 0.01, "{after:?}");
    }
}

#[test]
fn t092_the_comment_of_a_cell_of_another_program_is_read() {
    let content = r#"<office:document-content xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:table="urn:oasis:names:tc:opendocument:xmlns:table:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0"><office:body><office:spreadsheet><table:table table:name="S"><table:table-row><table:table-cell office:value-type="float" office:value="1"><office:annotation><text:p>Why</text:p></office:annotation><text:p>1</text:p></table:table-cell></table:table-row></table:table></office:spreadsheet></office:body></office:document-content>"#;
    let (read, log) = desk_filters::read_ods_logged(&package(content), "Sheet", "Table").unwrap();
    assert!(log.is_empty(), "{:?}", log.entries());
    let object = read.sheet_objects(read.sheets().unwrap()[0].id)[0];
    let ObjectKind::Table(cells) = &object.kind else {
        unreachable!()
    };
    assert_eq!(cells.comments().len(), 1);
    let on = read.cell_comments()[0];
    assert_eq!((on.row, on.col), (0, 0));
    assert_eq!(read.comments().get(on.id).unwrap().text.as_ref(), "Why");
}

#[test]
fn sf13_ac8_many_small_ranges_pay_for_their_tables() {
    // Twenty thousand tables of Desk of one cell each.
    let range = r#"<table:named-range table:name="T" table:cell-range-address="$'S'.$A$1:.$A$1" desk:table="x"/>"#;
    let content = format!(
        r#"<office:document-content xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:table="urn:oasis:names:tc:opendocument:xmlns:table:1.0" xmlns:desk="https://brahm.com.br/ns/desk/1.0"><office:body><office:spreadsheet><table:table table:name="S"><table:table-row><table:table-cell/></table:table-row></table:table><table:named-expressions>{}</table:named-expressions></office:spreadsheet></office:body></office:document-content>"#,
        range.repeat(20_000)
    );
    let source = odf::read_streams(&content, None, None).unwrap();
    let document = desk_filters::odt::import_spreadsheet(&source, "Sheet", "Table").unwrap();
    assert!(
        document.objects().len() <= 10_000,
        "{} tables",
        document.objects().len()
    );
}

/// T154 (B-169 AC-9): a link to a sheet has the name of the sheet in the
/// file, and follows the sheet in the document.
#[test]
fn t154_the_links_to_sheets_come_back() {
    let mut editor = Editor::new(spreadsheet());
    let sheets = |editor: &Editor| -> Vec<NodeId> {
        let sheets = editor.document().sheets().unwrap();
        sheets.iter().map(|s| s.id).collect()
    };
    let second = sheets(&editor)[1];
    let shape = editor.document().sheet_objects(second)[2].id;
    // The links of the shape and of a cell of a table (T093), which go to
    // the same sheet.
    let link = |document: &Document| {
        let mut linked = document.objects().iter().filter_map(|o| o.link.clone());
        let cells: Vec<_> = document
            .objects()
            .iter()
            .filter_map(|o| match &o.kind {
                ObjectKind::Table(table) => Some(table),
                _ => None,
            })
            .flat_map(|table| {
                let cells = table.linked_cells().into_iter();
                cells.map(|(row, col)| table.cell(row, col).link.clone())
            })
            .collect();
        let shape = linked.next();
        assert_eq!(cells.len(), 1);
        assert_eq!(cells[0], shape);
        shape.map(|l| l.to_string())
    };
    let objects = editor.document().sheet_objects(second);
    let mut tables = objects
        .iter()
        .filter(|o| matches!(o.kind, ObjectKind::Table(_)));
    let table = Object::clone(tables.next().unwrap());
    editor
        .edit("Link", |edit| {
            let mut table = table.clone();
            if let ObjectKind::Table(table) = &mut table.kind {
                let cell = Arc::make_mut(table).cell_mut(1, 1);
                cell.content = Content::Text("Costs".into());
                cell.link = Some("desk:page/2".into());
            }
            edit.replace_object(table)?;
            edit.rename_sheet(second, "Costs of 100%")?;
            edit.set_object_links(&[shape], Some("desk:page/2".into()))
        })
        .unwrap();
    let bytes = write_ods_with_thumbnail(editor.document(), None).unwrap();
    keep("links.ods", &bytes);
    let source = odf::read_ods_document(&bytes).unwrap();
    let shapes = source.sheets.as_ref().unwrap()[1].shapes.iter();
    let written: Vec<&str> = shapes.filter_map(|s| s.link.as_deref()).collect();
    assert_eq!(written, ["#Costs%20of%20100%25"]);
    let mut editor = Editor::new(read_ods(&bytes, "Sheet", "Table").unwrap());
    assert_eq!(link(editor.document()).as_deref(), Some("desk:page/2"));
    // It follows the sheet when it moves, when one comes in before it and
    // when one goes.
    let sheet = sheets(&editor)[1];
    editor.edit("Move", |e| e.move_sheet(sheet, 0)).unwrap();
    assert_eq!(link(editor.document()).as_deref(), Some("desk:page/1"));
    let other = sheets(&editor)[1];
    editor.edit("Move", |e| e.move_sheet(other, 0)).unwrap();
    editor.edit("Delete", |e| e.delete_sheet(other)).unwrap();
    assert_eq!(link(editor.document()).as_deref(), Some("desk:page/1"));
}

/// T154: the address of a cell that another program links to goes to its
/// sheet, and one that names no sheet stays as it is.
#[test]
fn t154_the_links_of_another_program_go_to_the_sheet() {
    let linked = |href: &str| {
        let content = format!(
            r#"<office:document-content xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:table="urn:oasis:names:tc:opendocument:xmlns:table:1.0" xmlns:draw="urn:oasis:names:tc:opendocument:xmlns:drawing:1.0" xmlns:xlink="http://www.w3.org/1999/xlink" xmlns:svg="urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0"><office:body><office:spreadsheet>
<table:table table:name="Plan"><table:shapes><draw:a xlink:href="{href}"><draw:rect svg:x="1cm" svg:y="1cm" svg:width="2cm" svg:height="2cm"/></draw:a></table:shapes><table:table-row><table:table-cell/></table:table-row></table:table>
<table:table table:name="May's costs"><table:table-row><table:table-cell/></table:table-row></table:table>
</office:spreadsheet></office:body></office:document-content>"#
        );
        let read = read_ods(&package(&content), "Sheet", "Table").unwrap();
        let mut links = read.objects().iter().filter_map(|o| o.link.clone());
        links.next().map(|l| l.to_string()).unwrap()
    };
    assert_eq!(linked("#Plan"), "desk:page/1");
    assert_eq!(linked("#$Plan.B2"), "desk:page/1");
    assert_eq!(linked("#'May''s costs'.A1"), "desk:page/2");
    assert_eq!(linked("#Nowhere"), "#Nowhere");
}

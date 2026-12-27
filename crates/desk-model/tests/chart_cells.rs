// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The charts that show the cells of the tables of a spreadsheet (T117,
//! T117-charts-of-cells).

use std::sync::Arc;

use desk_model::chart::{ChartCells, ChartKind};
use desk_model::table::{Area, Format, FractionPrecision, Locale, Negative, now};
use desk_model::{
    Anchor, Chart, ChartField, Document, Edit, Editor, Frame, NodeId, Object, ObjectKind, Table,
};

/// A sheet with a table of 5 rows and 4 columns, with a header row and a
/// header column: the sales of three teas in three months, and one row with
/// no text.
fn sales() -> (Editor, NodeId, NodeId) {
    let mut editor = Editor::new(Document::new_spreadsheet("Sheet", "Table"));
    let sheet = editor.document().sheets().unwrap()[0].id;
    let mut table = Table::new(5, 4);
    table.name = "Sales".into();
    let kind = ObjectKind::Table(Arc::new(table));
    let table = add(&mut editor, kind, Anchor::Sheet(sheet));
    for (r, row) in [
        ["", "Green", "Black", "White"],
        ["Jan", "10", "20", "30"],
        ["Feb", "11", "21", "31"],
        ["Mar", "12", "22", "32"],
    ]
    .iter()
    .enumerate()
    {
        for (c, text) in row.iter().enumerate() {
            write(&mut editor, table, r as u32, c as u32, text);
        }
    }
    (editor, sheet, table)
}

fn add(editor: &mut Editor, kind: ObjectKind, anchor: Anchor) -> NodeId {
    let add = |edit: &mut Edit| {
        let id = edit.new_id();
        let mut object = Object::new(id, kind, Frame::from_pt(0.0, 0.0, 200.0, 100.0));
        object.anchor = anchor;
        edit.add_object(object)?;
        Ok(id)
    };
    editor.edit("Add", add).unwrap()
}

fn change(editor: &mut Editor, id: NodeId, change: impl FnOnce(&mut Table)) {
    let mut object = editor.document().objects().get(id).unwrap().clone();
    let ObjectKind::Table(table) = &mut object.kind else {
        panic!("no table")
    };
    change(Arc::make_mut(table));
    let replace = |edit: &mut Edit| edit.replace_object(object);
    editor.edit("Change Table", replace).unwrap();
}

fn write(editor: &mut Editor, id: NodeId, row: u32, col: u32, text: &str) {
    change(editor, id, |table| {
        table.type_text(row, col, text, &Locale::en_us());
    });
}

/// A chart of some cells, in the document.
fn chart(editor: &mut Editor, sheet: NodeId, areas: &[(NodeId, Area)]) -> NodeId {
    let cells = editor.document().chart_cells(sheet, areas, None).unwrap();
    let chart = Chart::new(ChartKind::Column);
    let chart = editor.document().chart_with_cells(sheet, chart, cells);
    let kind = ObjectKind::Chart(Arc::new(chart));
    add(editor, kind, Anchor::Sheet(sheet))
}

fn kept(editor: &Editor, id: NodeId) -> &Chart {
    match &editor.document().objects().get(id).unwrap().kind {
        ObjectKind::Chart(chart) => chart,
        _ => panic!("no chart"),
    }
}

/// What a chart shows: its categories, then each series with its values.
fn shown(editor: &Editor, id: NodeId) -> String {
    let document = editor.document();
    let chart = document.chart_shown(id, kept(editor, id), now(), &Locale::en_us());
    let categories: Vec<&str> = (0..chart.category_count())
        .map(|c| chart.category_name(c))
        .collect();
    let mut out = categories.join(" ");
    for s in 0..chart.series_count() {
        let values = (0..chart.category_count()).map(|c| {
            let value = chart.value(s, c);
            value.map_or("-".to_owned(), |value| value.to_string())
        });
        let values: Vec<String> = values.collect();
        out += &format!(" | {}: {}", chart.series_name(s), values.join(" "));
    }
    out
}

const MARCH: &str = "Jan Feb Mar | Green: 10 11 12 | Black: 20 21 22";

/// T117 AC-2, T117 AC-3: rows or columns are the series by the shape of the
/// cells, and the headers give the names.
#[test]
fn t117_a_chart_is_made_of_the_cells_chosen() {
    let (mut editor, sheet, table) = sales();
    let of = |editor: &mut Editor, a, b| {
        let id = chart(editor, sheet, &[(table, Area::between(a, b))]);
        shown(editor, id)
    };
    // As many columns as rows.
    assert_eq!(
        of(&mut editor, (1, 1), (2, 2)),
        "Green Black | Jan: 10 20 | Feb: 11 21"
    );
    // More rows than columns.
    assert_eq!(of(&mut editor, (1, 1), (3, 2)), MARCH);
    // The headers that are selected too are no values.
    assert_eq!(of(&mut editor, (0, 0), (3, 2)), MARCH);
    // The whole table: a square of 4 by 3 has its columns as series.
    assert_eq!(
        of(&mut editor, (0, 0), (4, 3)),
        "Jan Feb Mar  | Green: 10 11 12 - | Black: 20 21 22 - | White: 30 31 32 -"
    );
    // The guide's other way is a choice.
    let areas = [(table, Area::between((1, 1), (3, 2)))];
    let cells = editor.document().chart_cells(sheet, &areas, Some(true));
    assert_eq!(cells.unwrap().series.len(), 3);
    // Without headers there are letters, and numbers from 1.
    change(&mut editor, table, |table| {
        table.set_header_rows(0).unwrap();
        table.set_header_cols(0).unwrap();
    });
    assert_eq!(
        of(&mut editor, (1, 1), (3, 2)),
        "1 2 3 | B: 10 11 12 | C: 20 21 22"
    );
    assert_eq!(
        of(&mut editor, (1, 1), (2, 3)),
        "1 2 3 | 2: 10 20 30 | 3: 11 21 31"
    );
}

/// T117 AC-4: cells in several places make one chart, and those of headers
/// alone are its values.
#[test]
fn t117_cells_in_several_places_make_one_chart() {
    let (mut editor, sheet, table) = sales();
    let columns = [
        (table, Area::between((0, 1), (4, 1))),
        (table, Area::between((0, 3), (4, 3))),
    ];
    let id = chart(&mut editor, sheet, &columns);
    assert_eq!(
        shown(&editor, id),
        "Jan Feb Mar  | Green: 10 11 12 - | White: 30 31 32 -"
    );
    let parts = [
        (table, Area::between((1, 1), (1, 1))),
        (table, Area::between((1, 3), (1, 3))),
        (table, Area::between((3, 1), (3, 1))),
        (table, Area::between((3, 3), (3, 3))),
    ];
    let id = chart(&mut editor, sheet, &parts);
    assert_eq!(shown(&editor, id), "Green White | Jan: 10 30 | Mar: 12 32");
    let headers = [(table, Area::between((0, 1), (0, 3)))];
    let id = chart(&mut editor, sheet, &headers);
    assert_eq!(kept(&editor, id).series_count(), 1);
    // Past the table there is nothing.
    let past = [(table, Area::between((9, 9), (9, 9)))];
    assert!(editor.document().chart_cells(sheet, &past, None).is_none());
}

/// T117 AC-5, T117 AC-9: the values change with the cells and with what the
/// formulas give, and have the format of the cells.
#[test]
fn t117_a_chart_shows_its_cells_as_they_are() {
    let (mut editor, sheet, table) = sales();
    let id = chart(
        &mut editor,
        sheet,
        &[(table, Area::between((1, 1), (3, 2)))],
    );
    write(&mut editor, table, 1, 1, "7");
    write(&mut editor, table, 2, 1, "=B2*2");
    write(&mut editor, table, 3, 1, "none");
    write(&mut editor, table, 0, 2, "Dark");
    assert_eq!(
        shown(&editor, id),
        "Jan Feb Mar | Green: 7 14 - | Dark: 20 21 22"
    );
    write(&mut editor, table, 3, 1, "12");
    let price = Format::Currency {
        symbol: "€".into(),
        decimals: Some(2),
        thousands: true,
        negative: Negative::Minus,
        accounting: false,
    };
    change(&mut editor, table, |table| {
        table.cell_mut(1, 1).format = price.clone();
    });
    let document = editor.document();
    let chart = document.chart_shown(id, kept(&editor, id), now(), &Locale::en_us());
    assert_eq!(chart.data.formats[0], Some(price));
    // A duration is a number of days, which its format writes.
    write(&mut editor, table, 1, 1, "36h");
    let document = editor.document();
    let chart = document.chart_shown(id, kept(&editor, id), now(), &Locale::en_us());
    assert_eq!(chart.value(0, 0), Some(1.5));
    let chart = chart.formatted();
    let labels = &chart.style(0).labels.number;
    assert_eq!(labels.write(1.5, &Locale::en_us()), "1d 12h");
}

/// T117 AC-6, T117 AC-7: the chart goes with its cells, and Undo with them.
#[test]
fn t117_a_chart_follows_its_cells() {
    let (mut editor, sheet, table) = sales();
    let id = chart(
        &mut editor,
        sheet,
        &[(table, Area::between((1, 1), (3, 2)))],
    );
    assert_eq!(shown(&editor, id), MARCH);
    // A row between them enters, and leaves.
    change(&mut editor, table, |table| {
        table.insert_rows(2, 1).unwrap();
    });
    assert_eq!(
        shown(&editor, id),
        "Jan  Feb Mar | Green: 10 - 11 12 | Black: 20 - 21 22"
    );
    assert!(editor.undo().unwrap());
    assert_eq!(shown(&editor, id), MARCH);
    change(&mut editor, table, |table| {
        table.delete_rows(1, 1).unwrap();
    });
    assert_eq!(shown(&editor, id), "Feb Mar | Green: 11 12 | Black: 21 22");
    assert!(editor.undo().unwrap());
    // A column before them takes them along, and one of them takes its series.
    change(&mut editor, table, |table| {
        table.insert_cols(1, 1).unwrap();
    });
    assert_eq!(shown(&editor, id), MARCH);
    change(&mut editor, table, |table| {
        table.delete_cols(2, 1).unwrap();
    });
    assert_eq!(shown(&editor, id), "Jan Feb Mar | Black: 20 21 22");
    assert_eq!(kept(&editor, id).cells.as_ref().unwrap().series.len(), 1);
    assert!(editor.undo().unwrap());
    assert_eq!(shown(&editor, id), MARCH);
    // New names of the table and of its sheet.
    change(&mut editor, table, |table| table.name = "Teas".into());
    let named =
        |editor: &Editor| kept(editor, id).cells.clone().unwrap().series[0].values[0].clone();
    assert_eq!(named(&editor), "Teas::C2:C4");
    assert_eq!(shown(&editor, id), MARCH);
}

/// T117 AC-6: a whole column of the body goes on taking the whole of it.
#[test]
fn t117_a_chart_of_whole_columns_takes_new_rows() {
    let (mut editor, sheet, table) = sales();
    let whole = [(table, Area::between((1, 1), (4, 2)))];
    let id = chart(&mut editor, sheet, &whole);
    let first = kept(&editor, id).cells.clone().unwrap().series[0].clone();
    assert_eq!(first.values, ["Sales::B"]);
    change(&mut editor, table, |table| {
        table.insert_rows(5, 1).unwrap();
    });
    write(&mut editor, table, 5, 0, "May");
    write(&mut editor, table, 5, 1, "14");
    assert_eq!(
        shown(&editor, id),
        "Jan Feb Mar  May | Green: 10 11 12 - 14 | Black: 20 21 22 - -"
    );
}

/// T117 AC-8: without its table the chart stays, with no data, until Undo.
#[test]
fn t117_a_chart_without_its_table_has_no_data() {
    let (mut editor, sheet, table) = sales();
    let id = chart(
        &mut editor,
        sheet,
        &[(table, Area::between((1, 1), (3, 2)))],
    );
    let remove = |edit: &mut Edit| edit.remove_object(table);
    editor.edit("Delete", remove).unwrap();
    assert_eq!(shown(&editor, id), "");
    assert_eq!(kept(&editor, id).cells, Some(ChartCells::default()));
    assert!(editor.undo().unwrap());
    write(&mut editor, table, 1, 1, "8");
    assert!(shown(&editor, id).contains("Green: 8 11 12"));
}

/// T117 AC-10: a copy reads the same cells from any sheet, and one for another
/// document has the values.
#[test]
fn t117_a_copy_of_a_chart_reads_the_same_cells() {
    let (mut editor, sheet, table) = sales();
    let id = chart(
        &mut editor,
        sheet,
        &[(table, Area::between((1, 1), (3, 2)))],
    );
    change(&mut editor, table, |table| {
        table.cell_mut(1, 1).format = Format::Fraction {
            precision: FractionPrecision::UpTo(1),
        };
    });
    write(&mut editor, table, 1, 1, "7");
    let last = "Jan Feb Mar | Green: 7 11 12 | Black: 20 21 22";
    let object = editor.document().objects().get(id).unwrap().clone();
    let mut copy = editor.document().charts_apart(&object);
    let add_sheet = |edit: &mut Edit| edit.add_sheet(None, "Other", "Table");
    let other = editor.edit("Add Sheet", add_sheet).unwrap();
    let pasted = add(&mut editor, copy.kind.clone(), Anchor::Sheet(other));
    assert_eq!(shown(&editor, pasted), last);
    write(&mut editor, table, 1, 1, "8");
    assert!(shown(&editor, pasted).contains("Green: 8 11 12"));
    desk_model::without_cells(&mut copy);
    let ObjectKind::Chart(chart) = &copy.kind else {
        panic!("no chart")
    };
    assert!(chart.cells.is_none());
    assert_eq!(chart.value(0, 0), Some(7.0));
    assert_eq!(chart.series_name(0), "Green");
    // The format of the cells is its own now.
    let labels = &chart.style(0).labels.number;
    assert_eq!(
        labels.format,
        Some(Format::Fraction {
            precision: FractionPrecision::UpTo(1)
        })
    );
}

/// T117 AC-15: a bubble chart of two series of cells takes the sizes from the
/// cells of the second.
#[test]
fn t117_a_bubble_chart_of_two_series_has_sizes() {
    let (mut editor, sheet, table) = sales();
    let area = [(table, Area::between((1, 1), (3, 2)))];
    let document = editor.document();
    let cells = document.chart_cells(sheet, &area, None).unwrap();
    let new = document.chart_with_cells(sheet, Chart::new(ChartKind::Bubble), cells.clone());
    let mut column = document.chart_with_cells(sheet, Chart::new(ChartKind::Column), cells);
    column.set_kind(ChartKind::Bubble, "Size");
    for chart in [new, column] {
        assert_eq!(chart.point_series().len(), 1);
        let kind = ObjectKind::Chart(Arc::new(chart));
        let id = add(&mut editor, kind, Anchor::Sheet(sheet));
        write(&mut editor, table, 1, 2, "25");
        assert!(shown(&editor, id).ends_with("| Black: 25 21 22 | Black: 25 21 22"));
    }
}

/// T117 AC-13: past a million cells a chart keeps what it showed.
#[test]
fn t117_a_chart_reads_so_many_cells() {
    let (mut editor, sheet, table) = sales();
    change(&mut editor, table, |table| {
        table.insert_rows(5, 50_000).unwrap();
    });
    let area = Area::between((1, 1), (4, 1));
    let cells = editor.document().chart_cells(sheet, &[(table, area)], None);
    let mut cells = cells.unwrap();
    let own = |cells| {
        let chart = Chart::new(ChartKind::Column);
        let chart = editor.document().chart_with_cells(sheet, chart, cells);
        chart.series_name(0).to_owned()
    };
    let first = Chart::new(ChartKind::Column).series_name(0).to_owned();
    cells.series[0].values = vec!["Sales::B2:B50001".into(); 20];
    assert_eq!(own(cells.clone()), "Green");
    cells.series[0].values = vec!["Sales::B2:B50001".into(); 21];
    assert_eq!(own(cells), first);
}

/// The chart of an object as the mode of its references leaves it.
fn put(editor: &mut Editor, id: NodeId, chart: Option<Chart>) {
    let mut object = editor.document().objects().get(id).unwrap().clone();
    object.kind = ObjectKind::Chart(Arc::new(chart.expect("a chart with other cells")));
    let replace = |edit: &mut Edit| edit.replace_object(object);
    editor.edit("Edit Chart Data", replace).unwrap();
}

/// T117, C5-chart-references AC-5, AC-7 and AC-10: cells enter a chart as series
/// and leave it, and the looks of the others stay.
#[test]
fn t117_cells_enter_a_chart_and_leave_it() {
    let (mut editor, sheet, table) = sales();
    let area = |a, b| (table, Area::between(a, b));
    let id = chart(&mut editor, sheet, &[area((1, 1), (3, 1))]);
    assert!(!editor.document().chart_plots_rows(id));
    // One column more, that has its color by its place, and then a mark.
    let more = editor
        .document()
        .chart_with_more(id, &[area((1, 3), (3, 3))]);
    put(&mut editor, id, more);
    assert_eq!(
        shown(&editor, id),
        "Jan Feb Mar | Green: 10 11 12 | White: 30 31 32"
    );
    let colors: Vec<_> = (0..2).map(|s| kept(&editor, id).style(s).color()).collect();
    let series = editor.document().chart_references(id);
    assert_eq!(series.len(), 2);
    assert_eq!(series[1].name, Some((table, Area::cell(0, 3))));
    assert_eq!(series[1].values, [Some(area((1, 3), (3, 3)))]);
    // The same cells again are no new series.
    let again = editor
        .document()
        .chart_with_more(id, &[area((1, 1), (3, 1))]);
    assert!(again.is_none());
    // The one that stays keeps the color that it showed.
    let less = editor.document().chart_without(id, 0);
    put(&mut editor, id, less);
    assert_eq!(shown(&editor, id), "Jan Feb Mar | White: 30 31 32");
    assert_eq!(kept(&editor, id).style(0).color(), colors[1]);
    assert!(editor.document().chart_without(id, 1).is_none());
    // Without any, it takes the next cells, the other way too.
    let none = editor.document().chart_without(id, 0);
    put(&mut editor, id, none);
    assert_eq!(shown(&editor, id), "");
    assert!(editor.document().chart_references(id).is_empty());
    let more = editor
        .document()
        .chart_with_more(id, &[area((2, 1), (2, 3))]);
    put(&mut editor, id, more);
    assert_eq!(shown(&editor, id), "Green Black White | Feb: 11 21 31");
    assert!(editor.document().chart_plots_rows(id));
}

/// T117, C5-chart-references AC-9: a series takes more or fewer cells, and the
/// names of the categories go along with the first.
#[test]
fn t117_a_series_takes_more_and_fewer_cells() {
    let (mut editor, sheet, table) = sales();
    let area = |a, b| (table, Area::between(a, b));
    let id = chart(
        &mut editor,
        sheet,
        &[area((1, 1), (2, 1)), area((1, 2), (2, 2))],
    );
    assert_eq!(shown(&editor, id), "Jan Feb | Green: 10 11 | Black: 20 21");
    let more = editor
        .document()
        .chart_with_values(id, (0, 0), area((1, 1), (3, 1)));
    put(&mut editor, id, more);
    assert_eq!(
        shown(&editor, id),
        "Jan Feb Mar | Green: 10 11 12 | Black: 20 21 -"
    );
    let less = editor
        .document()
        .chart_with_values(id, (1, 0), area((2, 2), (2, 2)));
    put(&mut editor, id, less);
    assert_eq!(
        shown(&editor, id),
        "Jan Feb Mar | Green: 10 11 12 | Black: 21 - -"
    );
    // A cell of another line is no cell of the series.
    let across = editor
        .document()
        .chart_with_values(id, (1, 0), area((1, 1), (3, 2)));
    assert!(across.is_none());
}

/// T117, C5-chart-references AC-11: the same cells the other way, and back.
#[test]
fn t117_rows_or_columns_are_the_series_of_the_same_cells() {
    let (mut editor, sheet, table) = sales();
    let id = chart(
        &mut editor,
        sheet,
        &[(table, Area::between((1, 1), (3, 2)))],
    );
    let rows = editor.document().chart_plotted(id, true);
    put(&mut editor, id, rows);
    assert_eq!(
        shown(&editor, id),
        "Green Black | Jan: 10 20 | Feb: 11 21 | Mar: 12 22"
    );
    assert!(editor.document().chart_plots_rows(id));
    let columns = editor.document().chart_plotted(id, false);
    put(&mut editor, id, columns);
    assert_eq!(shown(&editor, id), MARCH);
}

/// T117, C5-chart-references AC-1: the cells take the place of the data that a
/// chart of a sheet has of its own, and those of another sheet enter it too.
#[test]
fn t117_a_chart_with_data_of_its_own_takes_cells() {
    let (mut editor, sheet, table) = sales();
    let own = ObjectKind::Chart(Arc::new(Chart::new(ChartKind::Column)));
    let id = add(&mut editor, own, Anchor::Sheet(sheet));
    assert!(editor.document().chart_references(id).is_empty());
    let area = (table, Area::between((1, 1), (3, 1)));
    let new = editor.document().chart_with_more(id, &[area]);
    put(&mut editor, id, new);
    assert_eq!(shown(&editor, id), "Jan Feb Mar | Green: 10 11 12");
    // In a document of text there are no cells to choose.
    let mut text = Editor::new(Document::new_page_layout());
    let own = ObjectKind::Chart(Arc::new(Chart::new(ChartKind::Column)));
    let id = add(&mut text, own, Anchor::Page(0));
    assert!(text.document().chart_with_more(id, &[area]).is_none());
}

/// T117, C5-chart-references AC-14, AC-15 and AC-17: the cells of a series, of
/// its name and of the categories, typed in.
#[test]
fn t117_the_cells_of_a_series_are_typed() {
    let (mut editor, sheet, table) = sales();
    let id = chart(
        &mut editor,
        sheet,
        &[(table, Area::between((1, 1), (3, 2)))],
    );
    let field = |editor: &Editor, field: ChartField| field.text(kept(editor, id)).unwrap();
    let typed = |editor: &Editor, field, text| editor.document().chart_with_field(id, field, text);
    let values = field(&editor, ChartField::Values(1));
    assert!(values.contains("::"), "{values}");
    assert_eq!(
        typed(&editor, ChartField::Values(1), &values).unwrap(),
        *kept(&editor, id)
    );

    // Without a table, it is the one that the field had.
    let new = typed(&editor, ChartField::Values(1), "C2:C3");
    put(&mut editor, id, new);
    assert_eq!(
        shown(&editor, id),
        "Jan Feb Mar | Green: 10 11 12 | Black: 20 21 -"
    );
    let new = typed(&editor, ChartField::Values(1), "C2, C4");
    put(&mut editor, id, new);
    assert_eq!(field(&editor, ChartField::Values(1)).split(", ").count(), 2);
    let new = typed(&editor, ChartField::Name(1), "A1");
    put(&mut editor, id, new);
    let new = typed(&editor, ChartField::Name(0), "");
    put(&mut editor, id, new);
    let new = typed(&editor, ChartField::Categories, "A2, A3");
    put(&mut editor, id, new);
    assert_eq!(kept(&editor, id).category_name(0), "Jan");
    assert_eq!(kept(&editor, id).category_name(2), "3");

    // A whole column takes the rows that the table gains, and a range does not.
    for (text, kept) in [("Black", "C"), ("C", "C"), ("C2:C4", "C2:C4")] {
        let new = typed(&editor, ChartField::Values(1), text);
        let new = ChartField::Values(1).text(&new.unwrap()).unwrap();
        assert!(new.ends_with(&format!("::{kept}")), "{text}: {new}");
    }

    // What names no line of cells changes nothing.
    for (field, text) in [
        (ChartField::Values(0), ""),
        (ChartField::Values(0), "12"),
        (ChartField::Values(0), "B2:C4"),
        (ChartField::Values(0), "Nowhere::B2:B4"),
        (ChartField::Values(0), "B2:B4)+SUM(B2"),
        (ChartField::Values(9), "B2:B4"),
        (ChartField::Name(0), "B2:B4"),
        (ChartField::Name(0), "A1, A2"),
    ] {
        assert!(typed(&editor, field, text).is_none(), "{field:?} {text}");
    }
}

/// T117, C5-chart-references AC-16: a series goes to another place with its look.
#[test]
fn t117_the_order_of_the_series_changes() {
    let (mut editor, sheet, table) = sales();
    let id = chart(
        &mut editor,
        sheet,
        &[(table, Area::between((1, 1), (3, 2)))],
    );
    let look = kept(&editor, id).style(1);
    let new = editor.document().chart_reordered(id, 1, 0);
    put(&mut editor, id, new);
    assert_eq!(
        shown(&editor, id),
        "Jan Feb Mar | Black: 20 21 22 | Green: 10 11 12"
    );
    assert_eq!(kept(&editor, id).style(0), look);
    for (from, to) in [(0, 0), (0, 2), (2, 0)] {
        assert!(editor.document().chart_reordered(id, from, to).is_none());
    }

    // The x values that all share stay first.
    let mut new = kept(&editor, id).clone();
    new.set_kind(ChartKind::Scatter, "Size");
    new.share_x = true;
    put(&mut editor, id, Some(new));
    assert!(editor.document().chart_reordered(id, 0, 1).is_none());
}

// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: MPL-2.0

//! Files made to make Desk do far more work than their size, found by
//! the security audit of phase SA.

use desk_iwork::drawables::DrawableKind;
use desk_iwork::iwa::{Archive, Writer, write_archive};
use desk_iwork::pages::parse_pages;
use desk_iwork::tables::CellContent;

/// S-008: one model of a table that a thousand objects name is not read
/// as a thousand full tables: the cells of all the tables of a document
/// are counted together.
#[test]
fn s008_one_table_model_named_many_times_is_bounded() {
    let side = 316;
    let columns = "<sf:grid-column/>".repeat(side);
    let rows = "<sf:grid-row/>".repeat(side);
    let model = format!(
        r#"<sf:tabular-info><sf:tabular-model sfa:ID="m"><sf:grid><sf:columns>{columns}</sf:columns><sf:rows>{rows}</sf:rows><sf:datasource/></sf:grid></sf:tabular-model></sf:tabular-info>"#
    );
    let named =
        r#"<sf:tabular-info><sf:tabular-model sfa:IDREF="m"/></sf:tabular-info>"#.repeat(1000);
    let index = format!(
        r#"<?xml version="1.0"?><sl:document xmlns:sl="http://developer.apple.com/namespaces/sl" xmlns:sf="http://developer.apple.com/namespaces/sf" xmlns:sfa="http://developer.apple.com/namespaces/sfa"><sl:drawables><sl:page-group sl:page="1">{model}{named}</sl:page-group></sl:drawables></sl:document>"#
    );
    let document = parse_pages(&index).unwrap();
    let cells: usize = document
        .drawables
        .iter()
        .filter_map(|d| match &d.kind {
            DrawableKind::Table(t) => Some(t.rows() as usize * t.cols() as usize),
            _ => None,
        })
        .sum();
    assert!(cells > 0 && cells <= 1 << 20, "{cells} cells");
}

fn iwa(objects: Vec<(u64, u32, Writer)>) -> desk_iwork::PagesDocument {
    let mut archive = Archive::new();
    archive.add(&write_archive(&objects)).unwrap();
    desk_iwork::iwa::pages::read(&archive).unwrap()
}

/// A page group that places the object `id` `times` times.
fn placed(times: usize, id: u64) -> Writer {
    let mut page = Writer::new().uint(1, 0);
    for _ in 0..times {
        page = page.message(4, &Writer::new().reference(1, id));
    }
    Writer::new().message(1, &page)
}

/// S-022: a current .pages file that places one table model twenty
/// times reads no more cells in all than the reader of Pages '09 does.
#[test]
fn s022_one_iwa_table_placed_many_times_is_bounded() {
    let document = iwa(vec![
        (1, 10000, Writer::new().reference(3, 2)),
        (2, 10010, placed(20, 3)),
        (3, 6000, Writer::new().reference(2, 4)),
        (4, 6001, Writer::new().uint(6, 316).uint(7, 316)),
    ]);
    let cells: usize = document
        .drawables
        .iter()
        .filter_map(|d| match &d.kind {
            DrawableKind::Table(t) => Some(t.cell_looks.len()),
            _ => None,
        })
        .sum();
    assert!(cells > 0 && cells <= 1 << 20, "{cells} cells");
}

/// S-021: cells that all name one long text of the list of a table do
/// not each hold a copy of it past what a document may hold.
#[test]
fn s021_cells_naming_one_long_text_are_bounded() {
    let long = "x".repeat(256 << 10);
    // A record of a cell with text: the text is the first of the list.
    let mut record = vec![0u8, 3, 0, 0, 0, 0, 0, 0];
    record.extend(8u32.to_le_bytes());
    record.extend(0u32.to_le_bytes());
    // Every column of a row names the record at the start.
    let places = vec![0u8; 316 * 2];
    let mut tile = Writer::new();
    for row in 0..2 {
        tile = tile.message(
            5,
            &Writer::new()
                .uint(1, row)
                .bytes(6, &record)
                .bytes(7, &places),
        );
    }
    let grid = Writer::new().reference(4, 6).message(
        3,
        &Writer::new().message(1, &Writer::new().uint(1, 0).reference(2, 5)),
    );
    let document = iwa(vec![
        (1, 10000, Writer::new().reference(3, 2)),
        (2, 10010, placed(1, 3)),
        (3, 6000, Writer::new().reference(2, 4)),
        (
            4,
            6001,
            Writer::new().uint(6, 316).uint(7, 316).message(4, &grid),
        ),
        (5, 6002, tile),
        (
            6,
            6005,
            Writer::new()
                .uint(1, 1)
                .message(3, &Writer::new().uint(1, 0).string(3, &long)),
        ),
    ]);
    let bytes: usize = document
        .drawables
        .iter()
        .filter_map(|d| match &d.kind {
            DrawableKind::Table(t) => Some(t),
            _ => None,
        })
        .flat_map(|t| &t.cells)
        .filter_map(|c| match &c.content {
            CellContent::Text(text) => Some(text.len()),
            _ => None,
        })
        .sum();
    assert!(bytes > 0 && bytes <= 64 << 20, "{bytes} bytes of text");
}

/// S-022: a table placed again is not read again: placing a small table
/// with a long list of texts a thousand times costs about what placing
/// it once does, times the cells it holds.
#[test]
fn s022_a_table_placed_again_is_not_read_again() {
    let mut list = Writer::new().uint(1, 1);
    for i in 0..50_000 {
        list = list.message(3, &Writer::new().uint(1, i).string(3, "x"));
    }
    let grid = Writer::new().reference(4, 6);
    let reading = |times| {
        let started = std::time::Instant::now();
        let document = iwa(vec![
            (1, 10000, Writer::new().reference(3, 2)),
            (2, 10010, placed(times, 3)),
            (3, 6000, Writer::new().reference(2, 4)),
            (
                4,
                6001,
                Writer::new().uint(6, 1).uint(7, 1).message(4, &grid),
            ),
            (6, 6005, list.clone()),
        ]);
        let tables = document
            .drawables
            .iter()
            .filter(|d| matches!(d.kind, DrawableKind::Table(_)))
            .count();
        assert_eq!(tables, times);
        started.elapsed()
    };
    let once = reading(1);
    let many = reading(1000);
    assert!(
        many < once * 20 + std::time::Duration::from_secs(1),
        "{many:?} against {once:?}"
    );
}

/// S-022: tables of their own that all name one long list of texts read
/// that list once.
#[test]
fn s022_tables_that_share_a_list_read_it_once() {
    let mut list = Writer::new().uint(1, 1);
    for i in 0..50_000 {
        list = list.message(3, &Writer::new().uint(1, i).string(3, "x"));
    }
    let grid = Writer::new().reference(4, 2);
    let reading = |tables: u64| {
        let started = std::time::Instant::now();
        let mut page = Writer::new().uint(1, 0);
        let mut objects = vec![(2, 6005, list.clone())];
        for t in 0..tables {
            let (info, model) = (10 + 2 * t, 11 + 2 * t);
            page = page.message(4, &Writer::new().reference(1, info));
            objects.push((info, 6000, Writer::new().reference(2, model)));
            objects.push((
                model,
                6001,
                Writer::new().uint(6, 1).uint(7, 1).message(4, &grid),
            ));
        }
        objects.push((1, 10000, Writer::new().reference(3, 3)));
        objects.push((3, 10010, Writer::new().message(1, &page)));
        let document = iwa(objects);
        let read = document
            .drawables
            .iter()
            .filter(|d| matches!(d.kind, DrawableKind::Table(_)))
            .count();
        assert_eq!(read as u64, tables);
        started.elapsed()
    };
    let once = reading(1);
    let many = reading(1000);
    assert!(
        many < once * 20 + std::time::Duration::from_secs(1),
        "{many:?} against {once:?}"
    );
}

/// An index of Pages '09 with styles, and objects on its first page.
fn index_of(styles: &str, objects: &str) -> String {
    format!(
        r#"<?xml version="1.0"?><sl:document xmlns:sl="http://developer.apple.com/namespaces/sl" xmlns:sf="http://developer.apple.com/namespaces/sf" xmlns:sfa="http://developer.apple.com/namespaces/sfa">{styles}<sl:drawables><sl:page-group sl:page="1">{objects}</sl:page-group></sl:drawables></sl:document>"#
    )
}

/// S-046: a style with a long text that ten thousand shapes share is not
/// copied whole for each: the styles of the objects of a document are counted
/// together.
#[test]
fn s046_one_style_of_many_shapes_is_bounded() {
    let long = "x".repeat(100 << 10);
    let styles = format!(
        r#"<sf:graphic-style sfa:ID="s"><sf:property-map><sf:opacity><sf:number sfa:number="0.5" sfa:type="f"/></sf:opacity><sf:long><sf:string sfa:string="{long}"/></sf:long></sf:property-map></sf:graphic-style>"#
    );
    let shape = r#"<sf:drawable-shape><sf:geometry><sf:size sfa:w="10" sfa:h="10"/><sf:position sfa:x="0" sfa:y="0"/></sf:geometry><sf:style><sf:graphic-style-ref sfa:IDREF="s"/></sf:style></sf:drawable-shape>"#;
    let document = parse_pages(&index_of(&styles, &shape.repeat(10_000))).unwrap();
    assert_eq!(document.drawables.len(), 10_000, "every shape is there");
    assert_eq!(document.drawables[0].style.number("opacity"), Some(0.5));
    let looks = document.drawables.iter();
    let text: usize = looks
        .map(|d| d.style.string("long").map_or(0, str::len))
        .sum();
    assert!(text <= 1 << 28, "{text} bytes");
}

/// S-046: thousands of series that share a look read it once.
#[test]
fn s046_the_series_of_a_chart_share_their_looks() {
    let long = "x".repeat(100 << 10);
    let of =
        |n| format!(r#"<sf:Series_{n}><sf:chart-series-style-ref sfa:IDREF="s"/></sf:Series_{n}>"#);
    let all: String = (0..6).map(of).collect();
    let styles = format!(
        r#"<sf:chart-series-style sfa:ID="s"><sf:property-map><sf:long><sf:string sfa:string="{long}"/></sf:long></sf:property-map></sf:chart-series-style><sf:chart-style sfa:ID="c"><sf:property-map>{all}</sf:property-map></sf:chart-style>"#
    );
    let numbers = r#"<sfa:number sfa:number="1" sfa:type="i"/>"#.repeat(60_000);
    let chart = format!(
        r#"<sf:chart-info sf:chart-type="2"><sf:style><sf:chart-style-ref sfa:IDREF="c"/></sf:style><sf:chart-model sf:chart-direction="0"><sf:chart-data><sf:mutable-array>{numbers}</sf:mutable-array></sf:chart-data></sf:chart-model></sf:chart-info>"#
    );
    let document = parse_pages(&index_of(&styles, &chart)).unwrap();
    let DrawableKind::Chart(chart) = &document.drawables[0].kind else {
        panic!("{:?}", document.drawables[0].kind);
    };
    assert_eq!((chart.rows.len(), chart.columns.len()), (60_000, 1));
    assert_eq!((chart.series.len(), chart.looks.len()), (60_000, 6));
    assert!(chart.looks[0].style.string("long").is_some());
    // The seventh series looks like the first.
    assert_eq!(chart.series[6].look, chart.series[0].look);
}

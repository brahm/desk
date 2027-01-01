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

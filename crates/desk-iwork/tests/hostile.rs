// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: MPL-2.0

//! Files made to make Desk do far more work than their size, found by
//! the security audit of phase SA.

use desk_iwork::pages::{DrawableKind, parse_pages};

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
    let named = r#"<sf:tabular-info><sf:tabular-model sfa:IDREF="m"/></sf:tabular-info>"#
        .repeat(1000);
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

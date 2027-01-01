// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The tables of a spreadsheet as the source of a mail merge (MAL-05).

use desk_model::MergeTable;

use crate::FilterError;

/// The tables of a spreadsheet of ODF, of the bytes of its package or of
/// its flat XML in UTF-8. Only their text is read, without the document.
pub fn merge_tables(bytes: &[u8]) -> Result<Vec<MergeTable>, FilterError> {
    let sheets = if bytes.starts_with(b"PK") {
        desk_odf::read_package_sheets(bytes)?
    } else {
        desk_odf::read_sheets(&String::from_utf8_lossy(bytes))?
    };
    Ok(sheets
        .into_iter()
        .map(|sheet| MergeTable {
            name: sheet.name,
            rows: sheet.rows,
            truncated: sheet.truncated,
        })
        .collect())
}

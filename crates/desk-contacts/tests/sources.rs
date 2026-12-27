// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The records of a spreadsheet of ODF as the source of a mail merge
//! (MAL-05).

use desk_contacts::{Records, SourceError, read_source};
use desk_model::{MergeSource, MergeTable};

fn table(name: &str, rows: &[&[&str]]) -> MergeTable {
    MergeTable {
        name: name.into(),
        rows: rows
            .iter()
            .map(|r| r.iter().map(|c| (*c).to_owned()).collect())
            .collect(),
        truncated: false,
    }
}

fn read(name: Option<&str>) -> Result<Records, SourceError> {
    let source = MergeSource::Spreadsheet {
        file: "/home/ana/Clients.ods".into(),
        table: name.map(Into::into),
    };
    read_source(
        &source,
        |_| Ok(&b"the bytes"[..]),
        |bytes| {
            assert_eq!(bytes, b"the bytes");
            Ok(vec![
                table("Notes", &[]),
                table(
                    "2026",
                    &[
                        &["Empresa", "Cidade"],
                        &["Desk", "Lisboa"],
                        &["Brahm", "São Paulo"],
                    ],
                ),
                table("2025", &[&["Company"], &["Old"]]),
            ])
        },
    )
}

#[test]
fn mal_05_a_table_of_a_spreadsheet_gives_the_records() {
    // Without a table, the first with rows.
    let records = read(None).unwrap();
    assert_eq!(records.tables, ["Notes", "2026", "2025"]);
    assert_eq!(records.fields, ["Empresa", "Cidade"]);
    assert_eq!(records.len(), 2);
    assert_eq!(records.value(1, "Company"), Some("Brahm"));
    assert_eq!(records.value(1, "City"), Some("São Paulo"));
    let records = read(Some("2025")).unwrap();
    assert_eq!(records.value(0, "Company"), Some("Old"));
    assert!(matches!(read(Some("2024")), Err(SourceError::NoTable(_))));
}

#[test]
fn mal_05_flat_xml_is_given_in_utf_8_and_what_cannot_be_read_is_an_error() {
    let source = MergeSource::Spreadsheet {
        file: "/home/ana/Clients.fods".into(),
        table: None,
    };
    // UTF-16, as a program of Windows may write it.
    let utf_16: Vec<u8> = "\u{feff}<São/>"
        .encode_utf16()
        .flat_map(u16::to_le_bytes)
        .collect();
    let error = read_source(
        &source,
        |_| Ok(&utf_16[..]),
        |bytes| Err(String::from_utf8(bytes.to_vec()).unwrap()),
    );
    assert!(matches!(error, Err(SourceError::Spreadsheet(xml)) if xml == "<São/>"));
}

#[test]
fn mal_04_a_missing_address_takes_another_of_its_kind() {
    let records = Records::of_table(&[
        vec!["Name".into(), "Work Address".into(), "Home Phone".into()],
        vec!["Ana".into(), "1 Rua A".into(), String::new()],
    ]);
    assert_eq!(records.datum(0, "Home Address"), Some("1 Rua A"));
    assert_eq!(records.datum(0, "Endereço residencial"), Some("1 Rua A"));
    assert_eq!(records.datum(0, "Work Address"), Some("1 Rua A"));
    assert_eq!(records.datum(0, "Address"), Some("1 Rua A"));
    // A phone has no other to take, and a name is no kind.
    assert_eq!(records.datum(0, "Work Phone"), None);
    assert_eq!(records.datum(0, "Company"), None);
}

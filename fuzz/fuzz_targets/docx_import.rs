// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Word documents into the model (W170): the parts of a package, as
//! `word/document.xml`, `word/styles.xml`, `word/numbering.xml`,
//! `word/footnotes.xml` and `word/comments.xml` separated by NUL bytes,
//! put in a package and read. Lists, sections, notes, comments and
//! changes that make no sense must not panic, and what is read must save
//! as ODT and read again.

#![no_main]

use std::io::{Cursor, Write};

use libfuzzer_sys::fuzz_target;

const TYPES: &str = r#"<?xml version="1.0" encoding="UTF-8"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/></Types>"#;
const ROOT: &str = r#"<?xml version="1.0" encoding="UTF-8"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>"#;
const RELS: &str = r#"<?xml version="1.0" encoding="UTF-8"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles" Target="styles.xml"/><Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/numbering" Target="numbering.xml"/><Relationship Id="rId3" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/footnotes" Target="footnotes.xml"/><Relationship Id="rId4" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/comments" Target="comments.xml"/><Relationship Id="rId5" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/header" Target="header1.xml"/></Relationships>"#;

fuzz_target!(|data: &[u8]| {
    let Ok(text) = std::str::from_utf8(data) else {
        return;
    };
    let mut parts = text.splitn(6, '\0');
    let mut bytes = Vec::new();
    {
        let mut zip = zip::ZipWriter::new(Cursor::new(&mut bytes));
        let stored = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Stored);
        let mut put = |name: &str, content: &str| {
            zip.start_file(name, stored).unwrap();
            zip.write_all(content.as_bytes()).unwrap();
        };
        put("[Content_Types].xml", TYPES);
        put("_rels/.rels", ROOT);
        put("word/_rels/document.xml.rels", RELS);
        for name in [
            "word/document.xml",
            "word/styles.xml",
            "word/numbering.xml",
            "word/footnotes.xml",
            "word/comments.xml",
            "word/header1.xml",
        ] {
            if let Some(part) = parts.next() {
                put(name, part);
            }
        }
        zip.finish().unwrap();
    }
    let Ok(document) = desk_filters::read_docx(&bytes) else {
        return;
    };
    let saved = desk_filters::write_odt(&document).expect("what is read saves as ODT");
    desk_filters::read_odt(&saved).expect("and reads again");
    // And it goes to Word and back.
    let word = desk_filters::write_docx(&document, &Default::default())
        .expect("what is read saves as Word");
    desk_filters::read_docx(&word).expect("and reads again from Word");
});

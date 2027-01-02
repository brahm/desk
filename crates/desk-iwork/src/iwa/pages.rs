// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: MPL-2.0

//! A Pages document of the current apps, from its objects, as the same
//! [`PagesDocument`] that the reader of Pages '09 makes.
//!
//! The document is the object 1, of type 10000. Its field 4 is the text
//! of the body, its field 3 the objects on its pages, and its fields 30 to
//! 42 the paper. The sections of the text name the masters of its pages,
//! which have the headers and footers.

use crate::error::IworkError;
use crate::iwa::archive::Archive;
use crate::iwa::text::{Reader, style_ident, stylesheet};
use crate::iwa::{kind, objects, tables};
use crate::pages::PagesDocument;
use crate::sf::{Family, Properties, Style, Value};
use crate::text::Paragraph;

/// Reads the document of Pages from its objects.
pub fn read(archive: &Archive) -> Result<PagesDocument, IworkError> {
    read_with(archive, &|_| true)
}

/// Reads the document of Pages from its objects, with the files of its
/// package at the first of their paths that `exists` finds.
pub fn read_with(
    archive: &Archive,
    exists: &dyn Fn(&str) -> bool,
) -> Result<PagesDocument, IworkError> {
    let root = match archive.get(1) {
        Some((kind::DOCUMENT, root)) => root,
        Some(_) => {
            return Err(IworkError::WrongType(
                "a document of another app of iWork".into(),
            ));
        }
        None => return Err(IworkError::Missing("the document object")),
    };
    let mut document = PagesDocument {
        stylesheet: stylesheet(archive),
        ..PagesDocument::default()
    };
    // The paper and its margins (fields 30 to 37), and whether it is
    // turned (42).
    let page = &mut document.page;
    let set = |field: &mut f64, number: u32| {
        if let Some(value) = root.float(number).filter(|v| *v >= 0.0) {
            *field = f64::from(value);
        }
    };
    set(&mut page.width, 30);
    set(&mut page.height, 31);
    set(&mut page.left, 32);
    set(&mut page.right, 33);
    set(&mut page.top, 34);
    set(&mut page.bottom, 35);
    set(&mut page.header, 36);
    set(&mut page.footer, 37);
    // The size as saved, turned only when the document says it is turned
    // the other way.
    if let Some(orientation) = root.uint(42)
        && (orientation == 1) == (page.width < page.height)
    {
        std::mem::swap(&mut page.width, &mut page.height);
    }
    let mut reader = Reader {
        archive,
        notes: Vec::new(),
        depth: 0,
        in_object: 0,
        budget: objects::MAX_OBJECTS,
        cells: 0,
        cell_text: tables::MAX_CELL_TEXT,
        tables: std::collections::HashMap::new(),
        lists: std::collections::HashMap::new(),
        skipped: Vec::new(),
        listed: Vec::new(),
        sections: Vec::new(),
        headers: Vec::new(),
        footers: Vec::new(),
        files: objects::data_files(archive, exists),
        attachments: Vec::new(),
    };
    if let Some(body) = root.reference(4) {
        document.body = reader.text(body);
    }
    // The objects placed on the pages.
    if let Some(group) = root
        .reference(3)
        .and_then(|id| archive.get_of(id, kind::PAGE_GROUP))
    {
        document.drawables = reader.placed(group);
    }
    document.has_body = true;
    // Vertical Text of the Document tab (39), seen on the Mac (B-097).
    document.vertical = root.uint(39) == Some(1);
    for _ in 0..archive.damaged {
        reader.skip("archive");
    }
    document.notes = reader.notes;
    document.attachments = reader.attachments;
    document.stylesheet.styles.extend(reader.listed);
    document.stylesheet.styles.extend(reader.sections);
    document.has_headers = !reader.headers.is_empty();
    document.has_footers = !reader.footers.is_empty();
    document.headers = reader.headers;
    document.footers = reader.footers;
    document.skipped = reader.skipped;
    document.file_names = objects::file_names(archive, &reader.files);
    Ok(document)
}

impl Reader<'_> {
    /// The section of a page master (type 10011), made the first time:
    /// whether it keeps the headers and footers of the section before
    /// (field 17), and its headers and footers (objects of type 10143 in
    /// fields 23 to 25, each with the texts of its headers in field 1 and
    /// of its footers in field 2), as the import filter of LibreOffice
    /// reads them: those of first pages, of left pages and of all pages.
    /// The identifier of its style, or none when it is no page master.
    ///
    /// Each section that starts at a page master has a style of its own,
    /// even when another section has the same page master, so that each
    /// has its headers and footers.
    pub(super) fn section(&mut self, id: u64) -> Option<String> {
        let master = self.archive.get_of(id, kind::PAGE_MASTER)?;
        let uses = self
            .sections
            .iter()
            .filter(|s| {
                s.ident.as_deref().is_some_and(|i| {
                    i == style_ident(id) || i.starts_with(&format!("{}.", style_ident(id)))
                })
            })
            .count();
        let ident = match uses {
            0 => style_ident(id),
            n => format!("{}.{n}", style_ident(id)),
        };
        // Without the field, a section keeps the headers and footers of
        // the one before, as a new section of Pages does.
        let previous = master.bool(17).unwrap_or(true);
        let mut properties = vec![(
            "inheritPreviousHF".to_owned(),
            Value::Number(f64::from(u8::from(previous))),
        )];
        let mut first = false;
        let mut left = false;
        for (number, pages) in [(23, "first"), (24, "even"), (25, "odd")] {
            let Some(parts) = master
                .reference(number)
                .and_then(|hf| self.archive.get_of(hf, kind::HEADERS_AND_FOOTERS))
            else {
                continue;
            };
            // Headers of their own for first or left pages, even empty
            // ones, as a title page without a header.
            first |= pages == "first";
            left |= pages == "even";
            for (field, kind) in [(1, "header"), (2, "footer")] {
                let texts: Vec<u64> = parts.messages(field).filter_map(|t| t.uint(1)).collect();
                let paragraphs: Vec<Paragraph> =
                    texts.into_iter().flat_map(|t| self.text(t)).collect();
                if paragraphs.iter().all(|p| p.runs.is_empty()) {
                    continue;
                }
                let name = format!("{ident}-{pages}-page-{kind}");
                match kind {
                    "header" => self.headers.push((name, paragraphs)),
                    _ => self.footers.push((name, paragraphs)),
                }
            }
        }
        // Pages 15.4 keeps the three sets of headers in every master and
        // says in fields of their own whether the first page shows none
        // (28: Hide on First Page of Section) and whether left and right
        // pages differ (19), each 1 with its option on, as documents with
        // one option at a time show; a file without them is different
        // where it has headers of their own (B-097).
        if master.uint(19).is_some() || master.uint(28).is_some() {
            first = false;
            left = master.uint(19) == Some(1);
            properties.push((
                "pageMasterHideFirst".to_owned(),
                Value::Number(f64::from(u8::from(master.uint(28) == Some(1)))),
            ));
        }
        for (name, set) in [
            ("pageMasterFirstPageDifferent", first),
            ("pageMasterLeftRightPagesDifferent", left),
        ] {
            properties.push((name.to_owned(), Value::Number(f64::from(u8::from(set)))));
        }
        self.sections.push(Style {
            family: Family::Section,
            id: Some(ident.clone()),
            ident: Some(ident.clone()),
            name: None,
            parent: None,
            properties: Properties(properties),
        });
        Some(ident)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::iwa::archive::write_archive;
    use crate::iwa::proto::Writer;
    use crate::sf::{Color, LineSpacingMode};
    use crate::text::Field;

    fn entry(at: u64, id: u64) -> Writer {
        Writer::new().uint(1, at).reference(2, id)
    }

    fn table(entries: &[Writer]) -> Writer {
        entries.iter().fold(Writer::new(), |t, e| t.message(1, e))
    }

    #[test]
    fn reads_the_text_its_styles_and_notes() {
        let red = Writer::new()
            .float(3, 1.0)
            .float(4, 0.0)
            .float(5, 0.0)
            .float(6, 1.0);
        let body_style = Writer::new()
            .message(1, &Writer::new().string(2, "Body"))
            .message(11, &Writer::new().float(3, 11.0).string(5, "Helvetica"))
            .message(
                12,
                &Writer::new()
                    .uint(1, 3)
                    .float(21, 6.0)
                    .message(13, &Writer::new().uint(1, 2).float(2, 18.0)),
            );
        let heading = Writer::new()
            .message(1, &Writer::new().string(2, "Heading").reference(3, 20))
            .message(11, &Writer::new().bool(1, true));
        let emphasis = Writer::new().message(11, &Writer::new().bool(2, true).message(7, &red));
        // "Title\nA café, bold 😀 and a note.\x0e" with the note at its end.
        let text = "Title\nA café 😀 link\u{fffc} next\u{2028}line";
        let note_at = text.encode_utf16().position(|u| u == 0xfffc).unwrap() as u64;
        let link_at = note_at - 4;
        let body = Writer::new()
            .string(3, text)
            .message(5, &table(&[entry(0, 21), entry(6, 20)]))
            .message(8, &table(&[entry(8, 22), Writer::new().uint(1, 12)]))
            .message(
                11,
                &table(&[entry(link_at, 30), Writer::new().uint(1, note_at)]),
            )
            .message(16, &table(&[entry(note_at, 40)]));
        let note_text = Writer::new()
            .string(3, "\u{fffc}The note.")
            .message(9, &table(&[entry(0, 42)]));
        let document = Writer::new()
            .reference(4, 10)
            .float(30, 595.0)
            .float(31, 842.0)
            .float(32, 50.0);
        let bytes = write_archive(&[
            (1, kind::DOCUMENT, document),
            (10, kind::TEXT, body),
            (20, kind::PARAGRAPH_STYLE, body_style),
            (21, kind::PARAGRAPH_STYLE, heading),
            (22, kind::CHARACTER_STYLE, emphasis),
            (
                30,
                kind::LINK,
                Writer::new().string(2, "https://example.org"),
            ),
            (40, kind::NOTE, Writer::new().reference(2, 41)),
            (41, kind::TEXT, note_text),
            (42, kind::NOTE_START, Writer::new()),
        ]);
        let mut archive = Archive::new();
        archive.add(&bytes).unwrap();
        let document = read(&archive).unwrap();
        assert_eq!(document.page.width, 595.0);
        assert_eq!(document.page.height, 842.0);
        assert_eq!(document.page.left, 50.0);
        assert_eq!(document.page.top, 72.0);
        let body = &document.body;
        assert_eq!(body.len(), 2);
        assert_eq!(body[0].style.as_deref(), Some("iwa-21"));
        assert_eq!(body[0].runs[0].text, "Title");
        assert_eq!(body[1].style.as_deref(), Some("iwa-20"));
        let runs: Vec<(&str, Option<&str>, Option<&str>)> = body[1]
            .runs
            .iter()
            .map(|r| (r.text.as_str(), r.style.as_deref(), r.link.as_deref()))
            .collect();
        assert_eq!(
            runs,
            [
                ("A ", None, None),
                ("café", Some("iwa-22"), None),
                (" 😀 ", None, None),
                ("link", None, Some("https://example.org")),
                ("\u{fffc}", None, None),
                (" next\u{2028}line", None, None),
            ]
        );
        assert_eq!(body[1].runs[4].field, Some(Field::Note { mark: None }));
        assert_eq!(document.notes.len(), 1);
        let note = &document.notes[0][0];
        assert_eq!(note.runs[0].field, Some(Field::NoteMark));
        assert_eq!(note.runs[1].text, "The note.");
        let sheet = &document.stylesheet;
        let body_style = sheet.find("iwa-20").unwrap();
        assert_eq!(body_style.name.as_deref(), Some("Body"));
        assert_eq!(body_style.properties.number("fontSize"), Some(11.0));
        assert_eq!(body_style.properties.string("fontName"), Some("Helvetica"));
        assert_eq!(body_style.properties.number("alignment"), Some(3.0));
        assert_eq!(body_style.properties.number("spaceBefore"), Some(6.0));
        assert!(matches!(
            body_style.properties.get("lineSpacing"),
            Some(Value::LineSpacing { mode: LineSpacingMode::Absolute, amount }) if *amount == 18.0
        ));
        let heading = sheet.find("iwa-21").unwrap();
        assert_eq!(heading.parent.as_deref(), Some("iwa-20"));
        assert_eq!(
            sheet.parent(heading).map(|s| s.name.as_deref()),
            Some(Some("Body"))
        );
        let emphasis = sheet.find("iwa-22").unwrap();
        assert_eq!(emphasis.family, Family::Character);
        assert!(matches!(
            emphasis.properties.get("fontColor"),
            Some(Value::Color(Color { r, .. })) if *r == 1.0
        ));
    }

    #[test]
    fn double_lines_and_the_size_of_the_paper_are_kept() {
        let style = Writer::new().message(11, &Writer::new().uint(11, 2).uint(12, 1));
        // Landscape, and no orientation saved.
        let bytes = write_archive(&[
            (
                1,
                kind::DOCUMENT,
                Writer::new().float(30, 842.0).float(31, 595.0),
            ),
            (20, kind::CHARACTER_STYLE, style),
        ]);
        let mut archive = Archive::new();
        archive.add(&bytes).unwrap();
        let document = read(&archive).unwrap();
        assert_eq!((document.page.width, document.page.height), (842.0, 595.0));
        let style = document.stylesheet.find("iwa-20").unwrap();
        assert_eq!(style.properties.number("underline"), Some(2.0));
        assert_eq!(style.properties.number("strikethru"), Some(1.0));
    }

    #[test]
    fn refuses_a_document_of_another_app() {
        let mut archive = Archive::new();
        archive
            .add(&write_archive(&[(1, 1, Writer::new())]))
            .unwrap();
        assert!(matches!(read(&archive), Err(IworkError::WrongType(_))));
        assert!(matches!(read(&Archive::new()), Err(IworkError::Missing(_))));
    }

    #[test]
    fn what_is_left_out_is_counted() {
        // An object in the line, a comment, and two objects on a page.
        let body = Writer::new()
            .string(3, "a\u{fffc}b")
            .message(9, &table(&[entry(1, 50)]))
            .message(23, &table(&[entry(0, 51), Writer::new().uint(1, 2)]));
        let page = Writer::new()
            .uint(1, 0)
            .message(4, &Writer::new().reference(1, 60))
            .message(4, &Writer::new().reference(1, 61));
        let bytes = write_archive(&[
            (
                1,
                kind::DOCUMENT,
                Writer::new().reference(4, 10).reference(3, 11),
            ),
            (10, kind::TEXT, body),
            (11, kind::PAGE_GROUP, Writer::new().message(1, &page)),
            (50, 2003, Writer::new()),
        ]);
        let mut archive = Archive::new();
        archive.add(&bytes).unwrap();
        let document = read(&archive).unwrap();
        assert_eq!(document.body[0].runs[0].text, "ab");
        let mut skipped = document.skipped.clone();
        skipped.sort();
        assert_eq!(
            skipped,
            [
                ("annotation".to_owned(), 1),
                ("attachment".to_owned(), 1),
                ("drawables".to_owned(), 2),
            ]
        );
    }

    #[test]
    fn a_note_in_a_note_is_not_followed() {
        // A note whose text refers to itself.
        let note_text = Writer::new()
            .string(3, "\u{fffc}")
            .message(16, &table(&[entry(0, 40)]));
        let bytes = write_archive(&[
            (1, kind::DOCUMENT, Writer::new().reference(4, 41)),
            (40, kind::NOTE, Writer::new().reference(2, 41)),
            (41, kind::TEXT, note_text),
        ]);
        let mut archive = Archive::new();
        archive.add(&bytes).unwrap();
        let document = read(&archive).unwrap();
        assert_eq!(document.notes.len(), 1);
        assert!(document.notes[0][0].runs.is_empty());
    }
}

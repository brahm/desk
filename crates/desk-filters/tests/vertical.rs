// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Vertical text (W071), kept in ODF, Word and EPUB.

use std::io::{Cursor, Read};

use desk_filters::{
    DocxExtras, EpubExtras, EpubOptions, read_docx, read_odt, write_docx, write_epub, write_odt,
};
use desk_model::{Document, Editor};

/// Keeps a written file for ci/validate-odf.sh, which validates it against
/// the ODF schemas, when `DESK_ODF_OUT` names a directory.
fn keep(name: &str, bytes: &[u8]) {
    if let Some(dir) = std::env::var_os("DESK_ODF_OUT") {
        std::fs::write(std::path::Path::new(&dir).join(name), bytes).unwrap();
    }
}

/// A document of vertical text: Japanese with a word and a number in it.
fn document() -> Document {
    let mut editor = Editor::new(Document::new_word_processing());
    let start = editor.document().start();
    editor
        .edit("Typing", |edit| {
            edit.insert_text(start, "縦書きの文章。Desk 2026 で「縦」に書く。")
                .map(|_| ())
        })
        .unwrap();
    editor
        .edit("Page Setup", |edit| {
            let setup = desk_model::PageSetup {
                vertical: true,
                ..*edit.document().page_setup()
            };
            edit.set_page_setup(setup)
        })
        .unwrap();
    editor.document().clone()
}

fn part(bytes: &[u8], name: &str) -> String {
    let mut zip = zip::ZipArchive::new(Cursor::new(bytes)).unwrap();
    let mut out = String::new();
    zip.by_name(name).unwrap().read_to_string(&mut out).unwrap();
    out
}

#[test]
fn w071_vertical_text_survives_odt() {
    let original = document();
    let bytes = write_odt(&original).unwrap();
    keep("w071-vertical.odt", &bytes);
    let styles = part(&bytes, "styles.xml");
    assert!(styles.contains("style:writing-mode=\"tb-rl\""), "{styles}");
    let read = read_odt(&bytes).unwrap();
    assert!(read.page_setup().vertical);
    assert_eq!(read.page_setup().width, original.page_setup().width);
    // Text across stays across.
    let across = write_odt(&Document::new_word_processing()).unwrap();
    assert!(!part(&across, "styles.xml").contains("writing-mode"));
    assert!(!read_odt(&across).unwrap().page_setup().vertical);
}

#[test]
fn w071_vertical_text_survives_word() {
    let bytes = write_docx(&document(), &DocxExtras::default()).unwrap();
    let body = part(&bytes, "word/document.xml");
    assert!(
        body.contains("<w:textDirection w:val=\"tbRl\"/></w:sectPr>"),
        "{body}"
    );
    assert!(read_docx(&bytes).unwrap().page_setup().vertical);
}

#[test]
fn w071_a_book_of_vertical_text_runs_from_the_right() {
    let bytes = write_epub(&document(), &EpubOptions::default(), &EpubExtras::default()).unwrap();
    let mut zip = zip::ZipArchive::new(Cursor::new(&bytes)).unwrap();
    let mut css = String::new();
    let mut opf = String::new();
    for i in 0..zip.len() {
        let mut file = zip.by_index(i).unwrap();
        let mut text = String::new();
        let name = file.name().unwrap().into_owned();
        if name.ends_with(".css") {
            file.read_to_string(&mut text).unwrap();
            css.push_str(&text);
        } else if name.ends_with(".opf") {
            file.read_to_string(&mut text).unwrap();
            opf.push_str(&text);
        }
    }
    assert!(css.contains("writing-mode: vertical-rl"), "{css}");
    assert!(opf.contains("page-progression-direction=\"rtl\""), "{opf}");
}

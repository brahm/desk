// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The description of a picture, for those who cannot see it (W163), kept
//! in ODF, Word and EPUB.

use std::io::{Cursor, Read};
use std::sync::Arc;

use desk_filters::{
    DocxExtras, EpubExtras, EpubOptions, read_docx, read_odt, write_docx, write_epub, write_odt,
};
use desk_model::{Document, Editor, Frame, Object, ObjectKind, Picture};

const SAID: &str = "A red kite over the bay & the hills";

/// A PNG of one pixel.
fn pixel_png() -> Vec<u8> {
    let mut bytes = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut bytes, 1, 1);
        encoder.set_color(png::ColorType::Rgba);
        let mut writer = encoder.write_header().unwrap();
        writer.write_image_data(&[200, 20, 30, 255]).unwrap();
    }
    bytes
}

/// A document with a picture on its page, described or not.
fn with_picture(description: Option<&str>) -> Document {
    let mut editor = Editor::new(Document::new_word_processing());
    editor
        .edit("Insert", |edit| {
            let mut object = Object::new(
                edit.new_id(),
                ObjectKind::Image(Picture::from_png(pixel_png()).unwrap()),
                Frame::from_pt(72.0, 72.0, 120.0, 80.0),
            );
            object.picture.description = description.map(Arc::from);
            edit.add_object(object)
        })
        .unwrap();
    editor.document().clone()
}

/// Keeps a written file for ci/validate-odf.sh when `DESK_ODF_OUT` names a
/// directory.
fn keep(name: &str, bytes: &[u8]) {
    if let Some(dir) = std::env::var_os("DESK_ODF_OUT") {
        std::fs::write(std::path::Path::new(&dir).join(name), bytes).unwrap();
    }
}

fn document() -> Document {
    with_picture(Some(SAID))
}

fn described(document: &Document) -> Option<Arc<str>> {
    document
        .objects()
        .iter()
        .find(|o| matches!(o.kind, ObjectKind::Image(_)))
        .and_then(|o| o.picture.description.clone())
}

#[test]
fn w163_a_picture_keeps_its_description_in_odt() {
    let bytes = write_odt(&document()).unwrap();
    keep("w163-described.odt", &bytes);
    let read = read_odt(&bytes).unwrap();
    assert_eq!(described(&read).as_deref(), Some(SAID));
    // A picture with none has none.
    let read = read_odt(&write_odt(&with_picture(None)).unwrap()).unwrap();
    assert_eq!(described(&read), None);
}

#[test]
fn w163_a_picture_keeps_its_description_in_word() {
    // A caller that draws pictures again, as the app does for those it
    // changes.
    let drawn = |_| Some(b"drawn again".to_vec());
    let extras = DocxExtras {
        picture: &drawn,
        ..DocxExtras::default()
    };
    let bytes = write_docx(&document(), &extras).unwrap();
    let read = read_docx(&bytes).unwrap();
    assert_eq!(described(&read).as_deref(), Some(SAID));
    // The description changes nothing of the picture: Word gets the
    // file as it is, not one drawn again.
    let mut zip = zip::ZipArchive::new(Cursor::new(&bytes)).unwrap();
    let kept = (0..zip.len()).any(|i| {
        let mut file = zip.by_index(i).unwrap();
        let mut data = Vec::new();
        file.read_to_end(&mut data).unwrap();
        data == pixel_png()
    });
    assert!(kept);
}

#[test]
fn w163_a_picture_in_a_book_is_described_by_its_alt_text() {
    let bytes = write_epub(&document(), &EpubOptions::default(), &EpubExtras::default()).unwrap();
    let mut zip = zip::ZipArchive::new(Cursor::new(&bytes)).unwrap();
    let mut pages = String::new();
    for i in 0..zip.len() {
        let mut file = zip.by_index(i).unwrap();
        if file.name().unwrap().ends_with(".xhtml") {
            file.read_to_string(&mut pages).unwrap();
        }
    }
    assert!(
        pages.contains("alt=\"A red kite over the bay &amp; the hills\""),
        "{pages}"
    );
}

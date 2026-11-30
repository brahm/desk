// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The phonetic guide and the emphasis marks (W071), kept in ODF and in
//! Word.

use std::io::{Cursor, Read};
use std::sync::Arc;

use desk_filters::{DocxExtras, read_docx, read_odt, write_docx, write_odt};
use desk_model::{CharAttrs, Document, Editor, Emphasis, EmphasisMark, Position};

/// "漢字 and text": a reading over the kanji, dots over "text".
fn document() -> Document {
    let mut editor = Editor::new(Document::new_word_processing());
    let start = editor.document().start();
    editor
        .edit("Typing", |edit| {
            edit.insert_text(start, "漢字 and text").map(|_| ())
        })
        .unwrap();
    let paragraph = start.paragraph;
    let at = |offset| Position::new(paragraph, offset);
    let kanji = "漢字".len();
    let text = "漢字 and ".len();
    editor
        .edit("Annotations", |edit| {
            edit.set_ruby(at(0), at(kanji), Some(Arc::from("かんじ")))?;
            edit.set_character_attrs(
                at(text),
                at(text + 4),
                &CharAttrs {
                    emphasis: Some(Emphasis {
                        mark: EmphasisMark::Dot,
                        below: false,
                    }),
                    ..CharAttrs::default()
                },
            )
        })
        .unwrap();
    editor.document().clone()
}

/// The reading and the mark of each run of the first paragraph, by its
/// text.
fn annotations(document: &Document) -> Vec<(String, Option<String>, Emphasis)> {
    let paragraph = document.body().get(0).unwrap();
    let styles = document.styles();
    paragraph
        .runs()
        .map(|run| {
            let format = styles.resolve_character(paragraph.style(), run.style, &run.attrs);
            (
                run.text().to_owned(),
                format.ruby.map(|r| r.to_string()),
                format.emphasis,
            )
        })
        .filter(|(text, ..)| !text.trim().is_empty())
        .collect()
}

fn check(document: &Document) {
    let runs = annotations(document);
    let kanji = runs.iter().find(|r| r.0.contains('漢')).unwrap();
    assert!(kanji.0.starts_with("漢字"), "{runs:?}");
    assert_eq!(kanji.1.as_deref(), Some("かんじ"), "{runs:?}");
    let text = runs.iter().find(|r| r.0.contains("text")).unwrap();
    assert_eq!(text.0.trim(), "text", "{runs:?}");
    assert_eq!(text.2.mark, EmphasisMark::Dot, "{runs:?}");
    assert!(
        runs.iter().filter(|r| r.1.is_some()).all(|r| r.0 == "漢字"),
        "{runs:?}"
    );
}

fn part(bytes: &[u8], name: &str) -> String {
    let mut zip = zip::ZipArchive::new(Cursor::new(bytes)).unwrap();
    let mut out = String::new();
    zip.by_name(name).unwrap().read_to_string(&mut out).unwrap();
    out
}

#[test]
fn w071_readings_and_marks_survive_odt() {
    let bytes = write_odt(&document()).unwrap();
    let content = part(&bytes, "content.xml");
    assert!(
        content.contains("<text:ruby><text:ruby-base>漢字</text:ruby-base><text:ruby-text>かんじ</text:ruby-text></text:ruby>"),
        "{content}"
    );
    assert!(
        content.contains("style:text-emphasize=\"dot above\""),
        "{content}"
    );
    check(&read_odt(&bytes).unwrap());
}

#[test]
fn w071_readings_and_marks_survive_word() {
    let bytes = write_docx(&document(), &DocxExtras::default()).unwrap();
    let body = part(&bytes, "word/document.xml");
    assert!(body.contains("<w:ruby>"), "{body}");
    assert!(body.contains("<w:em w:val=\"dot\"/>"), "{body}");
    check(&read_docx(&bytes).unwrap());
}

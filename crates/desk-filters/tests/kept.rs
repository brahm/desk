// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! What a document of each of the three apps keeps in its file besides its
//! content: its password, its lock, its information and its language
//! (part 11 of phase C1).

use desk_filters::files::{self, Format};
use desk_model::{Document, Editor, Language, Metadata};

#[test]
fn the_three_kinds_keep_the_information_the_language_and_the_lock() {
    for (format, document) in [
        (Format::Odt, Document::new_word_processing()),
        (Format::Ods, Document::new_spreadsheet("Sheet", "Table")),
        (Format::Odp, Document::new_presentation()),
    ] {
        let mut editor = Editor::new(document);
        let metadata = Metadata {
            title: "Trip".into(),
            author: "Ana".into(),
            comments: "Draft".into(),
            keywords: vec!["sea".into(), "summer".into()],
        };
        editor
            .edit("Information", |edit| {
                edit.set_metadata(metadata.clone())?;
                edit.set_document_language(Language::new("pt-BR"))
            })
            .unwrap();
        editor.set_locked(true);
        let bytes = files::write(editor.document(), format, None, None).unwrap();
        let path =
            std::env::temp_dir().join(format!("desk-kept-{}.{format:?}", std::process::id()));
        std::fs::write(&path, bytes).unwrap();
        let read = files::read(&path, format, None, ("Sheet", "Table"));
        std::fs::remove_file(&path).unwrap();
        let document = read.unwrap().document;
        assert_eq!(document.metadata(), &metadata, "{format:?}");
        assert_eq!(document.language(), Language::new("pt-BR"), "{format:?}");
        assert!(document.is_locked(), "{format:?}");
    }
}

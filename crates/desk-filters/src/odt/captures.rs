// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The pages captured to insert again, each a document of its own inside the
//! package (EST-20).

use std::collections::HashMap;

use desk_model::{Document, NodeId, Op, StyleId};
use desk_odf as odf;

use super::export::export;
use super::import;
use crate::FilterError;

/// The pages captured in a document to insert again (EST-20), each read
/// from a text document of its own in the package, whose title is their
/// name. Their styles are those of the document by name, or come along
/// when the document has none of that name. One that cannot be read is
/// left out.
pub(super) fn import_captures(
    source: &odf::TextDocument,
    document: Document,
) -> Result<Document, FilterError> {
    if source.captures.is_empty() {
        return Ok(document);
    }
    let mut read = Vec::new();
    let mut left = odf::most_files(source.captures.iter().map(Vec::len).sum());
    for bytes in &source.captures {
        let Ok(mut nested) = odf::read_odt_within(bytes, &mut left) else {
            continue;
        };
        // Pages captured in captured pages are not read.
        nested.captures.clear();
        let apart = crate::picture::ReadOnce::apart();
        let captured = import(&nested);
        drop(apart);
        if let Ok(captured) = captured {
            read.push(captured);
        }
    }
    let mut editor = desk_model::Editor::new(document);
    for captured in &read {
        let name = captured.metadata().title.clone();
        // The first section holds no captured page: it keeps those after
        // it as they were, with headers and footers of their own.
        let count = captured.section_ranges().len();
        let pages = captured
            .copy_sections_with_pages(&(1..count).collect::<Vec<_>>(), &one_page_each(captured));
        if name.is_empty()
            || pages.is_empty()
            || editor
                .document()
                .captured_pages()
                .iter()
                .any(|c| *c.name == *name)
        {
            continue;
        }
        // Each on its own: one whose styles cannot come along is left out.
        let _ = editor.edit("Capture Pages", |edit| {
            // The styles of the document of the same names, and those it
            // has not.
            let mut map: HashMap<StyleId, StyleId> = HashMap::new();
            let mut missing = Vec::new();
            for style in captured.styles().iter() {
                match edit
                    .document()
                    .styles()
                    .by_name(style.family(), style.name())
                {
                    Some(own) => {
                        map.insert(style.id(), own.id());
                    }
                    None => missing.push(style.id()),
                }
            }
            let added = edit.import_styles(captured, &missing, false)?;
            map.extend(missing.into_iter().zip(added));
            let pages = pages.restyled(&|id| map.get(&id).copied().unwrap_or(id));
            let mut captures = edit.document().captured_pages().clone();
            captures.push_back(desk_model::CapturedPages {
                name: name.as_str().into(),
                pages,
            });
            edit.apply(Op::SetCapturedPages { captures })
        });
    }
    Ok(editor.into_document())
}

/// The section of each page of pages captured, which are not laid out here:
/// the empty first one has a page, and so do the others, but the last, which
/// has all from its first page on.
// shortcut: of several sections captured at once, only the last keeps the objects of its second page, until Capture Pages takes more than the section of the cursor
fn one_page_each(document: &Document) -> Vec<usize> {
    (0..document.section_ranges().len()).collect()
}

/// The pages captured in a document (EST-20), each as the bytes of a text
/// document of its own: the document with only those pages, titled with
/// their name. Those that cannot be written are left out.
pub(super) fn export_captures(document: &Document) -> Vec<Vec<u8>> {
    let mut out = Vec::new();
    for captured in document.captured_pages() {
        let mut editor = desk_model::Editor::new(document.clone());
        let made = editor.edit("Capture Pages", |edit| {
            edit.know_pages(one_page_each);
            edit.apply(Op::SetCapturedPages {
                captures: Default::default(),
            })?;
            // The pages captured bring their objects (B-256).
            let objects: Vec<NodeId> = edit.document().objects().iter().map(|o| o.id).collect();
            for object in objects {
                edit.apply(Op::RemoveObject { object })?;
            }
            // An empty first section, then the pages captured, which keep
            // their headers and footers as sections after the first.
            let count = edit.document().section_ranges().len();
            edit.paste_sections(count, &captured.pages)?;
            edit.delete_sections(&(1..count).collect::<Vec<_>>())?;
            let first = edit.document().section_ranges()[0].clone();
            let body = edit.document().body();
            if let (Some(start), Some(end)) = (body.get(first.start), body.get(first.end - 1)) {
                let (start, end) = (
                    desk_model::Position::new(start.id(), 0),
                    desk_model::Position::new(end.id(), end.len()),
                );
                edit.delete(start, end)?;
            }
            let mut metadata = edit.document().metadata().clone();
            metadata.title = captured.name.to_string();
            edit.set_metadata(metadata)
        });
        if made.is_ok()
            && let Ok(bytes) = odf::write_odt(&export(editor.document()))
        {
            out.push(bytes);
        }
    }
    out
}

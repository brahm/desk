// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The guides fixed on the pages (OBJ-28): those of a page, those its
//! template shows on it, and how they follow the pages.

use crate::document::{Document, FixedGuide};
use crate::error::ModelError;
use crate::transaction::Edit;

impl Document {
    /// The guides fixed on a page, counted from 0.
    pub fn guides_on(&self, page: u32) -> impl Iterator<Item = FixedGuide> {
        let guides = self.text_settings().guides.iter();
        guides.filter(move |g| g.is_on(page as usize)).copied()
    }

    /// The guides of one page, without those that every page shows: what a
    /// copy of the page takes with it.
    pub(crate) fn guides_of(&self, page: u32) -> impl Iterator<Item = FixedGuide> {
        self.guides_on(page).filter(|g| g.page.is_some())
    }

    /// The guides that the template of each page shows on it, by page.
    pub fn template_guides(&self) -> Vec<FixedGuide> {
        (0..)
            .zip(self.page_templates().pages.iter())
            .filter_map(|(page, name)| Some((page, self.page_templates().get(name.as_deref()?)?)))
            .flat_map(|(page, template)| on_page(&template.guides, page))
            .collect()
    }
}

/// Guides on a page, wherever they were.
pub(crate) fn on_page(guides: &[FixedGuide], page: u32) -> impl Iterator<Item = FixedGuide> {
    guides.iter().map(move |g| FixedGuide {
        page: Some(page),
        ..*g
    })
}

impl Edit {
    /// Sets the guides fixed on the pages, in order and each once.
    pub fn set_guides(&mut self, mut guides: Vec<FixedGuide>) -> Result<(), ModelError> {
        guides.sort();
        guides.dedup();
        if self.document().text_settings().guides == guides {
            return Ok(());
        }
        let mut settings = self.document().text_settings().clone();
        settings.guides = guides;
        self.set_text_settings(settings)
    }

    /// Takes the guides off a page: Clear All Guides. Those of its
    /// template stay, and a guide of every page leaves them all.
    pub fn clear_guides(&mut self, page: u32) -> Result<(), ModelError> {
        let mut guides = self.document().text_settings().guides.clone();
        guides.retain(|g| !g.is_on(page as usize));
        self.set_guides(guides)
    }

    /// Adds copies of guides to those of a page: Paste Guides.
    pub fn paste_guides(&mut self, page: u32, copied: &[FixedGuide]) -> Result<(), ModelError> {
        let mut guides = self.document().text_settings().guides.clone();
        guides.extend(on_page(copied, page));
        self.set_guides(guides)
    }

    /// Takes the guides along after the pages changed: `to` gives the new
    /// number of each page, or `None` for a page taken out, whose guides
    /// go with it.
    pub(crate) fn renumber_guides(
        &mut self,
        to: impl Fn(u32) -> Option<u32>,
    ) -> Result<(), ModelError> {
        let guides = self.document().text_settings().guides.iter();
        let guides = guides
            .filter_map(|g| match g.page {
                Some(page) => to(page).map(|page| FixedGuide {
                    page: Some(page),
                    ..*g
                }),
                None => Some(*g),
            })
            .collect();
        self.set_guides(guides)
    }
}

#[cfg(test)]
mod tests {
    use crate::{Document, Editor, FixedGuide, Length};

    /// A guide on every page, as an older file has.
    const EVERYWHERE: FixedGuide = FixedGuide {
        page: None,
        vertical: true,
        at: Length::from_points(5),
    };

    fn guide(page: u32, at: f64) -> FixedGuide {
        FixedGuide {
            page: Some(page),
            vertical: true,
            at: Length::from_pt(at),
        }
    }

    /// A page layout document of three pages, the first and the last with
    /// a guide.
    fn guided() -> Editor {
        let mut editor = Editor::new(Document::new_page_layout());
        editor
            .edit("Pages", |e| {
                e.add_layout_page(0)?;
                e.add_layout_page(1)?;
                e.set_guides(vec![guide(2, 30.0), guide(0, 10.0)])
            })
            .unwrap();
        editor
    }

    fn guides(editor: &Editor) -> &[FixedGuide] {
        &editor.document().text_settings().guides
    }

    /// OBJ-28 and W124: a guide belongs to its page, and follows it when
    /// pages are added, moved, copied and taken out.
    #[test]
    fn obj_28_w124_guides_follow_their_pages() {
        let mut editor = guided();
        editor.edit("Add", |e| e.add_layout_page(0)).unwrap();
        assert_eq!(guides(&editor), [guide(0, 10.0), guide(3, 30.0)]);
        editor
            .edit("Move", |e| e.move_layout_pages(&[3], 0).map(|_| ()))
            .unwrap();
        assert_eq!(guides(&editor), [guide(0, 30.0), guide(1, 10.0)]);
        let clip = editor.document().copy_layout_pages(&[0]);
        editor
            .edit("Paste", |e| e.paste_layout_pages(1, &clip).map(|_| ()))
            .unwrap();
        assert_eq!(
            guides(&editor),
            [guide(0, 30.0), guide(1, 30.0), guide(2, 10.0)]
        );
        editor.edit("Delete", |e| e.delete_layout_page(0)).unwrap();
        assert_eq!(guides(&editor), [guide(0, 30.0), guide(1, 10.0)]);
        editor.undo().unwrap();
        assert_eq!(guides(&editor).len(), 3);
        // One that every page shows is on the copy already.
        editor
            .edit("Guide", |e| e.set_guides(vec![EVERYWHERE]))
            .unwrap();
        let clip = editor.document().copy_layout_pages(&[0]);
        editor
            .edit("Paste", |e| e.paste_layout_pages(1, &clip).map(|_| ()))
            .unwrap();
        assert_eq!(guides(&editor), [EVERYWHERE]);
    }

    /// T171: a guide of a sheet follows it when sheets are added, moved,
    /// duplicated and deleted.
    #[test]
    fn t171_guides_follow_their_sheets() {
        let mut editor = Editor::new(Document::new_spreadsheet("Sheet", "Table"));
        let sheet = |editor: &Editor, i: usize| editor.document().sheets().unwrap()[i].id;
        let first = sheet(&editor, 0);
        editor
            .edit("Add", |e| {
                e.add_sheet(None, "Sheet", "Table")?;
                e.set_guides(vec![guide(0, 10.0), guide(1, 20.0)])
            })
            .unwrap();
        editor
            .edit("Add", |e| e.add_sheet(Some(first), "Sheet", "Table"))
            .unwrap();
        assert_eq!(guides(&editor), [guide(0, 10.0), guide(2, 20.0)]);
        editor.edit("Move", |e| e.move_sheet(first, 2)).unwrap();
        assert_eq!(guides(&editor), [guide(1, 20.0), guide(2, 10.0)]);
        editor.edit("Move", |e| e.move_sheet(first, 0)).unwrap();
        assert_eq!(guides(&editor), [guide(0, 10.0), guide(2, 20.0)]);
        editor
            .edit("Duplicate", |e| e.duplicate_sheet(first, "copy"))
            .unwrap();
        assert_eq!(
            guides(&editor),
            [guide(0, 10.0), guide(1, 10.0), guide(3, 20.0)]
        );
        editor.edit("Delete", |e| e.delete_sheet(first)).unwrap();
        assert_eq!(guides(&editor), [guide(0, 10.0), guide(2, 20.0)]);
        editor.undo().unwrap();
        assert_eq!(guides(&editor).len(), 3);
        editor
            .edit("Guide", |e| e.set_guides(vec![EVERYWHERE]))
            .unwrap();
        editor
            .edit("Duplicate", |e| e.duplicate_sheet(first, "copy"))
            .unwrap();
        assert_eq!(guides(&editor), [EVERYWHERE]);
    }

    /// W124: Clear All Guides takes those of one page, and Paste Guides
    /// adds copies to those there.
    #[test]
    fn w124_guides_are_cleared_and_pasted_by_page() {
        let mut editor = guided();
        let copied: Vec<_> = editor.document().guides_on(0).collect();
        editor
            .edit("Paste Guides", |e| e.paste_guides(2, &copied))
            .unwrap();
        assert_eq!(
            guides(&editor),
            [guide(0, 10.0), guide(2, 10.0), guide(2, 30.0)]
        );
        editor.edit("Clear", |e| e.clear_guides(2)).unwrap();
        assert_eq!(guides(&editor), [guide(0, 10.0)]);
    }
}

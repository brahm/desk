// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Whole sections and pages, as the page thumbnails and Edit ▸ Delete
//! Page change them (EST-17, TXT-02). Each page of a page layout document
//! is a section of its own (EST-16).

use std::cell::RefCell;

use desk_layout::DocumentLayout;
use desk_model::{Document, LayoutPagesClip, ModelError, SectionsClip};

use super::{Spot, TextEditor};

/// What was last cut or copied in the thumbnails: sections of a word
/// processing document, or pages of a page layout one.
#[derive(Clone, Debug)]
enum Clip {
    Sections(SectionsClip),
    Pages(LayoutPagesClip),
}

thread_local! {
    /// The sections last cut or copied in the thumbnails.
    static CLIP: RefCell<Option<Clip>> = const { RefCell::new(None) };
}

/// Pages of a page layout document by index, as the model counts them.
fn page_indices(indices: &[usize]) -> Vec<u32> {
    indices
        .iter()
        .filter_map(|&i| u32::try_from(i).ok())
        .collect()
}

/// The section of each page of a layout of a document, by its index.
fn sections_of(document: &Document, layout: &DocumentLayout) -> Vec<usize> {
    let ranges = document.section_ranges();
    let mut last = 0;
    let section = |page: &desk_layout::Page| {
        if let Some(line) = page.lines.first() {
            let of = |r: &std::ops::Range<usize>| r.contains(&line.paragraph);
            last = ranges.iter().position(of).unwrap_or(last);
        }
        last
    };
    layout.pages.iter().map(section).collect()
}

/// The section of each page of a document, laid out as pages.
fn section_pages(document: &Document) -> Vec<usize> {
    sections_of(document, &crate::lay_out(document))
}

/// A copy of sections of the text with all on their pages.
fn copied(document: &Document, indices: &[usize]) -> SectionsClip {
    // The layout is spared when nothing stays on its page.
    let pages = document
        .has_objects_on_pages()
        .then(|| section_pages(document));
    document.copy_sections_with_pages(indices, &pages.unwrap_or_default())
}

/// Whether sections were cut or copied, to paste.
pub fn has_sections_clip() -> bool {
    CLIP.with(|c| c.borrow().is_some())
}

impl TextEditor {
    /// Whether the pages face each other, a left and a right page (EST-11).
    pub fn facing_pages(&self) -> bool {
        Self::main_document(&self.state.borrow())
            .page_setup()
            .facing_pages
    }

    /// The section of each page, by its index among the sections.
    pub fn page_sections(&self) -> Vec<usize> {
        if self.is_page_layout() {
            let pages = Self::main_layout(&self.state.borrow()).pages.len();
            return (0..pages).collect();
        }
        let state = self.state.borrow();
        sections_of(Self::main_document(&state), Self::main_layout(&state))
    }

    /// The page the cursor is on, in the body.
    pub fn cursor_page(&self) -> Option<usize> {
        if self.is_page_layout() {
            // No cursor in the body of a page layout document: the page
            // of the object selected, or of the page in sight (INT-03).
            let selected = self.selected_objects();
            let state = self.state.borrow();
            let anchored = selected.first().and_then(|&id| {
                let document = state.editor.document();
                match document.objects().get(id)?.anchor {
                    desk_model::Anchor::Page(p) => usize::try_from(p).ok(),
                    desk_model::Anchor::Sheet(sheet) => document.sheet_index(sheet).ok(),
                    _ => None,
                }
            });
            return anchored.or_else(|| self.view.current_page()).or(Some(0));
        }
        let state = self.state.borrow();
        let spot = match &state.story {
            Some(mode) => mode.body.focus,
            None => state.selection.focus,
        };
        crate::text_nav::caret(Self::main_layout(&state), spot).map(|c| c.page)
    }

    /// Changes whole sections as one action, and puts the cursor at the
    /// start of section `then` as the change leaves them.
    fn section_edit(
        &self,
        name: &str,
        change: impl FnOnce(&mut desk_model::Edit) -> Result<usize, ModelError>,
    ) {
        self.leave_story(None);
        let before = self.selection();
        let result = self.state.borrow_mut().editor.edit(name, |edit| {
            edit.know_pages(section_pages);
            let then = change(edit)?;
            let ranges = edit.document().section_ranges();
            let paragraph = ranges.get(then).or(ranges.last()).map_or(0, |r| r.start);
            Ok(Some(Spot::new(paragraph, 0)))
        });
        self.finish_edit(before, result);
    }

    /// Copies sections, by index, to paste them.
    pub fn copy_sections(&self, indices: &[usize]) {
        let clip = {
            let state = self.state.borrow();
            let document = Self::main_document(&state);
            if document.page_setup().is_page_layout() {
                Clip::Pages(document.copy_layout_pages(&page_indices(indices)))
            } else {
                Clip::Sections(copied(document, indices))
            }
        };
        CLIP.with(|c| *c.borrow_mut() = Some(clip));
    }

    /// Cuts sections.
    pub fn cut_sections(&self, indices: &[usize]) {
        self.copy_sections(indices);
        self.delete_sections(indices);
    }

    /// Deletes sections.
    pub fn delete_sections(&self, indices: &[usize]) {
        if self.is_page_layout() {
            let pages = page_indices(indices);
            self.layout_page_edit("Delete Page", |edit| edit.delete_layout_pages(&pages));
            return;
        }
        let first = indices.iter().copied().min().unwrap_or(0);
        let name = if indices.len() == 1 {
            "Delete Section"
        } else {
            "Delete Sections"
        };
        self.section_edit(name, |edit| {
            edit.delete_sections(indices)?;
            Ok(first)
        });
    }

    /// Pastes the sections cut or copied before section `before`, or at
    /// the end when it is their count.
    pub fn paste_sections(&self, before: usize) {
        let clip = CLIP.with(|c| c.borrow().clone());
        match (clip, self.is_page_layout()) {
            (Some(Clip::Pages(clip)), true) => {
                let before = u32::try_from(before).unwrap_or(u32::MAX);
                let pasted = self.layout_page_edit("Paste Pages", |edit| {
                    edit.paste_layout_pages(before, &clip).map(drop)
                });
                if pasted {
                    self.view.turn_to(before as usize);
                }
            }
            (Some(Clip::Sections(clip)), false) => {
                self.section_edit("Paste Sections", |edit| {
                    Ok(edit.paste_sections(before, &clip)?.start)
                });
            }
            _ => {}
        }
    }

    /// Duplicates sections, after the last of them.
    pub fn duplicate_sections(&self, indices: &[usize]) {
        if self.is_page_layout() {
            let pages = page_indices(indices);
            let copied = self.layout_page_edit("Duplicate", |edit| {
                edit.duplicate_layout_pages(&pages).map(drop)
            });
            if let Some(&last) = pages.iter().max().filter(|_| copied) {
                self.view.turn_to(last as usize + 1);
            }
            return;
        }
        self.section_edit("Duplicate", |edit| {
            Ok(edit.duplicate_sections(indices)?.start)
        });
    }

    /// Moves sections before section `before`, or copies them there.
    pub fn move_sections(&self, indices: &[usize], before: usize, copy: bool) {
        if self.is_page_layout() {
            let pages = page_indices(indices);
            let before = u32::try_from(before).unwrap_or(u32::MAX);
            if copy {
                let clip = Self::main_document(&self.state.borrow()).copy_layout_pages(&pages);
                let copied = self.layout_page_edit("Copy Pages", |edit| {
                    edit.paste_layout_pages(before, &clip).map(drop)
                });
                if copied {
                    self.view.turn_to(before as usize);
                }
            } else {
                let moved = self.layout_page_edit("Move Pages", |edit| {
                    edit.move_layout_pages(&pages, before).map(drop)
                });
                if moved {
                    // Where the first of them is now.
                    let above = pages.iter().filter(|&&page| page < before).count();
                    self.view.turn_to((before as usize).saturating_sub(above));
                }
            }
            return;
        }
        if copy {
            let clip = copied(Self::main_document(&self.state.borrow()), indices);
            self.section_edit("Copy Sections", |edit| {
                Ok(edit.paste_sections(before, &clip)?.start)
            });
        } else {
            self.section_edit("Move Sections", |edit| {
                Ok(edit.move_sections(indices, before)?.start)
            });
        }
    }

    /// The text of the body on a page: from the start of its first line
    /// to the end of its last.
    pub fn page_text_range(&self, page: usize) -> Option<(Spot, Spot)> {
        let state = self.state.borrow();
        let layout = Self::main_layout(&state);
        let lines = &layout.pages.get(page)?.lines;
        let (first, last) = (lines.first()?, lines.last()?);
        Some((
            Spot::new(first.paragraph, first.line.range.start),
            Spot::new(last.paragraph, last.line.range.end),
        ))
    }

    /// The first and the last page of the section of a page, which Delete
    /// Page deletes in a word processing document; the page alone in a
    /// page layout one (TXT-02).
    pub fn deleted_pages(&self, page: usize) -> Option<(usize, usize)> {
        if self.is_page_layout() {
            return Some((page, page));
        }
        let sections = self.page_sections();
        let section = *sections.get(page)?;
        let first = sections.iter().position(|&s| s == section)?;
        let last = sections.iter().rposition(|&s| s == section)?;
        Some((first, last))
    }

    /// Deletes a page (Edit ▸ Delete Page, TXT-02). In a word processing
    /// document the whole section of the page goes, as the reference
    /// machine showed Pages 4.3 do: deleting page 2 of a section of 8
    /// pages deletes the 8, and the last section leaves an empty page.
    pub fn delete_page(&self, page: usize) {
        self.leave_story(None);
        if self.is_page_layout() {
            let page = u32::try_from(page).unwrap_or(u32::MAX);
            self.layout_page_edit("Delete Page", |edit| edit.delete_layout_page(page));
            return;
        }
        if let Some(&section) = self.page_sections().get(page) {
            self.delete_sections(&[section]);
        }
    }

    /// Whether the document is laid out page by page, with no body text
    /// (INT-03).
    pub fn is_page_layout(&self) -> bool {
        let state = self.state.borrow();
        let editor = state
            .story
            .as_ref()
            .map_or(&state.editor, |mode| &mode.main);
        editor.document().page_setup().is_page_layout()
    }

    /// Adds a page to a page layout document after the page in sight, or
    /// of the object selected, and shows it (INT-03).
    pub fn add_layout_page(&self) {
        self.leave_story(None);
        let page = self.cursor_page().unwrap_or(0);
        let after = u32::try_from(page).unwrap_or(u32::MAX);
        self.layout_page_edit("Insert Page", |edit| edit.add_layout_page(after));
        self.view.scroll_to_page(page + 1);
    }

    /// Adds or takes out pages of a page layout document, leaving no
    /// object selected. Whether it changed them.
    pub(super) fn layout_page_edit(
        &self,
        name: &str,
        change: impl FnOnce(&mut desk_model::Edit) -> Result<(), ModelError>,
    ) -> bool {
        self.select_objects(Vec::new());
        let selection = self.selection();
        let depth = self.state.borrow().editor.recorded();
        let result = self.state.borrow_mut().editor.edit(name, change);
        self.state.borrow_mut().typing = false;
        match result {
            Ok(()) if self.state.borrow().editor.recorded() > depth => {
                self.state.borrow_mut().record(selection, selection);
                self.after_change(selection);
                true
            }
            Ok(()) => false,
            Err(error) => {
                gtk::glib::g_warning!("desk", "cannot change the pages: {error}");
                false
            }
        }
    }
}

impl TextEditor {
    /// The index of the section of the body that the cursor is in, back
    /// in the body from a header, a footer or a note.
    fn section_at_cursor(&self) -> usize {
        self.leave_story(None);
        let state = self.state.borrow();
        let document = Self::main_document(&state);
        let paragraph = state.selection.ordered().0.paragraph;
        document
            .section_ranges()
            .iter()
            .position(|r| r.contains(&paragraph))
            .unwrap_or(0)
    }

    /// The names of the pages captured to insert again, in order (EST-20).
    pub fn captured_page_names(&self) -> Vec<String> {
        Self::main_document(&self.state.borrow())
            .captured_pages()
            .iter()
            .map(|c| c.name.to_string())
            .collect()
    }

    /// Captures the section at the cursor under a name, to insert it
    /// again: Capture Pages of Pages '09 (EST-20). Pages of that name
    /// already captured give way to it.
    pub fn capture_pages(&self, name: &str) {
        let name = name.trim();
        if name.is_empty() || self.is_page_layout() {
            return;
        }
        let section = self.section_at_cursor();
        let name = name.to_owned();
        self.format_edit("Capture Pages", move |edit| {
            edit.know_pages(section_pages);
            edit.capture_pages(&name, &[section])
        });
    }

    /// Inserts the pages captured under a name after the section at the
    /// cursor, and puts the cursor at their start (EST-20).
    pub fn insert_captured_pages(&self, name: &str) {
        if self.is_page_layout() {
            return;
        }
        let before = self.section_at_cursor() + 1;
        let name = name.to_owned();
        self.section_edit("Insert Pages", move |edit| {
            Ok(edit.insert_captured_pages(&name, before)?.start)
        });
    }

    /// Takes out the pages captured under a name (EST-20).
    pub fn remove_captured_pages(&self, name: &str) {
        self.leave_story(None);
        let name = name.to_owned();
        self.format_edit("Delete Captured Pages", move |edit| {
            edit.remove_captured_pages(&name)
        });
    }
}

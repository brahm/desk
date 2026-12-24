// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Links to a page of a page layout document, the Page of Format > Add
//! Link of Pages 15.4 (W102, B-079), and to a sheet or a slide, the Sheet
//! and the Slide of Numbers and Keynote (T154, S202). A link keeps the
//! number of its page, sheet or slide, as `desk:page/3`, and the edits that
//! add, take out or move them number the links again, as they do the
//! objects on the pages: a link goes on pointing to the same one. A link
//! to one that is taken out goes with it.

use std::sync::Arc;

use crate::object::{Object, ObjectKind};
use crate::text::{Paragraph, Run};
use crate::{Edit, ModelError, Position};

/// What the links to pages start with.
const PREFIX: &str = "desk:page/";

/// The link to page `page`, counted from 0.
pub fn page_link(page: u32) -> String {
    format!("{PREFIX}{}", u64::from(page) + 1)
}

/// The page, counted from 0, that a link points to, if it points to a
/// page.
pub fn linked_page(link: &str) -> Option<u32> {
    let number: u32 = link.strip_prefix(PREFIX)?.parse().ok()?;
    number.checked_sub(1)
}

/// The new address of a link: `None` when it stays as it is, and
/// `Some(None)` when it goes away.
type Map<'a> = &'a dyn Fn(&str) -> Option<Option<Arc<str>>>;

/// A link numbered again: `None` when it is not a link to a page or keeps
/// its page, `Some(None)` when its page is gone.
fn renumbered(link: &str, to: &dyn Fn(u32) -> Option<u32>) -> Option<Option<Arc<str>>> {
    let page = linked_page(link)?;
    match to(page) {
        Some(new) if new == page => None,
        Some(new) => Some(Some(page_link(new).into())),
        None => Some(None),
    }
}

/// A paragraph with the links of its text changed by `to`; `None` when
/// none changes.
fn mapped_paragraph(paragraph: &Paragraph, to: Map<'_>) -> Result<Option<Paragraph>, ModelError> {
    let mut changed = false;
    let runs: Vec<Run> = paragraph
        .runs()
        .map(|run| {
            let mut run = run.clone();
            let new = run
                .attrs
                .link
                .as_ref()
                .and_then(|l| l.as_deref())
                .and_then(to);
            if let Some(link) = new {
                run.attrs.link = link.map(Some);
                changed = true;
            }
            run
        })
        .collect();
    if !changed {
        return Ok(None);
    }
    Paragraph::from_runs(
        paragraph.id(),
        paragraph.style(),
        paragraph.attrs().clone(),
        runs,
    )
    .map(Some)
}

/// Paragraphs with the links of their text changed by `to`; `None` when
/// none changes.
fn mapped_paragraphs<'a>(
    paragraphs: impl Iterator<Item = &'a Paragraph>,
    to: Map<'_>,
) -> Result<Option<Vec<Paragraph>>, ModelError> {
    let mut changed = false;
    let mut new = Vec::new();
    for paragraph in paragraphs {
        match mapped_paragraph(paragraph, to)? {
            Some(p) => {
                changed = true;
                new.push(p);
            }
            None => new.push(paragraph.clone()),
        }
    }
    Ok(changed.then_some(new))
}

/// An object with its links, and those of its text, its title and its
/// caption, and of the objects of its group, changed by `to`; `None` when
/// none changes.
fn mapped_object(object: &Object, to: Map<'_>) -> Result<Option<Object>, ModelError> {
    let mut changed = false;
    let mut object = object.clone();
    if let Some(link) = object.link.as_deref().and_then(to) {
        object.link = link;
        changed = true;
    }
    if let ObjectKind::Group(objects) = &object.kind {
        let mut inner = Vec::with_capacity(objects.len());
        let mut inner_changed = false;
        for o in objects.iter() {
            match mapped_object(o, to)? {
                Some(o) => {
                    inner_changed = true;
                    inner.push(o);
                }
                None => inner.push(o.clone()),
            }
        }
        if inner_changed {
            object.kind = ObjectKind::Group(inner.into());
            changed = true;
        }
    }
    if let ObjectKind::Table(table) = &object.kind {
        let mut new = Arc::clone(table);
        for (row, col) in table.linked_cells() {
            let link = table.cell(row, col).link.as_deref();
            if let Some(link) = link.and_then(to) {
                Arc::make_mut(&mut new).cell_mut(row, col).link = link;
            }
        }
        if !Arc::ptr_eq(&new, table) {
            object.kind = ObjectKind::Table(new);
            changed = true;
        }
    }
    if let Some(text) = object.text_box_mut()
        && let Some(paragraphs) = mapped_paragraphs(text.paragraphs.iter(), to)?
    {
        text.paragraphs = paragraphs.into();
        changed = true;
    }
    if let Some(captions) = &object.captions {
        let mut captions = crate::Captions::clone(captions);
        let mut captions_changed = false;
        for caption in [&mut captions.title, &mut captions.caption] {
            if let Some(paragraphs) = mapped_paragraphs(caption.paragraphs.iter(), to)? {
                caption.paragraphs = paragraphs.into();
                captions_changed = true;
            }
        }
        if captions_changed {
            object.captions = Some(Arc::new(captions));
            changed = true;
        }
    }
    Ok(changed.then_some(object))
}

impl Edit {
    /// Numbers the links to pages, and the guides, again after the pages,
    /// the sheets or the slides changed: `to` gives the new number of each
    /// one, counted from 0, or `None` for one taken out.
    pub(crate) fn follow_pages(
        &mut self,
        to: impl Fn(u32) -> Option<u32>,
    ) -> Result<(), ModelError> {
        self.renumber_guides(&to)?;
        self.map_links(&|link| renumbered(link, &to))
    }

    /// Gives the links of the document other addresses: `to` gives the one
    /// of each link, `None` for one that stays as it is, and `Some(None)`
    /// for one that goes away. The text of the document, its headers,
    /// footers and notes, the objects with their text and the objects of
    /// groups, and the objects of the page templates have them.
    pub fn map_links(&mut self, to: Map<'_>) -> Result<(), ModelError> {
        let mut objects = Vec::new();
        for object in self.document().objects().iter() {
            if let Some(object) = mapped_object(object, to)? {
                objects.push(object);
            }
        }
        for object in objects {
            self.replace_object(object)?;
        }
        let body: Vec<(crate::NodeId, usize)> = self
            .document()
            .body()
            .iter()
            .filter(|p| matches!(mapped_paragraph(p, to), Ok(Some(_))))
            .map(|p| (p.id(), p.len()))
            .collect();
        for (id, len) in body {
            self.map_runs(Position::new(id, 0), Position::new(id, len), |run| {
                let new = run
                    .attrs
                    .link
                    .as_ref()
                    .and_then(|l| l.as_deref())
                    .and_then(to);
                if let Some(link) = new {
                    run.attrs.link = link.map(Some);
                }
            })?;
        }
        let sections: Vec<Option<crate::NodeId>> = self
            .document()
            .all_headers_footers()
            .into_iter()
            .map(|(s, _)| s)
            .collect();
        for section in sections {
            for place in crate::MarginPlace::ALL {
                let new = mapped_paragraphs(
                    self.document()
                        .section_headers_footers(section)
                        .get(place)
                        .iter(),
                    to,
                )?;
                if let Some(new) = new {
                    self.set_section_header_footer(section, place, new)?;
                }
            }
        }
        let notes: Vec<crate::Note> = self.document().notes().iter().cloned().collect();
        for note in notes {
            if let Some(paragraphs) = mapped_paragraphs(note.paragraphs.iter(), to)? {
                let id = note.id;
                self.set_note(
                    id,
                    Some(crate::Note {
                        paragraphs: paragraphs.into(),
                        ..note
                    }),
                )?;
            }
        }
        let mut templates = self.document().page_templates().clone();
        let mut changed = false;
        for template in templates.templates.iter_mut() {
            for object in &mut template.objects {
                if let Some(new) = mapped_object(object, to)? {
                    *object = new;
                    changed = true;
                }
            }
        }
        if changed {
            self.set_page_templates(templates)?;
        }
        Ok(())
    }
}

/// The objects of pages that are put in again, as copies, with their
/// links to pages numbered as `to` says.
pub(crate) fn renumber_objects(
    objects: &mut [Object],
    to: &dyn Fn(u32) -> Option<u32>,
) -> Result<(), ModelError> {
    for object in objects {
        if let Some(new) = mapped_object(object, &|link| renumbered(link, to))? {
            *object = new;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_link_names_its_page_from_one() {
        assert_eq!(page_link(0), "desk:page/1");
        assert_eq!(linked_page("desk:page/3"), Some(2));
        assert_eq!(linked_page("desk:page/0"), None);
        assert_eq!(linked_page("desk:page/x"), None);
        assert_eq!(linked_page("#page"), None);
        assert_eq!(linked_page(&page_link(u32::MAX)), None);
    }
}

// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Links to a page of a page layout document, the Page of Format > Add
//! Link of Pages 15.4 (W102, B-079). The pages have no names, so a link
//! keeps the number of its page, as `desk:page/3`, and the edits that add,
//! take out or move pages number the links again, as they do the objects
//! on the pages: a link goes on pointing to the same page. A link to a
//! page that is taken out goes with it.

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

/// A paragraph with the links of its text numbered again; `None` when
/// none changes.
fn renumbered_paragraph(
    paragraph: &Paragraph,
    to: &dyn Fn(u32) -> Option<u32>,
) -> Result<Option<Paragraph>, ModelError> {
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
                .and_then(|l| renumbered(l, to));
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

/// Paragraphs with the links of their text numbered again; `None` when
/// none changes.
fn renumbered_paragraphs<'a>(
    paragraphs: impl Iterator<Item = &'a Paragraph>,
    to: &dyn Fn(u32) -> Option<u32>,
) -> Result<Option<Vec<Paragraph>>, ModelError> {
    let mut changed = false;
    let mut new = Vec::new();
    for paragraph in paragraphs {
        match renumbered_paragraph(paragraph, to)? {
            Some(p) => {
                changed = true;
                new.push(p);
            }
            None => new.push(paragraph.clone()),
        }
    }
    Ok(changed.then_some(new))
}

/// An object with its links, and those of its text and of the objects of
/// its group, numbered again; `None` when none changes.
fn renumbered_object(
    object: &Object,
    to: &dyn Fn(u32) -> Option<u32>,
) -> Result<Option<Object>, ModelError> {
    let mut changed = false;
    let mut object = object.clone();
    if let Some(link) = object.link.as_deref().and_then(|l| renumbered(l, to)) {
        object.link = link;
        changed = true;
    }
    if let ObjectKind::Group(objects) = &object.kind {
        let mut inner = Vec::with_capacity(objects.len());
        let mut inner_changed = false;
        for o in objects.iter() {
            match renumbered_object(o, to)? {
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
    if let Some(text) = object.text_box_mut()
        && let Some(paragraphs) = renumbered_paragraphs(text.paragraphs.iter(), to)?
    {
        text.paragraphs = paragraphs.into();
        changed = true;
    }
    Ok(changed.then_some(object))
}

impl Edit {
    /// Numbers the links to pages, and the guides, again after the pages
    /// changed: `to` gives the new number of each page, counted from 0, or
    /// `None` for a page taken out. The text of the document, its headers, footers and
    /// notes, the objects with their text and the objects of groups, and
    /// the objects of the page templates have them.
    pub(crate) fn follow_pages(
        &mut self,
        to: impl Fn(u32) -> Option<u32>,
    ) -> Result<(), ModelError> {
        let to: &dyn Fn(u32) -> Option<u32> = &to;
        self.renumber_guides(to)?;
        let mut objects = Vec::new();
        for object in self.document().objects().iter() {
            if let Some(object) = renumbered_object(object, to)? {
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
            .filter(|p| matches!(renumbered_paragraph(p, to), Ok(Some(_))))
            .map(|p| (p.id(), p.len()))
            .collect();
        for (id, len) in body {
            self.map_runs(Position::new(id, 0), Position::new(id, len), |run| {
                let new = run
                    .attrs
                    .link
                    .as_ref()
                    .and_then(|l| l.as_deref())
                    .and_then(|l| renumbered(l, to));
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
                let new = renumbered_paragraphs(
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
            if let Some(paragraphs) = renumbered_paragraphs(note.paragraphs.iter(), to)? {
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
                if let Some(new) = renumbered_object(object, to)? {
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
        if let Some(new) = renumbered_object(object, to)? {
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

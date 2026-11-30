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
use crate::{Edit, ModelError};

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

/// An object with its links, and those of its text and of the objects of
/// its group, numbered again; `None` when none changes.
fn renumbered_object(object: &Object, to: &dyn Fn(u32) -> Option<u32>) -> Option<Object> {
    let mut changed = false;
    let mut object = object.clone();
    if let Some(link) = object.link.as_deref().and_then(|l| renumbered(l, to)) {
        object.link = link;
        changed = true;
    }
    if let ObjectKind::Group(objects) = &object.kind {
        let objects: Vec<Object> = objects
            .iter()
            .map(|o| {
                renumbered_object(o, to).map_or_else(
                    || o.clone(),
                    |o| {
                        changed = true;
                        o
                    },
                )
            })
            .collect();
        object.kind = ObjectKind::Group(objects.into());
    }
    if let Some(text) = object.text_box_mut() {
        let mut paragraphs = Vec::with_capacity(text.paragraphs.len());
        for paragraph in text.paragraphs.iter() {
            let mut runs: Vec<crate::text::Run> = paragraph.runs().cloned().collect();
            let mut runs_changed = false;
            for run in &mut runs {
                let new = run
                    .attrs
                    .link
                    .as_ref()
                    .and_then(|l| l.as_deref())
                    .and_then(|l| renumbered(l, to));
                if let Some(link) = new {
                    run.attrs.link = link.map(Some);
                    runs_changed = true;
                }
            }
            if runs_changed {
                changed = true;
                match crate::text::Paragraph::from_runs(
                    paragraph.id(),
                    paragraph.style(),
                    paragraph.attrs().clone(),
                    runs,
                ) {
                    Ok(new) => paragraphs.push(new),
                    Err(_) => paragraphs.push(paragraph.clone()),
                }
            } else {
                paragraphs.push(paragraph.clone());
            }
        }
        text.paragraphs = paragraphs.into();
    }
    changed.then_some(object)
}

impl Edit {
    /// Numbers the links to pages again after the pages changed: `to`
    /// gives the new number of each page, counted from 0, or `None` for a
    /// page taken out. The text of the document, the objects with their
    /// text, and the objects of groups have them.
    pub(crate) fn renumber_page_links(
        &mut self,
        to: impl Fn(u32) -> Option<u32>,
    ) -> Result<(), ModelError> {
        let changed: Vec<Object> = self
            .document()
            .objects()
            .iter()
            .filter_map(|o| renumbered_object(o, &to))
            .collect();
        for object in changed {
            self.replace_object(object)?;
        }
        let (start, end) = (self.document().start(), self.document().end());
        self.map_runs(start, end, |run| {
            let new = run
                .attrs
                .link
                .as_ref()
                .and_then(|l| l.as_deref())
                .and_then(|l| renumbered(l, &to));
            if let Some(link) = new {
                run.attrs.link = link.map(Some);
            }
        })
    }
}

/// The objects of pages that are put in again, as copies or from another
/// document, with their links to pages numbered as `to` says.
pub(crate) fn renumber_objects(objects: &mut [Object], to: &dyn Fn(u32) -> Option<u32>) {
    for object in objects {
        if let Some(new) = renumbered_object(object, to) {
            *object = new;
        }
    }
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

// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Going from page to page, and from one section, note, link, bookmark
//! or paragraph of a style to the next, as the arrows at the bottom of the
//! window do (INT-19).

use desk_model::{Document, Field};
use gtk::gdk;

use super::{Selection, Spot, TextEditor};

/// What the arrows go to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Navigate {
    /// The next page.
    Page,
    /// The start of the next section.
    Section,
    /// The mark of the next footnote or endnote.
    Note,
    /// The text of the next comment (W149).
    Comment,
    /// The next link.
    Link,
    /// The next bookmark.
    Bookmark,
    /// The next paragraph of the style of the one with the cursor.
    Style,
}

impl Navigate {
    /// Every kind, in the order of the menu.
    pub const ALL: [Self; 7] = [
        Self::Page,
        Self::Section,
        Self::Note,
        Self::Comment,
        Self::Link,
        Self::Bookmark,
        Self::Style,
    ];

    /// The name of the kind in the state of the action.
    pub fn name(self) -> &'static str {
        match self {
            Self::Page => "page",
            Self::Section => "section",
            Self::Note => "note",
            Self::Comment => "comment",
            Self::Link => "link",
            Self::Bookmark => "bookmark",
            Self::Style => "style",
        }
    }

    /// The kind with a name, or pages.
    pub fn from_name(name: &str) -> Self {
        Self::ALL
            .into_iter()
            .find(|k| k.name() == name)
            .unwrap_or(Self::Page)
    }
}

/// The spots where a kind of place starts, in order.
fn places(document: &Document, kind: Navigate, here: usize) -> Vec<Spot> {
    let body = document.body();
    match kind {
        // Pages and comments are gone to in their own way.
        Navigate::Page | Navigate::Comment => Vec::new(),
        Navigate::Section => document
            .section_ranges()
            .into_iter()
            .map(|r| Spot::new(r.start, 0))
            .collect(),
        Navigate::Style => {
            let Some(style) = body.get(here).map(desk_model::Paragraph::style) else {
                return Vec::new();
            };
            body.iter()
                .enumerate()
                .filter(|(_, p)| p.style() == style)
                .map(|(i, _)| Spot::new(i, 0))
                .collect()
        }
        Navigate::Note => {
            let mut out = Vec::new();
            for (index, paragraph) in body.iter().enumerate() {
                let mut offset = 0;
                for run in paragraph.runs() {
                    if matches!(&run.attrs.field, Some(Some(Field::NoteMark { .. }))) {
                        out.push(Spot::new(index, offset));
                    }
                    offset += run.len();
                }
            }
            out
        }
        Navigate::Link | Navigate::Bookmark => {
            let mut out = Vec::new();
            for (index, paragraph) in body.iter().enumerate() {
                let mut offset = 0;
                let mut before = false;
                for run in paragraph.runs() {
                    let is = match kind {
                        Navigate::Link => run.attrs.link.clone().flatten().is_some(),
                        _ => run.attrs.bookmark.clone().flatten().is_some(),
                    } && !matches!(&run.attrs.field, Some(Some(Field::NoteMark { .. })));
                    if is && !before {
                        out.push(Spot::new(index, offset));
                    }
                    before = is;
                    offset += run.len();
                }
            }
            out
        }
    }
}

/// The first place after `from`, or the last before it.
fn next_place(places: &[Spot], from: Spot, forward: bool) -> Option<Spot> {
    if forward {
        places.iter().copied().find(|&s| s > from)
    } else {
        places.iter().rev().copied().find(|&s| s < from)
    }
}

impl TextEditor {
    /// Puts the cursor at the next place of a kind, or at the one before,
    /// and shows it. False when there is none.
    pub fn navigate(&self, kind: Navigate, forward: bool) -> bool {
        self.leave_story(None);
        if kind == Navigate::Page {
            let Some(page) = self.cursor_page() else {
                return false;
            };
            let count = self.pages().len();
            let target = if forward {
                (page + 1 < count).then_some(page + 1)
            } else {
                page.checked_sub(1)
            };
            return target.is_some_and(|page| {
                self.go_to_page(page);
                true
            });
        }
        // A comment is selected, as Next Comment does.
        if kind == Navigate::Comment {
            return self.go_to_comment(forward).is_some();
        }
        let (start, end) = self.selection().ordered();
        let from = if forward { end } else { start };
        let target = {
            let state = self.state.borrow();
            let list = places(state.editor.document(), kind, start.paragraph);
            next_place(&list, from, forward)
        };
        match target {
            Some(spot) => {
                self.select(Selection::cursor(spot));
                true
            }
            None => false,
        }
    }

    /// Page Up and Page Down go to the page before and the next one, and
    /// Home and End to the first and the last, where the pages have no text
    /// of their own for the cursor to move in: on slides, and in a page
    /// layout document. Whether it was one of these keys.
    pub(super) fn page_key(&self, key: gdk::Key, modifiers: gdk::ModifierType) -> bool {
        let held = gdk::ModifierType::SHIFT_MASK
            | gdk::ModifierType::CONTROL_MASK
            | gdk::ModifierType::ALT_MASK;
        if modifiers.intersects(held) || !self.is_page_layout() || self.story().is_some() {
            return false;
        }
        let page = self.cursor_page().unwrap_or(0);
        let last = self.pages().len().saturating_sub(1);
        let target = match key {
            gdk::Key::Page_Up | gdk::Key::KP_Page_Up => page.saturating_sub(1),
            gdk::Key::Page_Down | gdk::Key::KP_Page_Down => (page + 1).min(last),
            gdk::Key::Home | gdk::Key::KP_Home => 0,
            gdk::Key::End | gdk::Key::KP_End => last,
            _ => return false,
        };
        self.go_to_page(target);
        true
    }

    /// How many pages the document has, as laid out now.
    pub fn page_count(&self) -> u32 {
        u32::try_from(self.view.page_count()).unwrap_or(u32::MAX)
    }

    /// Shows a page, from 0, with the cursor at the start of its text
    /// (Go to Page).
    pub fn go_to_page(&self, page: usize) {
        self.leave_story(None);
        // Without text in the body, the page of the object selected is the
        // one in use, and the next step would start from it again.
        if self.is_page_layout() && self.has_selected_objects() {
            self.select_objects(Vec::new());
        }
        if let Some((start, _)) = self.page_text_range(page) {
            self.select(Selection::cursor(start));
        }
        self.view.scroll_to_page(page);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use desk_model::{CharAttrs, Position};

    #[test]
    fn int_19_the_arrows_go_to_the_next_link() {
        let mut document = Document::new_word_processing();
        document
            .transact("Links", |edit| {
                let first = edit.document().body().get(0).unwrap().id();
                let end = edit.insert_text(Position::new(first, 0), "a link and another link")?;
                let link = CharAttrs {
                    link: Some(Some("https://a.b".into())),
                    ..CharAttrs::default()
                };
                edit.set_character_attrs(Position::new(first, 2), Position::new(first, 6), &link)?;
                edit.set_character_attrs(Position::new(first, 19), end, &link)?;
                Ok(())
            })
            .unwrap();
        let links = places(&document, Navigate::Link, 0);
        assert_eq!(links, [Spot::new(0, 2), Spot::new(0, 19)]);
        assert_eq!(
            next_place(&links, Spot::new(0, 2), true),
            Some(Spot::new(0, 19))
        );
        assert_eq!(next_place(&links, Spot::new(0, 19), true), None);
        assert_eq!(
            next_place(&links, Spot::new(0, 19), false),
            Some(Spot::new(0, 2))
        );
        assert_eq!(Navigate::from_name("style"), Navigate::Style);
        assert_eq!(places(&document, Navigate::Section, 0), [Spot::new(0, 0)]);
    }
}

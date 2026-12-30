// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The look of a link: the character style that linked text takes
//! (PS-2049).

use std::sync::Arc;

use crate::{
    CharAttrs, CharacterStyle, Document, Edit, LineStyle, ModelError, Paragraph, Position, Rgba,
    StyleFamily, StyleId,
};

/// The name of the character style of links, as in Pages.
pub(crate) const LINK_STYLE: &str = "Link";

/// The names that LibreOffice and Word give it, which come with their files.
const OTHER_LINK_STYLES: [&str; 4] = [
    "Internet Link",
    "Visited Internet Link",
    "Hyperlink",
    "FollowedHyperlink",
];

/// What the style is made with: blue and underlined.
pub(crate) fn link_look() -> CharAttrs {
    CharAttrs {
        underline: Some(LineStyle::Single),
        color: Some(Rgba::rgb(28, 113, 216)),
        ..CharAttrs::default()
    }
}

impl Document {
    /// The character style of links, when the document has one.
    pub(crate) fn link_style(&self) -> Option<StyleId> {
        let style = self.styles().by_name(StyleFamily::Character, LINK_STYLE);
        style.map(|style| style.id())
    }

    /// Whether a character style is that of links, by the name that Desk or
    /// another program gives it.
    pub(crate) fn is_link_style(&self, style: Option<StyleId>) -> bool {
        let Some(style) = style.and_then(|id| self.styles().get(id)) else {
            return false;
        };
        let name = style.name();
        name == LINK_STYLE
            || OTHER_LINK_STYLES
                .iter()
                .any(|other| name.eq_ignore_ascii_case(other))
    }

    /// The character styles of links that the document has.
    pub(crate) fn link_styles(&self) -> Vec<StyleId> {
        let all = self.styles().iter().map(|style| style.id());
        all.filter(|id| self.is_link_style(Some(*id))).collect()
    }

    /// The formatting that text typed at an offset of a paragraph takes, as
    /// [`Paragraph::format_at`] says, without the look of a link at its
    /// ends, where the text does not join it.
    pub fn typed_format(
        &self,
        paragraph: &Paragraph,
        offset: usize,
    ) -> (Option<StyleId>, CharAttrs) {
        if let Some(letter) = self.cell_letter.as_ref().filter(|_| paragraph.is_empty()) {
            return (letter.style, letter.attrs.clone());
        }
        let (style, attrs) = paragraph.format_at(offset);
        let beside_link = attrs.link.is_none()
            && paragraph
                .run_for(offset)
                .is_some_and(|(_, run)| run.attrs.link.is_some());
        let look = beside_link && self.is_link_style(style);
        (style.filter(|_| !look), attrs)
    }
}

impl Edit {
    /// The character style Link, made when the document has none.
    pub(crate) fn link_style(&mut self) -> Result<StyleId, ModelError> {
        if let Some(look) = self.document().link_style() {
            return Ok(look);
        }
        let mut style = CharacterStyle::new(self.new_id(), LINK_STYLE);
        style.character = link_look();
        let id = style.id;
        self.put(style)?;
        Ok(id)
    }

    /// Links the text between two positions to a place, and gives what had
    /// no link the character style Link. Text that links somewhere already
    /// keeps its look.
    pub fn set_link_with_look(
        &mut self,
        start: Position,
        end: Position,
        link: &Arc<str>,
    ) -> Result<(), ModelError> {
        let look = self.link_style()?;
        self.map_runs(start, end, |run| {
            if run.attrs.link.is_none() {
                run.style = Some(look);
            }
            run.attrs.link = Some(Some(link.clone()));
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Editor;

    /// PS-2049.
    #[test]
    fn t154_linked_text_takes_the_style_link_until_the_link_goes() {
        let mut editor = Editor::new(Document::new_word_processing());
        let start = editor.document().start();
        let at = |offset| Position::new(start.paragraph, offset);
        let link: Arc<str> = "https://a.org".into();
        editor
            .edit("Link", |edit| {
                edit.insert_text(start, "See the notes")?;
                edit.set_link_with_look(at(8), at(13), &link)
            })
            .unwrap();
        // Each text of the paragraph, and whether it has the look and a link.
        let runs = |editor: &Editor| -> Vec<(String, bool, bool)> {
            let document = editor.document();
            let paragraph = document.body().get(0).unwrap();
            let run = |run: &crate::Run| {
                let look = document.is_link_style(run.style);
                (run.text().to_owned(), look, run.attrs.link.is_some())
            };
            paragraph.runs().map(run).collect()
        };
        let shown_as = |parts: &[(&str, bool, bool)]| -> Vec<(String, bool, bool)> {
            let part = |&(text, look, link): &(&str, bool, bool)| (text.to_owned(), look, link);
            parts.iter().map(part).collect()
        };
        let linked = shown_as(&[("See the ", false, false), ("notes", true, true)]);
        assert_eq!(runs(&editor), linked);
        let id = editor.document().link_style().unwrap();
        let style = editor.document().styles().get(id).unwrap();
        assert_eq!(style.name(), "Link");

        // Text typed at the end of the link has neither, and inside it both.
        editor
            .edit("Typing", |edit| {
                edit.insert_text(at(13), "!")?;
                edit.insert_text(at(10), "o").map(drop)
            })
            .unwrap();
        let typed = shown_as(&[
            ("See the ", false, false),
            ("nootes", true, true),
            ("!", false, false),
        ]);
        assert_eq!(runs(&editor), typed);

        // A link that changes its place keeps the look the user gave it.
        editor
            .edit("Link", |edit| {
                edit.set_character_style(at(8), at(14), None)?;
                edit.set_link_with_look(at(8), at(14), &"https://b.org".into())
            })
            .unwrap();
        assert!(!runs(&editor)[1].1);
        editor.undo().unwrap();

        // Text typed over the whole link has no look of a link, and Remove
        // Link takes the look with it.
        editor
            .edit("Typing", |edit| {
                let look = edit.document().run_at(at(8))?;
                let from = edit.delete(at(8), at(14))?;
                edit.insert_text_like(from, "it", Some(&look)).map(drop)
            })
            .unwrap();
        assert_eq!(runs(&editor), shown_as(&[("See the it!", false, false)]));
        editor.undo().unwrap();
        editor
            .edit("Remove Link", |edit| edit.set_link(at(8), at(14), None))
            .unwrap();
        assert_eq!(
            runs(&editor),
            shown_as(&[("See the nootes!", false, false)])
        );

        // A file of LibreOffice or of Word gives the style another name.
        for name in ["Internet link", "Hyperlink"] {
            let mut editor = Editor::new(Document::new_word_processing());
            let start = editor.document().start();
            let end = Position::new(start.paragraph, 5);
            editor
                .edit("Link", |edit| {
                    edit.insert_text(start, "notes")?;
                    let look = CharacterStyle::new(edit.new_id(), name);
                    let id = look.id;
                    edit.put(look)?;
                    edit.set_link(start, end, Some(link.clone()))?;
                    edit.set_character_style(start, end, Some(id))?;
                    edit.insert_text(end, "!").map(drop)
                })
                .unwrap();
            let shown = shown_as(&[("notes", true, true), ("!", false, false)]);
            assert_eq!(runs(&editor), shown, "{name}");
            editor
                .edit("Remove Link", |edit| edit.set_link(start, end, None))
                .unwrap();
            let bare = shown_as(&[("notes!", false, false)]);
            assert_eq!(runs(&editor), bare, "{name}");
        }

        // The style alone, given by the user, is no link to remove.
        editor
            .edit("Style", |edit| {
                let style = edit.document().link_style();
                edit.set_character_style(at(0), at(3), style)?;
                edit.set_link(at(0), at(8), None)
            })
            .unwrap();
        assert!(runs(&editor)[0].1);
    }
}

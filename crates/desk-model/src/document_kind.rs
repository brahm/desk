// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Converting a word processing document to a page layout document and
//! back, as File > Convert to Page Layout and Document Body of the
//! Document tab of Pages 15.4 do (W017, INT-02, INT-03).

use crate::error::ModelError;
use crate::id::NodeId;
use crate::object::{Anchor, Object};
use crate::transaction::Edit;
use crate::units::Length;

/// Where an object that moves with the text shows: its page, and the top
/// left corner of its frame from the top left corner of the paper, in
/// points, as the layout placed it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PlacedOnPage {
    /// The object.
    pub object: NodeId,
    /// Its page, from 0.
    pub page: u32,
    /// The left edge of its frame.
    pub x: f64,
    /// The top edge of its frame.
    pub y: f64,
}

impl Edit {
    /// Convert to Page Layout (W017): the text of the body goes, with the
    /// objects in its lines, and the document has `pages` pages. Objects
    /// that moved with the text stay where `placed` shows them, fixed on
    /// their pages; one it does not place goes with the text. Does
    /// nothing to a page layout document or a presentation.
    pub fn convert_to_page_layout(
        &mut self,
        pages: u32,
        placed: &[PlacedOnPage],
    ) -> Result<(), ModelError> {
        if self.document().page_setup().is_page_layout() || self.document().is_presentation() {
            return Ok(());
        }
        // Objects that move with the text keep their place on the page.
        let moving: Vec<Object> = self
            .document()
            .objects()
            .iter()
            .filter(|o| matches!(o.anchor, Anchor::Paragraph(..)))
            .cloned()
            .collect();
        for mut object in moving {
            match placed.iter().find(|p| p.object == object.id) {
                Some(place) => {
                    object.anchor = Anchor::Page(place.page.min(pages.saturating_sub(1)));
                    object.frame.x = Length::from_pt(place.x);
                    object.frame.y = Length::from_pt(place.y);
                    self.replace_object(object)?;
                }
                None => self.remove_object(object.id)?,
            }
        }
        // Objects of the master of a section are on every page now: the
        // paragraph that started the section goes.
        let sections: Vec<Object> = self
            .document()
            .objects()
            .iter()
            .filter(|o| matches!(o.anchor, Anchor::Master(Some(_), _)))
            .cloned()
            .collect();
        for mut object in sections {
            if let Anchor::Master(first, _) = &mut object.anchor {
                *first = None;
            }
            self.replace_object(object)?;
        }
        // The text of the body goes, whatever is tracked, and so does the
        // tracking: a page layout document has no body for them.
        let (start, end) = (self.document().start(), self.document().end());
        self.untracked(|edit| edit.delete(start, end))?;
        let mut settings = self.document().text_settings().clone();
        settings.tracking = crate::Tracking::Off;
        self.set_text_settings(settings)?;
        let mut setup = *self.document().page_setup();
        setup.layout_pages = Some(pages.max(1));
        self.set_page_setup(setup)
    }

    /// Document Body turned on (W017): a page layout document becomes a
    /// word processing document with an empty body, its objects staying
    /// fixed on their pages, and its page templates going. Does nothing
    /// to a word processing document or a presentation.
    pub fn convert_to_word_processing(&mut self) -> Result<(), ModelError> {
        if !self.document().page_setup().is_page_layout() || self.document().is_presentation() {
            return Ok(());
        }
        let copies: Vec<Object> = self
            .document()
            .objects()
            .iter()
            .filter(|o| o.template_object.is_some())
            .cloned()
            .collect();
        for mut object in copies {
            object.template_object = None;
            self.replace_object(object)?;
        }
        self.set_page_templates(crate::PageTemplates::default())?;
        let mut setup = *self.document().page_setup();
        setup.layout_pages = None;
        self.set_page_setup(setup)
    }
}

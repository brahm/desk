// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The slides of a presentation of Desk Slides.
//!
//! A presentation is a document whose container is its slides (D-059).
//! Each slide has a stable identifier and what it has besides its
//! objects: the presenter notes (KSLD-15) and whether the slide is
//! skipped when the presentation plays (KSLD-06). The slides move, go and
//! come with their objects, so the notes of a slide stay with it. Master
//! slides, themes, transitions and builds come in later phases of Desk
//! Slides.

use crate::document::{Container, Document, PageSetup, PagedFlow};
use crate::error::ModelError;
use crate::id::NodeId;
use crate::op::Op;
use crate::transaction::Edit;
use crate::units::Length;

/// What a slide has besides the objects on it.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Slide {
    /// The identifier, which stays when the slide moves.
    pub id: NodeId,
    /// The presenter notes, as plain text (KSLD-15).
    pub notes: String,
    /// Whether the presentation skips the slide when it plays (KSLD-06).
    pub skipped: bool,
}

impl Slide {
    /// A slide with no notes, which the presentation plays.
    pub fn new(id: NodeId) -> Self {
        Self {
            id,
            notes: String::new(),
            skipped: false,
        }
    }
}

/// The container of a presentation: its slides, in order, at the size of
/// the presentation.
// The flow keeps the objects of each slide on the page of its index, and
// the size of the slides.
// shortcut: a slide is drawn as a page of a page layout flow, until one canvas draws a slide (B-170, C2)
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Presentation {
    /// The pages the slides are drawn on, one for each slide.
    pub(crate) pages: PagedFlow,
    /// The slides, in order.
    pub(crate) slides: imbl::Vector<Slide>,
}

/// The text of a slide as an outline shows it (KINT-08).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Topics {
    /// The title; empty when the slide has no text.
    pub title: String,
    /// The lines under the title.
    pub lines: Vec<String>,
}

/// The size of the text of a new presentation, in points.
pub const BODY_SIZE: i32 = 36;

/// The size of a new slide: 1024 × 768, the default of Keynote '09
/// (KAPR-04), whose pixels are points.
pub const SLIDE_SIZE: (i32, i32) = (1024, 768);

impl Document {
    /// Makes a presentation of one blank slide of the default size.
    pub fn new_presentation() -> Self {
        let mut document = Self::new_page_layout();
        let slide = PageSetup {
            margin_top: Length::ZERO,
            margin_bottom: Length::ZERO,
            margin_left: Length::ZERO,
            margin_right: Length::ZERO,
            headers: false,
            footers: false,
            layout_pages: Some(1),
            ..PageSetup::with_size(
                Length::from_points(SLIDE_SIZE.0),
                Length::from_points(SLIDE_SIZE.1),
            )
        };
        if let Ok(flow) = document.flow_mut() {
            flow.page = slide;
        }
        // Text on a slide is read from across a room: until the themes
        // come, in phase 3, it starts at 36 pt, the size of the body text
        // of the White theme of Keynote.
        let body = document.styles.default_paragraph();
        if let Some(mut style) = document.styles.paragraph(body).cloned() {
            style.character.font_size = Some(Length::from_points(BODY_SIZE));
            document.styles.insert(crate::style::Style::from(style));
        }
        let first = Slide::new(document.new_id());
        document.container = match document.container {
            Container::Pages(pages) => Container::Slides(Presentation {
                pages,
                slides: imbl::vector![first],
            }),
            other => other,
        };
        document
    }

    /// Makes a presentation of a page layout document that a reader
    /// built, one slide for each of `slides`, in order: its notes, and
    /// whether the presentation skips it (SF-13). The document has as
    /// many pages, one for each slide; with no slides it has one, blank.
    /// Another document is left as it is.
    pub fn into_presentation(mut self, slides: &[(String, bool)]) -> Self {
        if !matches!(self.container, Container::Pages(_)) {
            return self;
        }
        let mut kept: imbl::Vector<Slide> = slides
            .iter()
            .map(|(notes, skipped)| Slide {
                id: self.new_id(),
                notes: notes.clone(),
                skipped: *skipped,
            })
            .collect();
        if kept.is_empty() {
            kept.push_back(Slide::new(self.new_id()));
        }
        let mut pages = match self.container {
            Container::Pages(pages) => pages,
            other => {
                self.container = other;
                return self;
            }
        };
        pages.page.layout_pages = Some(kept.len() as u32);
        self.container = Container::Slides(Presentation {
            pages,
            slides: kept,
        });
        self
    }

    /// Whether the document is a presentation.
    pub fn is_presentation(&self) -> bool {
        matches!(self.container, Container::Slides(_))
    }

    /// The slides of a presentation, in order; none for another document.
    pub fn slides(&self) -> Option<&imbl::Vector<Slide>> {
        match &self.container {
            Container::Slides(presentation) => Some(&presentation.slides),
            Container::Pages(_) | Container::Sheets(_) => None,
        }
    }

    /// A slide of a presentation, by index.
    pub fn slide(&self, index: u32) -> Option<&Slide> {
        self.slides()?.get(index as usize)
    }

    /// The topics of each slide, as the Outline of Keynote shows them
    /// (KINT-08): a title, and the lines under it. Until slides have the
    /// placeholders of their master slide, the title is the first line of
    /// the text highest on the slide, and the lines are the others, from
    /// top to bottom.
    pub fn slide_topics(&self) -> Vec<Topics> {
        let count = self.page_setup().layout_pages.unwrap_or(0);
        (0..count)
            .map(|page| {
                let mut texts: Vec<&crate::Object> = self
                    .objects()
                    .iter()
                    .filter(|o| o.anchor == crate::Anchor::Page(page) && o.text_box().is_some())
                    .collect();
                texts.sort_by_key(|o| (o.frame.y, o.frame.x));
                let mut lines = texts
                    .iter()
                    .filter_map(|o| o.text_box())
                    .flat_map(|t| t.paragraphs.iter())
                    .map(|p| p.text().trim().to_owned())
                    .filter(|t| !t.is_empty());
                let title = lines.next().unwrap_or_default();
                Topics {
                    title,
                    lines: lines.collect(),
                }
            })
            .collect()
    }

    /// The slides of a presentation, to change; an error for another
    /// document.
    pub(crate) fn slides_mut(&mut self) -> Result<&mut imbl::Vector<Slide>, ModelError> {
        match &mut self.container {
            Container::Slides(presentation) => Ok(&mut presentation.slides),
            Container::Pages(_) | Container::Sheets(_) => Err(ModelError::NotAPresentation),
        }
    }

    /// The place of a slide in the list, by identifier.
    pub(crate) fn slide_index(&self, id: NodeId) -> Result<usize, ModelError> {
        let slides = self.slides().ok_or(ModelError::NotAPresentation)?;
        slides
            .iter()
            .position(|s| s.id == id)
            .ok_or(ModelError::UnknownSlide(id))
    }
}

impl Edit {
    /// Puts a new slide, with no notes, at `index` of the list of a
    /// presentation. Another document is left as it is.
    pub(crate) fn insert_slide(&mut self, index: usize) -> Result<(), ModelError> {
        let Some(len) = self.document().slides().map(imbl::Vector::len) else {
            return Ok(());
        };
        let slide = Slide::new(self.new_id());
        self.apply(Op::InsertSlide {
            index: index.min(len),
            slide,
        })
    }

    /// Puts a copy of `slide`, with an identifier of its own and copies of
    /// those of `comments` that are on it, at `index` of the list of a
    /// presentation. Another document is left as it is.
    pub(crate) fn insert_slide_copy(
        &mut self,
        index: usize,
        slide: &Slide,
        comments: &[crate::Comment],
    ) -> Result<(), ModelError> {
        let Some(len) = self.document().slides().map(imbl::Vector::len) else {
            return Ok(());
        };
        let copy = self.new_id();
        self.apply(Op::InsertSlide {
            index: index.min(len),
            slide: Slide {
                id: copy,
                ..slide.clone()
            },
        })?;
        self.copy_surface_comments(comments, slide.id, copy)
    }

    /// Takes the slide at `index` out of a presentation. Another
    /// document, or an index past the end, is left as it is.
    pub(crate) fn remove_slide(&mut self, index: usize) -> Result<(), ModelError> {
        match self.document().slides().and_then(|s| s.get(index)) {
            Some(slide) => {
                let slide = slide.id;
                self.apply(Op::RemoveSlide { slide })
            }
            None => Ok(()),
        }
    }

    /// Puts the slides of a presentation in a new order: `order` gives,
    /// for each place, the index the slide had. Another document is left
    /// as it is.
    pub(crate) fn order_slides(&mut self, order: &[u32]) -> Result<(), ModelError> {
        let Some(slides) = self.document().slides() else {
            return Ok(());
        };
        let wanted: Vec<NodeId> = order
            .iter()
            .filter_map(|&i| slides.get(i as usize).map(|s| s.id))
            .collect();
        for (place, id) in wanted.into_iter().enumerate() {
            let at = self.document().slide_index(id)?;
            if at != place {
                let slide = self.document().slides().and_then(|s| s.get(at)).cloned();
                if let Some(slide) = slide {
                    self.apply(Op::RemoveSlide { slide: id })?;
                    self.apply(Op::InsertSlide {
                        index: place,
                        slide,
                    })?;
                }
            }
        }
        Ok(())
    }

    /// Changes the slide at `index` with `f`. Another document, or an
    /// index past the end, is left as it is.
    fn change_slide(&mut self, index: u32, f: impl FnOnce(&mut Slide)) -> Result<(), ModelError> {
        let Some(old) = self.document().slide(index) else {
            return Ok(());
        };
        let mut slide = old.clone();
        f(&mut slide);
        if &slide == old {
            return Ok(());
        }
        self.apply(Op::ReplaceSlide { slide })
    }

    /// Sets the presenter notes of a slide (KSLD-15).
    pub fn set_slide_notes(&mut self, index: u32, notes: &str) -> Result<(), ModelError> {
        self.change_slide(index, |slide| notes.clone_into(&mut slide.notes))
    }

    /// Skips slides when the presentation plays, or stops skipping them
    /// (KSLD-06).
    pub fn set_slides_skipped(&mut self, indices: &[u32], skipped: bool) -> Result<(), ModelError> {
        for &index in indices {
            self.change_slide(index, |slide| slide.skipped = skipped)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Editor;

    fn three_slides() -> Editor {
        let mut editor = Editor::new(Document::new_presentation());
        editor
            .edit("Add", |edit| {
                edit.add_layout_page(0)?;
                edit.add_layout_page(1)?;
                edit.set_slide_notes(0, "first")?;
                edit.set_slide_notes(1, "second")?;
                edit.set_slide_notes(2, "third")
            })
            .unwrap();
        editor
    }

    fn notes(editor: &Editor) -> Vec<String> {
        editor
            .document()
            .slides()
            .unwrap()
            .iter()
            .map(|s| s.notes.clone())
            .collect()
    }

    #[test]
    fn kapr_04_a_new_presentation_has_one_slide_of_1024_by_768() {
        let document = Document::new_presentation();
        assert!(document.is_presentation());
        assert_eq!(document.page_setup().layout_pages, Some(1));
        assert_eq!(document.page_setup().width, Length::from_points(1024));
        assert_eq!(document.page_setup().height, Length::from_points(768));
        assert_eq!(document.slides().unwrap().len(), 1);
        let body = document.styles().default_paragraph();
        assert_eq!(
            document
                .styles()
                .paragraph(body)
                .unwrap()
                .character
                .font_size,
            Some(Length::from_points(BODY_SIZE))
        );
        assert!(!Document::new_page_layout().is_presentation());
    }

    #[test]
    fn ksld_15_notes_move_with_their_slides() {
        let mut editor = three_slides();
        assert_eq!(notes(&editor), ["first", "second", "third"]);
        editor
            .edit("Move", |edit| edit.move_layout_pages(&[2], 0).map(drop))
            .unwrap();
        assert_eq!(notes(&editor), ["third", "first", "second"]);
        editor
            .edit("Duplicate", |edit| {
                edit.duplicate_layout_pages(&[0]).map(drop)
            })
            .unwrap();
        assert_eq!(notes(&editor), ["third", "third", "first", "second"]);
        editor
            .edit("Delete", |edit| edit.delete_layout_pages(&[0, 2]))
            .unwrap();
        assert_eq!(notes(&editor), ["third", "second"]);
        editor.edit("Add", |edit| edit.add_layout_page(0)).unwrap();
        assert_eq!(notes(&editor), ["third", "", "second"]);
        editor.undo().unwrap();
        editor.undo().unwrap();
        assert_eq!(notes(&editor), ["third", "third", "first", "second"]);
    }

    #[test]
    fn ksld_06_skipped_slides_are_kept_and_undone() {
        let mut editor = three_slides();
        editor
            .edit("Skip", |edit| edit.set_slides_skipped(&[1, 2], true))
            .unwrap();
        let skipped: Vec<bool> = editor
            .document()
            .slides()
            .unwrap()
            .iter()
            .map(|s| s.skipped)
            .collect();
        assert_eq!(skipped, [false, true, true]);
        editor.undo().unwrap();
        assert!(
            editor
                .document()
                .slides()
                .unwrap()
                .iter()
                .all(|s| !s.skipped)
        );
    }

    #[test]
    fn ksld_15_a_pasted_slide_brings_its_notes() {
        let mut editor = three_slides();
        let clip = editor.document().copy_layout_pages(&[1]);
        editor
            .edit("Paste", |edit| edit.paste_layout_pages(3, &clip).map(drop))
            .unwrap();
        assert_eq!(notes(&editor), ["first", "second", "third", "second"]);
    }

    #[test]
    fn kint_08_the_topics_are_the_text_of_each_slide_from_the_top() {
        use crate::{Frame, Object, ObjectKind, ParaAttrs, Paragraph, Run, TextBox};
        let mut editor = three_slides();
        let style = editor.document().styles().default_paragraph();
        editor
            .edit("Add", |edit| {
                for (y, lines) in [
                    (400.0, &["Three cities", "", "Partners"][..]),
                    (40.0, &["Plan"]),
                ] {
                    let paragraphs: Vec<Paragraph> = lines
                        .iter()
                        .map(|text| {
                            let runs = [Run::new(text)].into_iter().filter(|r| !r.is_empty());
                            Paragraph::from_runs(edit.new_id(), style, ParaAttrs::default(), runs)
                                .unwrap()
                        })
                        .collect();
                    let id = edit.new_id();
                    let mut object = Object::new(
                        id,
                        ObjectKind::TextBox(TextBox::new(paragraphs.into(), Length::ZERO)),
                        Frame::from_pt(40.0, y, 600.0, 100.0),
                    );
                    object.anchor = crate::Anchor::Page(1);
                    edit.add_object(object)?;
                }
                Ok(())
            })
            .unwrap();
        let topics = editor.document().slide_topics();
        assert_eq!(topics.len(), 3);
        assert_eq!(topics[0], Topics::default());
        assert_eq!(topics[1].title, "Plan");
        assert_eq!(topics[1].lines, ["Three cities", "Partners"]);
    }

    #[test]
    fn b166_ac4_a_slide_keeps_its_identifier_when_it_moves() {
        let mut editor = three_slides();
        let ids = |editor: &Editor| -> Vec<NodeId> {
            editor
                .document()
                .slides()
                .unwrap()
                .iter()
                .map(|s| s.id)
                .collect()
        };
        let before = ids(&editor);
        assert_eq!(
            before
                .iter()
                .collect::<std::collections::HashSet<_>>()
                .len(),
            3
        );
        editor
            .edit("Move", |edit| edit.move_layout_pages(&[0], 3).map(drop))
            .unwrap();
        assert_eq!(ids(&editor), [before[1], before[2], before[0]]);
        editor
            .edit("Duplicate", |edit| {
                edit.duplicate_layout_pages(&[0]).map(drop)
            })
            .unwrap();
        let after = ids(&editor);
        assert_eq!(after.len(), 4);
        assert!(
            !before.contains(&after[1]),
            "a copy has an identifier of its own"
        );
        editor.undo().unwrap();
        editor.undo().unwrap();
        assert_eq!(ids(&editor), before);
    }

    #[test]
    fn b166_ac17_an_unknown_slide_is_an_error_that_changes_nothing() {
        let mut editor = three_slides();
        let before = editor.document().clone();
        let nobody = NodeId::new(u64::MAX).unwrap();
        for op in [
            Op::RemoveSlide { slide: nobody },
            Op::ReplaceSlide {
                slide: Slide::new(nobody),
            },
            Op::InsertSlide {
                index: 9,
                slide: Slide::new(nobody),
            },
        ] {
            let result = editor.edit("Wrong", |edit| edit.apply(op));
            assert!(result.is_err());
            assert_eq!(editor.document(), &before);
        }
        let first = before.slides().unwrap()[0].clone();
        let mut pages = Editor::new(Document::new_page_layout());
        assert_eq!(
            pages.edit("Wrong", |edit| edit
                .apply(Op::ReplaceSlide { slide: first })),
            Err(ModelError::NotAPresentation)
        );
    }

    #[test]
    fn other_documents_have_no_slides() {
        let mut editor = Editor::new(Document::new_page_layout());
        editor
            .edit("Add", |edit| {
                edit.add_layout_page(0)?;
                edit.set_slide_notes(0, "x")
            })
            .unwrap();
        assert!(editor.document().slides().is_none());
    }
}

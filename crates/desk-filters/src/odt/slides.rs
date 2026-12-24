// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The slides of a presentation in ODP (SF-13). A presentation is a page
//! layout document whose pages are its slides: its styles and objects
//! are written and read as in ODT, and each page is a `draw:page` with
//! its objects and its notes.

use desk_model::Document;
use desk_odf as odf;

/// The name of the master page that every slide is drawn on, the one of
/// the page layout of the document.
const MASTER: &str = "Standard";

/// The slides of a presentation, with their notes and the comments on
/// them, and without their
/// objects, which the objects fill; none for another document.
pub(super) fn bodies(document: &Document) -> Option<Vec<odf::SlideBody>> {
    let slides = document.slides()?;
    let comments = super::comments::on_surfaces(document);
    Some(
        slides
            .iter()
            .enumerate()
            .map(|(index, slide)| odf::SlideBody {
                name: None,
                master: MASTER.to_owned(),
                hidden: slide.skipped,
                shapes: Vec::new(),
                notes: super::tables::text_paragraphs(&slide.notes),
                annotations: comments.get(&index).cloned().unwrap_or_default(),
            })
            .collect(),
    )
}

/// Puts an object drawn on the page `page` among the shapes of its slide,
/// or of the last slide when the page is past it; gives it back when the
/// document has no slides.
pub(super) fn on_slide(
    out: &mut odf::TextDocument,
    page: u32,
    mut drawn: odf::DrawObject,
) -> Option<odf::DrawObject> {
    let Some(slide) = out.slides.as_mut().and_then(|slides| {
        let last = slides.len().checked_sub(1)?;
        slides.get_mut((page as usize).min(last))
    }) else {
        return Some(drawn);
    };
    // An object of a slide is on it: a slide has no pages.
    drawn.anchor = None;
    drawn.anchor_page = None;
    slide.shapes.push(drawn);
    None
}

/// The text document of a presentation: the objects of slide `n` anchored
/// to page `n`, and as many pages as slides, for the reader of ODT to read
/// as a page layout document.
pub(super) fn as_pages(source: &odf::TextDocument) -> odf::TextDocument {
    let mut source = source.clone();
    let slides = source.slides.take().unwrap_or_default();
    source.text_settings.layout_pages = Some(slides.len().max(1) as u32);
    for (index, slide) in slides.into_iter().enumerate() {
        for mut shape in slide.shapes {
            shape.anchor = Some("page".to_owned());
            shape.anchor_page = Some(index as u32 + 1);
            source.page_objects.push(shape);
        }
    }
    source
}

/// The notes of each slide of `source`, and whether the presentation
/// skips it.
pub(super) fn slides_of(source: &odf::TextDocument) -> Vec<(String, bool)> {
    source
        .slides
        .iter()
        .flatten()
        .map(|slide| {
            let notes = slide
                .notes
                .iter()
                .map(odf::Paragraph::text)
                .collect::<Vec<_>>()
                .join("\n");
            (notes, slide.hidden)
        })
        .collect()
}

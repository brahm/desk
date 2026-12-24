// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: MPL-2.0

//! The slides of a presentation (ODP), each a `draw:page` with its
//! objects and its notes (SF-13).

use std::collections::HashSet;

use crate::draw::DrawObject;
use crate::ns::{DRAW, OFFICE, OFFICEOOO, PRESENTATION, STYLE, TEXT};
use crate::text::Paragraph;
use crate::xml::{Element, Writer};

/// The media type of a presentation.
pub const PRESENTATION_TYPE: &str = "application/vnd.oasis.opendocument.presentation";

/// The media type of a presentation template (`.otp`).
pub const PRESENTATION_TEMPLATE_TYPE: &str =
    "application/vnd.oasis.opendocument.presentation-template";

/// The most slides read, as many as the sheets of a spreadsheet: the
/// slides after them are left out, and counted as left out.
pub const MAX_SLIDES: usize = crate::sheet::MAX_SHEETS;

/// The automatic style of the slides that the presentation skips.
const HIDDEN: &str = "DeskHidden";

/// The name of slide `number`, from 1, when it has none of its own, as
/// other programs name it and as links to it have it.
pub fn slide_name(number: usize) -> String {
    format!("page{number}")
}

/// A slide of a presentation.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SlideBody {
    /// `draw:name`.
    pub name: Option<String>,
    /// `draw:master-page-name`: the master page it is drawn on.
    pub master: String,
    /// Whether the presentation skips it when it plays: the
    /// `presentation:visibility` of the style of the page.
    pub hidden: bool,
    /// The objects on it, from back to front.
    pub shapes: Vec<DrawObject>,
    /// The paragraphs of its notes, in the text box of class `notes` of
    /// its `presentation:notes`.
    pub notes: Vec<Paragraph>,
    /// The comments on the slide itself: its `officeooo:annotation`s, as
    /// LibreOffice writes them, or its `office:annotation`s, which it
    /// reads too.
    pub annotations: Vec<crate::PlacedAnnotation>,
}

/// Writes the style of the slides that the presentation skips, among the
/// automatic styles.
pub(crate) fn write_hidden_style(w: &mut Writer) {
    w.start("style:style")
        .attr("style:name", HIDDEN)
        .attr("style:family", "drawing-page");
    w.start("style:drawing-page-properties")
        .attr("presentation:visibility", "hidden")
        .end();
    w.end();
}

/// Writes the slides of a presentation as its `office:presentation`.
pub(crate) fn write_presentation(
    w: &mut Writer,
    slides: &[SlideBody],
    paragraph: &dyn Fn(&mut Writer, &Paragraph),
) {
    w.start("office:presentation");
    for (index, slide) in slides.iter().enumerate() {
        let name = slide.name.clone().unwrap_or_else(|| slide_name(index + 1));
        w.start("draw:page")
            .attr("draw:name", &name)
            .attr("draw:master-page-name", &slide.master);
        if slide.hidden {
            w.attr("draw:style-name", HIDDEN);
        }
        for object in &slide.shapes {
            crate::draw::write_draw_object(w, object, paragraph);
        }
        if !slide.notes.is_empty() {
            w.start("presentation:notes");
            w.start("draw:frame").attr("presentation:class", "notes");
            w.start("draw:text-box");
            for p in &slide.notes {
                paragraph(w, p);
            }
            w.end().end().end();
        }
        for comment in &slide.annotations {
            crate::write::write_placed_annotation(w, "officeooo:annotation", comment);
        }
        w.end();
    }
    w.end();
}

/// Reads the slides of the `office:presentation` of a document, and how
/// many past [`MAX_SLIDES`] were left out. `hidden` says whether an
/// automatic style of a page makes the presentation skip it.
pub(crate) fn read_presentation(
    e: &Element,
    hidden: &dyn Fn(&str) -> bool,
    paragraph: &dyn Fn(&Element) -> Paragraph,
) -> (Vec<SlideBody>, usize) {
    let left_out = e
        .children_named(DRAW, "page")
        .count()
        .saturating_sub(MAX_SLIDES);
    let slides = e
        .children_named(DRAW, "page")
        .take(MAX_SLIDES)
        .map(|page| SlideBody {
            name: page.attr(DRAW, "name").map(str::to_owned),
            master: page
                .attr(DRAW, "master-page-name")
                .unwrap_or_default()
                .to_owned(),
            hidden: page.attr(DRAW, "style-name").is_some_and(hidden),
            shapes: page
                .elements()
                .filter_map(|o| crate::draw::draw_object(o, paragraph))
                .collect(),
            notes: page
                .child(PRESENTATION, "notes")
                .into_iter()
                .flat_map(|notes| notes.children_named(DRAW, "frame"))
                .filter(|f| f.attr(PRESENTATION, "class") == Some("notes"))
                .flat_map(|f| f.children_named(DRAW, "text-box"))
                .flat_map(note_paragraphs)
                .map(paragraph)
                .collect(),
            annotations: crate::read::placed_annotations(page, |c| {
                c.name.is(OFFICEOOO, "annotation") || c.name.is(OFFICE, "annotation")
            }),
        })
        .collect();
    (slides, left_out)
}

/// The paragraphs of the text box of the notes, with those of its lists,
/// which LibreOffice Impress writes for bullets, in order.
fn note_paragraphs(e: &Element) -> Vec<&Element> {
    e.elements()
        .flat_map(|child| {
            if child.name.is(TEXT, "p") || child.name.is(TEXT, "h") {
                vec![child]
            } else if child.name.is(TEXT, "list")
                || child.name.is(TEXT, "list-item")
                || child.name.is(TEXT, "list-header")
            {
                note_paragraphs(child)
            } else {
                Vec::new()
            }
        })
        .collect()
}

/// The names of the automatic styles of pages that make the presentation
/// skip them, among the elements of `office:automatic-styles`.
pub(crate) fn hidden_styles(automatic: &Element) -> HashSet<String> {
    automatic
        .elements()
        .filter(|s| s.name.is(STYLE, "style") && s.attr(STYLE, "family") == Some("drawing-page"))
        .filter(|s| {
            s.child(STYLE, "drawing-page-properties")
                .and_then(|p| p.attr(PRESENTATION, "visibility"))
                == Some("hidden")
        })
        .filter_map(|s| s.attr(STYLE, "name").map(str::to_owned))
        .collect()
}

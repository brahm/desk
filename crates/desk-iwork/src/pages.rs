// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: MPL-2.0

//! A Pages '09 document: its body text, styles, page and
//! information.
//!
//! The body is the text storage of kind `body` that is not part of a
//! section prototype of the template. Paragraphs are `sf:p` elements,
//! nested in sections and layouts, and spans of text inside them carry a
//! character style. Layout hints that Pages saves to open faster, such as
//! `sf:container-hint`, are skipped.

use std::collections::HashMap;

use crate::drawables::{self, AlignmentGuide, Drawable, DrawableKind, Place};
use crate::error::IworkError;
use crate::ns::{KEY, LS, SF, SFA, SL};
use crate::sf::{Ids, Stylesheet};
use crate::text::{Paragraph, read_block};
use crate::xml::{self, Element};

/// The information of the document (Document Inspector).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Metadata {
    /// The title.
    pub title: String,
    /// The authors.
    pub authors: Vec<String>,
    /// The keywords.
    pub keywords: Vec<String>,
    /// The comment.
    pub comment: String,
    /// The copyright notice.
    pub copyright: String,
}

/// The paper and margins, in points.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PageGeometry {
    /// The width of the paper, already turned for landscape.
    pub width: f64,
    /// The height of the paper.
    pub height: f64,
    /// The top margin.
    pub top: f64,
    /// The bottom margin.
    pub bottom: f64,
    /// The left margin.
    pub left: f64,
    /// The right margin.
    pub right: f64,
    /// Whether the pages face each other, as in a book: the left and
    /// right margins are then the inside and outside ones, swapped on left
    /// pages.
    pub facing: bool,
    /// The distance from the top of the paper to the header.
    pub header: f64,
    /// The distance from the bottom of the paper to the footer.
    pub footer: f64,
}

impl Default for PageGeometry {
    /// US Letter with one inch margins, as the blank template.
    fn default() -> Self {
        Self {
            width: 612.0,
            height: 792.0,
            top: 72.0,
            bottom: 72.0,
            left: 72.0,
            right: 72.0,
            facing: false,
            header: 36.0,
            footer: 36.0,
        }
    }
}

/// How the notes of a document show, from the Document Inspector
/// (EST-13, EST-15).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct NoteProperties {
    /// Footnotes (0), endnotes at the end of the document (1) or of each
    /// section (2) (`kSFWPFootnoteKindProperty`).
    pub kind: u8,
    /// Arabic numbers (0), Roman numbers (1) or symbols (2)
    /// (`kSFWPFootnoteFormatProperty`).
    pub format: u8,
    /// Numbered through the document (0), again on each page (1) or in
    /// each section (2) (`kSFWPFootnoteNumberingProperty`).
    pub numbering: u8,
    /// The space between notes, in points, when the document says
    /// (`kSFWPFootnoteGapProperty`).
    pub gap: Option<f64>,
}

/// A comment (`sf:annotation`): what it is on and its text. Pages '09
/// keeps no author, date or replies for a comment.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Annotation {
    /// `sf:target`: the `sfa:ID` of the `sf:annotation-field` around the
    /// text it is on, or of the object or table cell it is on.
    pub target: String,
    /// The text, its paragraphs as lines.
    pub text: String,
}

/// A Pages document.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PagesDocument {
    /// The information.
    pub metadata: Metadata,
    /// The paper and margins.
    pub page: PageGeometry,
    /// The styles of the body.
    pub stylesheet: Stylesheet,
    /// The paragraphs of the body.
    pub body: Vec<Paragraph>,
    /// The headers, by the name Pages gives them, as
    /// `SFWPDefaultOddHeaderIdentifier`, with their paragraphs.
    pub headers: Vec<(String, Vec<Paragraph>)>,
    /// The footers, as the headers.
    pub footers: Vec<(String, Vec<Paragraph>)>,
    /// The footnotes or endnotes, in the order the body refers to them,
    /// each with its paragraphs.
    pub notes: Vec<Vec<Paragraph>>,
    /// How the notes show.
    pub note_properties: NoteProperties,
    /// Whether pages show their headers (Document Inspector).
    pub has_headers: bool,
    /// Whether pages show their footers (Document Inspector).
    pub has_footers: bool,
    /// Whether the page numbers of tables of contents are links ("Make
    /// page numbers links", TOC Inspector), true when the document does
    /// not say.
    pub toc_links: bool,
    /// The kinds of content that the reader skipped, by element name, in
    /// the order first met, with how many of each: what an import cannot
    /// show yet. Besides the elements of the body, `headers`, `footers`
    /// and `drawables` count the headers, footers and floating objects of
    /// the document, which are outside the body.
    pub skipped: Vec<(String, usize)>,
    /// Whether Pages hyphenates words at the ends of lines by itself
    /// (Document Inspector), in the paragraphs that allow it.
    pub auto_hyphenation: bool,
    /// Whether the text runs from top to bottom (Vertical Text of the
    /// Document tab, W071): kept only by the current Pages.
    pub vertical: bool,
    /// Whether the text uses ligatures (Document Inspector, "Use
    /// ligatures"), true when the document does not say.
    pub use_ligatures: bool,
    /// Whether the document was saved in outline view, and what the
    /// outline showed (TXT-14, DOC-16).
    pub outliner: Outliner,
    /// The floating objects, of the pages and of the masters of the
    /// sections, in the order they are saved.
    pub drawables: Vec<Drawable>,
    /// The guides fixed on the pages (OBJ-28).
    pub guides: Vec<AlignmentGuide>,
    /// The objects in the line of the text (`sf:attachment` of kind
    /// `drawable-attachment` or `tabular-attachment`) that the reader reads,
    /// by object ID.
    pub attachments: Vec<(String, Drawable)>,
    /// Whether the document has body text (Document Inspector, "Document
    /// Body"): a page layout document has none.
    pub has_body: bool,
    /// How many pages the document has, by the pages of its sections.
    pub pages: u32,
    /// The comments (`sf:annotations`), on text, objects and table cells.
    pub annotations: Vec<Annotation>,
    /// The files of the package that the document uses, by path, with
    /// their bytes: the pictures of image bullets. Only reading a package
    /// fills them, not parsing an index.
    pub files: Vec<(String, std::sync::Arc<[u8]>)>,
    /// The names that the files of the package had before they were in it, by
    /// their paths in it, some with their folders.
    pub file_names: HashMap<String, String>,
}

impl PagesDocument {
    /// The paths of the files of the package that the document uses.
    pub fn file_paths(&self) -> Vec<String> {
        let mut paths: Vec<String> = self
            .stylesheet
            .list_styles
            .iter()
            .flat_map(|s| s.labels.iter().flatten())
            .filter_map(|l| match l {
                crate::sf::ListLabel::Image(path) => path.clone(),
                _ => None,
            })
            .collect();
        // The pictures and movies of the objects, and the pictures that
        // fill them.
        let mut stack: Vec<&Drawable> = self
            .drawables
            .iter()
            .chain(self.attachments.iter().map(|(_, d)| d))
            .collect();
        while let Some(drawable) = stack.pop() {
            // A picture that fills it (OBJ-42).
            if let Some(crate::sf::Value::TexturedFill { path, .. }) = drawable.style.get("fill") {
                paths.push(path.clone());
            }
            match &drawable.kind {
                DrawableKind::Table(table) => {
                    // The pictures that fill its cells (TAB-22).
                    for look in &table.looks {
                        if let Some(crate::sf::Value::TexturedFill { path, .. }) =
                            look.cell.get("fill")
                        {
                            paths.push(path.clone());
                        }
                    }
                }
                DrawableKind::Chart(chart) => {
                    // The pictures that fill its series and its parts. Desk
                    // draws no texture in 3D.
                    let series = chart.looks.iter().map(|look| &look.style);
                    for (name, value) in series.chain([&drawable.style]).flat_map(|s| &s.0) {
                        if let crate::sf::Value::TexturedFill { path, .. } = value
                            && !name.contains("3D")
                        {
                            paths.push(path.clone());
                        }
                    }
                }
                DrawableKind::Image { path, .. } => paths.push(path.clone()),
                DrawableKind::Media { path, poster, .. } => {
                    paths.push(path.clone());
                    paths.extend(poster.clone());
                }
                DrawableKind::Model { path, .. } => paths.push(path.clone()),
                DrawableKind::Group(objects) => stack.extend(objects),
                _ => {}
            }
        }
        paths.sort();
        paths.dedup();
        paths
    }

    /// The bytes of a file of the package, as [`PagesDocument::files`]
    /// holds them.
    pub fn file(&self, path: &str) -> Option<&std::sync::Arc<[u8]>> {
        self.files
            .iter()
            .find(|(p, _)| p == path)
            .map(|(_, bytes)| bytes)
    }
}

/// A flag of the publication info of a document, as the settings of the
/// Document Inspector are kept.
fn publication_flag(root: &Element, name: &str) -> Option<bool> {
    root.child(SL, "publication-info")
        .and_then(|info| info.child(SL, name))
        .and_then(|p| p.child(SL, "number"))
        .and_then(|n| n.attr(SFA, "number"))
        .map(|n| n.trim() != "0")
}

/// A number of the publication info of a document.
fn publication_number(root: &Element, name: &str) -> Option<f64> {
    root.child(SL, "publication-info")
        .and_then(|info| info.child(SL, name))
        .and_then(|p| p.child(SL, "number"))
        .and_then(|n| n.attr(SFA, "number"))
        .and_then(|n| n.trim().parse().ok())
}

/// The outline view of a document as it was saved (TXT-14, DOC-16).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Outliner {
    /// Whether the document shows as an outline
    /// (`kSFWPShowOutlinerProperty`).
    pub shown: bool,
    /// The deepest level of topics that shows, counted from 0, without
    /// the text under them; none for all of them and their text
    /// (`kSFWPOutlineFilterLevelProperty`, 2147483647 for All).
    pub filter_level: Option<u32>,
    /// How many lines of each paragraph show; none for all of them
    /// (`kSFWPNLinesOutlinerProperty`).
    pub lines: Option<u32>,
    /// Whether objects show in miniature
    /// (`kSFWPOutlinerThumbnailAttachmentsProperty`).
    pub thumbnails: bool,
}

/// The outline view of a document, from its publication info.
fn outliner(root: &Element) -> Outliner {
    // Pages says "all" with the largest 32-bit number.
    let limited = |name: &str| {
        publication_number(root, name)
            .filter(|n| *n >= 0.0 && *n < f64::from(i32::MAX))
            .map(|n| n as u32)
    };
    Outliner {
        shown: publication_flag(root, "kSFWPShowOutlinerProperty").unwrap_or(false),
        filter_level: limited("kSFWPOutlineFilterLevelProperty"),
        lines: limited("kSFWPNLinesOutlinerProperty"),
        thumbnails: publication_flag(root, "kSFWPOutlinerThumbnailAttachmentsProperty")
            .unwrap_or(false),
    }
}

/// Reads a Pages document from the text of its index.
pub fn parse_pages(index: &str) -> Result<PagesDocument, IworkError> {
    let root = xml::parse(index)?;
    if !root.name.is(SL, "document") {
        let kind = if root.name.ns == LS {
            "a Numbers spreadsheet".to_owned()
        } else if root.name.ns == KEY {
            "a Keynote presentation".to_owned()
        } else {
            format!("the element {}", root.name.local)
        };
        return Err(IworkError::WrongType(kind));
    }
    let ids = Ids::new(&root);
    let mut document = PagesDocument {
        has_body: publication_flag(&root, "kSFWPHasBodyProperty").unwrap_or(true),
        pages: root
            .children_named(SL, "drawables")
            .flat_map(|d| d.descendants())
            .filter(|e| e.name.is(SL, "section-drawables"))
            .filter_map(|e| e.attr(SL, "page-count")?.trim().parse::<u32>().ok())
            .fold(0u32, u32::saturating_add),
        metadata: root
            .child(SF, "metadata")
            .map(|m| metadata(&ids, m))
            .unwrap_or_default(),
        page: root
            .child(SL, "slprint-info")
            .map(page_geometry)
            .unwrap_or_default(),
        auto_hyphenation: publication_flag(&root, "kSFWPAutoHyphenationProperty").unwrap_or(false),
        use_ligatures: publication_flag(&root, "kSFWPUseLigaturesProperty").unwrap_or(true),
        outliner: outliner(&root),
        note_properties: NoteProperties {
            kind: publication_number(&root, "kSFWPFootnoteKindProperty").unwrap_or(0.0) as u8,
            format: publication_number(&root, "kSFWPFootnoteFormatProperty").unwrap_or(0.0) as u8,
            numbering: publication_number(&root, "kSFWPFootnoteNumberingProperty").unwrap_or(0.0)
                as u8,
            gap: publication_number(&root, "kSFWPFootnoteGapProperty"),
        },
        has_headers: publication_flag(&root, "kSFWPHasHeadersProperty").unwrap_or(true),
        has_footers: publication_flag(&root, "kSFWPHasFootersProperty").unwrap_or(true),
        toc_links: publication_flag(&root, "kSFWPTOCLinksEnabledProperty").unwrap_or(true),
        ..PagesDocument::default()
    };
    // The comments, which the text, the objects and the cells they are on
    // name.
    document.annotations = root
        .children_named(SF, "annotations")
        .flat_map(|a| a.children_named(SF, "annotation"))
        .map(|a| Annotation {
            target: a.attr(SF, "target").unwrap_or_default().to_owned(),
            text: a
                .descendants()
                .filter(|e| e.name.is(SF, "p"))
                .map(Element::text)
                .collect::<Vec<_>>()
                .join("\n")
                .trim_end()
                .to_owned(),
        })
        .collect();
    document.file_names = (root.descendants())
        .filter(|e| e.name.is(SF, "data"))
        .filter_map(|e| Some((e.attr(SF, "path")?, e.attr(SF, "displayname")?)))
        .map(|(path, name)| (path.to_owned(), name.to_owned()))
        .collect();
    // The floating objects, and those of them the reader cannot read yet.
    let skipped = drawables::read(&ids, &root, &mut document);
    document.skipped.extend(skipped);
    let pages = document
        .drawables
        .iter()
        .filter_map(|d| match d.place {
            Place::Page(p) => Some(p.saturating_add(1)),
            Place::Master { .. } => None,
        })
        .max()
        .unwrap_or(0);
    document.pages = document.pages.max(pages);
    let Some(storage) = root
        .children_named(SF, "text-storage")
        .find(|s| s.attr(SF, "kind") == Some("body"))
    else {
        return Ok(document);
    };
    let sheet = storage
        .child(SF, "stylesheet-ref")
        .and_then(|r| r.attr(SFA, "IDREF"))
        .and_then(|id| ids.get(id))
        .or_else(|| root.child(SL, "stylesheet"));
    if let Some(sheet) = sheet {
        document.stylesheet = Stylesheet::read(&ids, sheet);
    }
    if let Some(body) = storage.child(SF, "text-body") {
        read_block(&ids, &mut document, body, ids.text_guard());
    }
    // The notes, in a text storage of their own inside that of the body.
    // Each ends with a note break; what follows the last is an empty
    // paragraph that Pages keeps there.
    let notes = storage
        .child(SF, "footnotes")
        .and_then(|n| n.child(SF, "text-storage"))
        .and_then(|s| s.child(SF, "text-body"));
    if let Some(notes) = notes {
        let body = std::mem::take(&mut document.body);
        let ends = read_block(&ids, &mut document, notes, ids.text_guard());
        let mut paragraphs = std::mem::replace(&mut document.body, body).into_iter();
        let mut start = 0;
        for end in ends {
            document
                .notes
                .push(paragraphs.by_ref().take(end - start).collect());
            start = end;
        }
    }
    // The headers and footers, each in a text storage of its own, read
    // as the body is.
    for (name, item) in [("headers", "header"), ("footers", "footer")] {
        for part in root.children_named(SF, name) {
            for element in part.children_named(SF, item) {
                let text = element
                    .child(SF, "text-storage")
                    .and_then(|s| s.child(SF, "text-body"));
                let Some(text) = text else {
                    continue;
                };
                let body = std::mem::take(&mut document.body);
                read_block(&ids, &mut document, text, ids.text_guard());
                let paragraphs = std::mem::replace(&mut document.body, body);
                let name_attr = element.attr(SF, "name").unwrap_or_default().to_owned();
                let list = if item == "header" {
                    &mut document.headers
                } else {
                    &mut document.footers
                };
                list.push((name_attr, paragraphs));
            }
        }
    }
    // References left unfollowed, the limit reached, lose what they
    // stand for: the log says so.
    let refused = ids.references_refused() as usize;
    if refused > 0 {
        document.skipped.push(("reference".to_owned(), refused));
    }
    Ok(document)
}

/// The strings of a metadata field, which holds a string or an array.
fn strings(ids: &Ids<'_>, field: &Element) -> Vec<String> {
    let mut out = Vec::new();
    let mut stack: Vec<&Element> = field.elements().collect();
    stack.reverse();
    while let Some(element) = stack.pop() {
        let element = ids.deref(element);
        if element.name.is(SF, "string") {
            if let Some(s) = element.attr(SFA, "string").filter(|s| !s.is_empty()) {
                out.push(s.to_owned());
            }
        } else {
            let mut children: Vec<&Element> = element.elements().collect();
            children.reverse();
            stack.extend(children);
        }
    }
    out
}

fn metadata(ids: &Ids<'_>, element: &Element) -> Metadata {
    let field = |name| {
        element
            .child(SF, name)
            .map(|f| strings(ids, f))
            .unwrap_or_default()
    };
    Metadata {
        title: field("title").join(" "),
        authors: field("authors"),
        keywords: field("keywords"),
        comment: field("comment").join("\n"),
        copyright: field("copyright").join(" "),
    }
}

fn page_geometry(info: &Element) -> PageGeometry {
    let mut page = PageGeometry::default();
    let number = |element: &Element, ns, name| {
        element
            .attr(ns, name)
            .and_then(|v| v.trim().parse::<f64>().ok())
            .filter(|v| v.is_finite() && *v >= 0.0)
    };
    if let Some(width) = number(info, SL, "page-width") {
        page.width = width;
    }
    if let Some(height) = number(info, SL, "page-height") {
        page.height = height;
    }
    if let Some(margins) = info.child(SF, "page-margins") {
        for (field, name) in [
            (&mut page.top, "top"),
            (&mut page.bottom, "bottom"),
            (&mut page.left, "left"),
            (&mut page.right, "right"),
        ] {
            if let Some(value) = number(margins, SF, name) {
                *field = value;
            }
        }
        for (field, name) in [(&mut page.header, "header"), (&mut page.footer, "footer")] {
            if let Some(value) = number(margins, SF, name) {
                *field = value;
            }
        }
        page.facing = margins.attr(SF, "facing-pages") == Some("true");
    }
    page
}

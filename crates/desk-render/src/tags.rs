// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The structure of a tagged PDF (SF-15 AC-10): which heading, paragraph,
//! list, table or figure each thing drawn on the pages is part of, in the
//! order it is read, so that a screen reader reads the PDF as it reads
//! the document.
//!
//! [`Tagging`] says the elements that a paragraph or an object is in. The
//! display list keeps them beside what it draws ([`crate::Item::Tagged`]),
//! the painter marks the content as it draws it, and [`Structure`] puts
//! the elements of all the pages together, so that a paragraph over two
//! pages is one element. What has no element, such as the headers, the
//! footers, the backgrounds and the lines, is marked as an artifact.
//!
//! Cairo writes the elements, but neither the description of a figure,
//! nor the cells that a header is for, nor the language; [`Structure`]
//! adds them to the file, and puts each link in its paragraph.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use desk_layout::CellMark;
use desk_model::{Document, NodeId, Object, ObjectKind, Paragraph, Story, heading_level};

use crate::RenderError;

/// The cells of a table from which their text is not tagged, unless every
/// cell is asked for.
const LARGE_TABLE: u64 = 10_000;

/// An element of the structure of a PDF.
#[derive(Clone, Debug, PartialEq)]
pub struct Element {
    /// Its type, as PDF names it.
    role: &'static str,
    /// Which of its type it is, among those in the same element.
    key: u64,
    /// What it shows, for those who cannot see it.
    description: Option<Arc<str>>,
    /// How many rows and columns the cell of a table spans.
    span: (u32, u32),
    /// Whether the header of a table is of its row, and not of its column.
    of_row: bool,
}

impl Element {
    fn new(role: &'static str, key: u64) -> Self {
        Self {
            role,
            key,
            description: None,
            span: (1, 1),
            of_row: false,
        }
    }

    /// Its type, as PDF names it.
    pub(crate) fn role(&self) -> &'static str {
        self.role
    }
}

/// The elements that something is in, from the outermost.
pub type Path = Arc<[Element]>;

/// The elements `path`, and `element` in the last of them.
fn inside(path: &[Element], element: Element) -> Path {
    path.iter().cloned().chain([element]).collect()
}

/// When something is read on its page: the text of the body, the notes,
/// the objects and the comments follow each other, each part by its own
/// index.
fn order(part: u32, index: usize) -> u32 {
    const PART: u32 = 1 << 30;
    part * PART + (index as u32).min(PART - 1)
}

/// What the elements of the PDF of a document come from.
pub struct Tagging {
    document: Document,
    /// Whether the cells of large tables are tagged too.
    every_cell: bool,
    /// The language of the text, as a BCP 47 tag; empty when not known.
    language: String,
    /// The elements of each paragraph of the body.
    body: Vec<Path>,
    /// The paragraph that each object in a line of text is in.
    places: HashMap<NodeId, NodeId>,
    /// The text box that holds the text of each linked one.
    heads: HashMap<NodeId, NodeId>,
}

/// Where an object is: the elements around it, and its place in the order
/// of reading of its page.
#[derive(Clone, Copy)]
pub(crate) struct Around<'a> {
    pub tagging: &'a Tagging,
    pub path: &'a [Element],
    pub order: u32,
}

impl Tagging {
    /// The elements of `document`, whose text is in `language` when it
    /// does not say its own; with those of the cells of every table, or
    /// but those of tables of `LARGE_TABLE` cells or more.
    pub fn new(document: &Document, language: &str, every_cell: bool) -> Self {
        let own = document.language();
        let mut places = HashMap::new();
        for (object, at) in document.object_marks() {
            places.insert(object, at.paragraph);
        }
        for (object, (story, at)) in document.story_object_marks() {
            if !matches!(story, Story::Margin { .. }) {
                places.insert(object, at.paragraph);
            }
        }
        let mut tagging = Self {
            every_cell,
            language: match own.tag() {
                "" | "und" => language.to_owned(),
                tag => tag.to_owned(),
            },
            body: Vec::new(),
            places,
            heads: document.text_box_heads(),
            document: document.clone(),
        };
        tagging.body = tagging.paragraphs(&[], document.body().iter());
        tagging
    }

    /// The elements of a paragraph of the body, by its index.
    pub(crate) fn body(&self, index: usize) -> Option<Path> {
        self.body.get(index).cloned()
    }

    /// The elements of a line of the body, by its paragraph, and when it
    /// is read.
    pub(crate) fn body_line(&self, paragraph: usize) -> Option<(Path, u32)> {
        Some((self.body(paragraph)?, order(0, paragraph)))
    }

    /// The elements of a paragraph of a note, and when it is read.
    pub(crate) fn note(&self, note: usize, part: usize) -> (Path, u32) {
        let path = [
            Element::new("Note", note as u64),
            Element::new("P", part as u64),
        ];
        (path.into(), order(1, note))
    }

    /// The elements of a paragraph of the column of comments, by the
    /// number of the first of the column, and when it is read.
    pub(crate) fn comment(first: usize, paragraph: usize) -> (Path, u32) {
        let path = [
            Element::new("Sect", first as u64),
            Element::new("P", paragraph as u64),
        ];
        (path.into(), order(3, paragraph))
    }

    /// The elements of paragraphs that follow each other in `path`:
    /// headings by the level of their style, the entries of a table of
    /// contents, the items of lists, each list inside the item above it,
    /// and paragraphs.
    fn paragraphs<'a>(
        &self,
        path: &[Element],
        paragraphs: impl Iterator<Item = &'a Paragraph>,
    ) -> Vec<Path> {
        let paragraphs: Vec<_> = paragraphs.collect();
        let styles = self.document.styles();
        let items = styles.list_items(paragraphs.iter().copied());
        // The lists open: the level of each, and the elements of its last
        // item.
        let mut lists: Vec<(u8, Path)> = Vec::new();
        let mut contents = None;
        let mut out = Vec::new();
        for (index, (paragraph, item)) in paragraphs.into_iter().zip(items).enumerate() {
            let key = index as u64;
            let level = styles
                .get(paragraph.style())
                .and_then(|style| heading_level(style.name()));
            if level.is_some() || item.is_none() {
                lists.clear();
            }
            if paragraph.attrs().toc_entry.flatten().is_none() {
                contents = None;
            } else {
                let first = *contents.get_or_insert(key);
                let table = inside(path, Element::new("TOC", first));
                out.push(inside(&table, Element::new("TOCI", key)));
                continue;
            }
            if let Some(level) = level {
                const HEADINGS: [&str; 6] = ["H1", "H2", "H3", "H4", "H5", "H6"];
                let role = HEADINGS[usize::from(level - 1).min(HEADINGS.len() - 1)];
                out.push(inside(path, Element::new(role, key)));
                continue;
            }
            let Some(item) = item else {
                out.push(inside(path, Element::new("P", key)));
                continue;
            };
            while lists.last().is_some_and(|(level, _)| *level > item.level) {
                lists.pop();
            }
            let list = match lists.last() {
                // The next item of a list open.
                Some((level, last)) if *level == item.level => {
                    last[..last.len() - 1].iter().cloned().collect()
                }
                Some((_, above)) => inside(above, Element::new("L", key)),
                None => inside(path, Element::new("L", key)),
            };
            let entry = inside(&list, Element::new("LI", key));
            if lists.last().is_some_and(|(level, _)| *level == item.level) {
                lists.pop();
            }
            lists.push((item.level, entry.clone()));
            out.push(inside(&entry, Element::new("LBody", key)));
        }
        out
    }
}

impl<'a> Around<'a> {
    /// The elements around an object on a page, the one read at `index`
    /// among them: those of the paragraph that has it in a line, with
    /// which it is read, and none for the others; or nothing for one in a
    /// header or a footer, which is an artifact.
    pub fn on_page(tagging: &'a Tagging, object: &Object, index: u32) -> Option<Self> {
        let floating = Self {
            tagging,
            path: &[],
            order: order(2, index as usize),
        };
        match object.anchor {
            desk_model::Anchor::InText => {
                let paragraph = *tagging.places.get(&object.id)?;
                let Some(index) = tagging.document.body().index_of(paragraph) else {
                    // In a line of a note.
                    return Some(floating);
                };
                let mut path: &[Element] = tagging.body.get(index)?;
                // A paragraph holds figures, and what has paragraphs of its
                // own comes after it.
                if matches!(object.kind, ObjectKind::Table(_)) || object.text_box().is_some() {
                    path = match path {
                        [above @ .., last] if last.role == "P" => above,
                        path => path,
                    };
                }
                Some(Self {
                    tagging,
                    path,
                    order: order(0, index),
                })
            }
            anchor if anchor.is_master() => None,
            _ => Some(floating),
        }
    }

    /// The elements of an object, or none for one that only decorates: a
    /// shape or a line with neither text, nor a title, nor a caption.
    pub fn object(self, object: &Object) -> Option<Path> {
        let described = |text: Option<&str>| {
            text.map(str::trim)
                .filter(|text| !text.is_empty())
                .map(Arc::from)
        };
        let mut key = object.id;
        let (role, description) = match &object.kind {
            ObjectKind::Table(_) => ("Table", None),
            ObjectKind::Equation(equation) => ("Formula", described(equation.latex.as_deref())),
            ObjectKind::Image(_) => ("Figure", described(object.picture.description.as_deref())),
            ObjectKind::Media(media) => ("Figure", described(media.description.as_deref())),
            ObjectKind::Model(model) => ("Figure", described(model.description.as_deref())),
            ObjectKind::Gallery(gallery) => {
                let first = gallery
                    .images
                    .iter()
                    .map(|image| image.description.as_str());
                (
                    "Figure",
                    described(first.into_iter().find(|text| !text.is_empty())),
                )
            }
            ObjectKind::Chart(_) | ObjectKind::Drawing(_) => ("Figure", None),
            _ if object.text_box().is_some_and(|text| {
                text.paragraphs.iter().any(|p| !p.is_empty())
                    || self
                        .tagging
                        .heads
                        .get(&object.id)
                        .is_some_and(|h| *h != object.id)
            }) =>
            {
                // Linked boxes are one element, with the text of the first.
                key = self.tagging.heads.get(&key).copied().unwrap_or(key);
                ("Div", None)
            }
            _ if object.captions.is_some() => ("Figure", None),
            _ => return None,
        };
        let element = Element {
            description,
            ..Element::new(role, key.get())
        };
        Some(inside(self.path, element))
    }

    /// The elements of the paragraphs of the text of an object, with the
    /// paragraphs, for the objects in their lines; none for an object that
    /// is one piece.
    pub fn text(self, object: &Object, path: &[Element]) -> Option<Vec<(NodeId, Path)>> {
        path.last().filter(|element| element.role == "Div")?;
        let head = self.tagging.heads.get(&object.id).copied();
        let head = head.and_then(|id| self.tagging.document.objects().get(id));
        let text = &head.unwrap_or(object).text_box()?.paragraphs;
        let paths = self.tagging.paragraphs(path, text.iter());
        Some(text.iter().map(Paragraph::id).zip(paths).collect())
    }

    /// The elements of the paragraph, of `text`, that has an object in a
    /// line.
    pub fn line(self, object: &Object, text: &'a [(NodeId, Path)]) -> Option<Self> {
        let paragraph = self.tagging.places.get(&object.id)?;
        let (_, path) = text.iter().find(|(id, _)| id == paragraph)?;
        Some(Self { path, ..self })
    }

    /// Whether the cells of a table are elements.
    pub fn cells(self, table: &desk_model::Table) -> bool {
        self.tagging.every_cell || u64::from(table.rows()) * u64::from(table.cols()) < LARGE_TABLE
    }
}

/// The elements of a title or a caption of the object of `path`, by which
/// of them it is.
pub(crate) fn caption(path: &[Element], which: u64) -> Path {
    inside(path, Element::new("Caption", which))
}

/// The elements of a cell of the table of `path`.
pub(crate) fn cell(path: &[Element], table: &desk_model::Table, row: u32, col: u32) -> Path {
    let head = row < table.header_rows();
    let side = col < table.header_cols();
    let line = inside(path, Element::new("TR", u64::from(row)));
    inside(
        &line,
        Element {
            span: table.merge_at(row, col).map_or((1, 1), |merged| {
                (merged.row_end() - merged.row, merged.col_end() - merged.col)
            }),
            of_row: side && !head,
            ..Element::new(if head || side { "TH" } else { "TD" }, u64::from(col))
        },
    )
}

/// The elements of the checkbox, of the stars or of the error in a cell, a
/// figure that a sign or the code of the error describes in any language.
pub(crate) fn mark(cell: &[Element], mark: CellMark) -> Path {
    let sign = match mark {
        CellMark::Checkbox(true) => "☑".into(),
        CellMark::Checkbox(false) => "☐".into(),
        CellMark::Error(error) => error.code().into(),
        CellMark::Stars(stars) => format!("{stars} ★").into(),
    };
    let figure = Element {
        description: Some(sign),
        ..Element::new("Figure", 0)
    };
    inside(cell, figure)
}

/// What is in an element, in the order it is read.
enum Child {
    /// Another element, by its index.
    Element(usize),
    /// Content of a page, by its number.
    Content(usize),
}

struct Node {
    element: Element,
    children: Vec<Child>,
    /// The links in it, by their order in the file.
    links: Vec<usize>,
}

/// The elements of the pages drawn so far.
#[derive(Default)]
pub(crate) struct Structure {
    /// The first is the document.
    nodes: Vec<Node>,
    /// Each element but the first, by the one it is in, its type and its
    /// key.
    known: HashMap<(usize, &'static str, u64), usize>,
    /// The content of the page being drawn: its order, its elements and
    /// its number.
    page: Vec<(u32, Path, usize)>,
    contents: usize,
    links: usize,
}

impl Structure {
    /// The number of a piece of content about to be drawn, with its
    /// elements and its order.
    pub fn content(&mut self, order: u32, path: &Path) -> usize {
        self.contents += 1;
        self.page.push((order, path.clone(), self.contents));
        self.contents
    }

    /// The index of the element of a path, made when it is new.
    fn at(&mut self, path: &[Element]) -> usize {
        if self.nodes.is_empty() {
            self.nodes.push(Node {
                element: Element::new("Document", 0),
                children: Vec::new(),
                links: Vec::new(),
            });
        }
        let mut at = 0;
        for element in path {
            let new = self.nodes.len();
            let index = *self
                .known
                .entry((at, element.role, element.key))
                .or_insert(new);
            if index == new {
                self.nodes.push(Node {
                    element: element.clone(),
                    children: Vec::new(),
                    links: Vec::new(),
                });
                self.nodes[at].children.push(Child::Element(index));
            }
            at = index;
        }
        at
    }

    /// Ends a page: its content is read in its order.
    pub fn end_page(&mut self) {
        let mut page = std::mem::take(&mut self.page);
        page.sort_by_key(|(order, ..)| *order);
        for (_, path, content) in page {
            let at = self.at(&path);
            self.nodes[at].children.push(Child::Content(content));
        }
    }

    /// Notes that the link just written is in the element of a path.
    pub fn link(&mut self, path: Option<&Path>) {
        if let Some(path) = path {
            let at = self.at(path);
            let link = self.links;
            self.nodes[at].links.push(link);
        }
        self.links += 1;
    }

    /// The elements in the order they are written, each before those in
    /// it.
    fn written(&self) -> Vec<&Node> {
        let mut out = Vec::with_capacity(self.nodes.len());
        let mut left: Vec<usize> = if self.nodes.is_empty() {
            vec![]
        } else {
            vec![0]
        };
        while let Some(index) = left.pop() {
            let node = &self.nodes[index];
            out.push(node);
            left.extend(node.children.iter().rev().filter_map(|child| match child {
                Child::Element(index) => Some(*index),
                Child::Content(_) => None,
            }));
        }
        out
    }

    /// Writes the elements, at the end of the last page.
    pub fn write(&self, cr: &cairo::Context) {
        if !self.nodes.is_empty() {
            self.write_node(cr, 0);
        }
    }

    fn write_node(&self, cr: &cairo::Context, index: usize) {
        let node = &self.nodes[index];
        cr.tag_begin(node.element.role, "");
        for child in &node.children {
            match child {
                Child::Element(index) => self.write_node(cr, *index),
                Child::Content(number) => {
                    cr.tag_begin("cairo.content_ref", &format!("ref='{number}'"));
                    cr.tag_end("cairo.content_ref");
                }
            }
        }
        cr.tag_end(node.element.role);
    }

    /// Adds to a file what Cairo does not write: the language, what the
    /// figures show, the spans and the headers of the cells, and the place
    /// of the links.
    pub fn finish(&self, pdf: &[u8], tagging: &Tagging) -> Result<Vec<u8>, RenderError> {
        let mut file = lopdf::Document::load_mem(pdf).map_err(failed)?;
        let catalog = file.catalog_mut().map_err(failed)?;
        if !tagging.language.is_empty() {
            let language = lopdf::Object::string_literal(tagging.language.as_str());
            catalog.set("Lang", language);
        }
        if let Ok(root) = catalog
            .get(b"StructTreeRoot")
            .and_then(lopdf::Object::as_reference)
        {
            // Cairo does not say that a file with artifacts is tagged.
            let marks = lopdf::Dictionary::from_iter([("Marked", true.into())]);
            catalog.set("MarkInfo", marks);
            self.complete(&mut file, root).map_err(failed)?;
        }
        let mut out = Vec::new();
        file.save_modern(&mut out)
            .map_err(|e| RenderError::Tags(e.to_string()))?;
        Ok(out)
    }

    fn complete(&self, file: &mut lopdf::Document, root: lopdf::ObjectId) -> lopdf::Result<()> {
        // The links are written with their pages, before the document.
        let (links, tops): (Vec<_>, Vec<_>) = kids(file, root)
            .into_iter()
            .partition(|id| is(file, *id, b"Link"));
        let mut left: Vec<lopdf::ObjectId> = tops.iter().rev().copied().collect();
        let mut placed = HashSet::new();
        for node in self.written() {
            let Some(id) = left.pop() else { break };
            left.extend(kids(file, id).into_iter().rev());
            let own: Vec<_> = node.links.iter().filter_map(|l| links.get(*l)).collect();
            for link in &own {
                file.get_dictionary_mut(**link)?.set("P", id);
                placed.insert(**link);
            }
            let element = &node.element;
            let dictionary = file.get_dictionary_mut(id)?;
            if let Some(description) = &element.description {
                dictionary.set("Alt", lopdf::text_string(description));
            }
            let mut table = lopdf::Dictionary::new();
            if element.role == "TH" {
                let scope: &[u8] = if element.of_row { b"Row" } else { b"Column" };
                table.set("Scope", lopdf::Object::Name(scope.to_vec()));
            }
            for (name, span) in [("RowSpan", element.span.0), ("ColSpan", element.span.1)] {
                if span > 1 {
                    table.set(name, i64::from(span));
                }
            }
            if !table.is_empty() {
                table.set("O", lopdf::Object::Name(b"Table".to_vec()));
                dictionary.set("A", table);
            }
            if !own.is_empty() {
                let mut inner = match dictionary.get(b"K") {
                    Ok(lopdf::Object::Array(inner)) => inner.clone(),
                    Ok(one) => vec![one.clone()],
                    Err(_) => Vec::new(),
                };
                inner.extend(own.into_iter().map(|link| (*link).into()));
                dictionary.set("K", inner);
            }
        }
        let rest: Vec<lopdf::Object> = links
            .into_iter()
            .filter(|link| !placed.contains(link))
            .chain(tops)
            .map(Into::into)
            .collect();
        file.get_dictionary_mut(root)?.set("K", rest);
        Ok(())
    }
}

fn failed(error: lopdf::Error) -> RenderError {
    RenderError::Tags(error.to_string())
}

/// The elements in an element of a file, or in the root of them all.
fn kids(file: &lopdf::Document, id: lopdf::ObjectId) -> Vec<lopdf::ObjectId> {
    let inner = match file.get_dictionary(id).and_then(|d| d.get(b"K")) {
        Ok(lopdf::Object::Array(inner)) => inner.as_slice(),
        Ok(one) => std::slice::from_ref(one),
        Err(_) => &[],
    };
    inner
        .iter()
        .filter_map(|one| one.as_reference().ok())
        .filter(|id| file.get_dictionary(*id).is_ok_and(|d| d.has(b"S")))
        .collect()
}

fn is(file: &lopdf::Document, id: lopdf::ObjectId, role: &[u8]) -> bool {
    file.get_dictionary(id)
        .and_then(|d| d.get(b"S"))
        .and_then(lopdf::Object::as_name)
        .is_ok_and(|name| name == role)
}

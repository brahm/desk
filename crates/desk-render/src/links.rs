// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The links of a page in a PDF (W173, B-315): those of the text, of the
//! body, the notes, the headers and the footers, and of the objects; and
//! those of the objects themselves.

use std::collections::HashMap;
use std::sync::Arc;

use desk_layout::{CellLayout, DocumentLayout, PlacedLine, PlacedObject};
use desk_model::table::Content;
use desk_model::{Document, NodeId, ObjectKind, Paragraph, Table};

use crate::display::{LinkTarget, PageLink};
use crate::tags::{self, Around, Path, Tagging};

/// What the links of the pages come from.
#[derive(Clone, Copy)]
pub struct Links<'a> {
    /// The document that the pages are of.
    pub document: &'a Document,
    /// Where a link on a page, from 0, goes in the PDF; none for one that
    /// a PDF does not have.
    pub target: &'a dyn Fn(usize, &str) -> Option<LinkTarget>,
}

/// Where a point of an object is on the page, as what holds it is turned
/// and flipped.
type ToPage<'a> = &'a dyn Fn((f32, f32)) -> (f32, f32);

/// The links of a page, by its index, each with its elements in a tagged
/// PDF. One over another comes after it. `heads` has the first of the
/// boxes that each linked text box goes on from.
pub(crate) fn page_links(
    layout: &DocumentLayout,
    index: usize,
    links: Links,
    heads: &HashMap<NodeId, NodeId>,
    tagging: Option<&Tagging>,
) -> Vec<PageLink> {
    let document = links.document;
    let page = &layout.pages[index];
    let mut found = Found {
        links,
        heads,
        page: index,
        out: Vec::new(),
    };
    let still: ToPage = &|at| at;
    let body = document.body();
    for line in &page.lines {
        let path = tagging.and_then(|t| t.body(line.paragraph));
        found.line(line, body.get(line.paragraph), path.as_ref(), still);
    }
    for (line, place) in page.margin_lines.iter().zip(&page.margin_places) {
        let (_, section) = desk_layout::margin_of_page(layout, index, place.kind);
        let margins = document.section_headers_footers(section);
        found.line(line, margins.get(*place).get(line.paragraph), None, still);
    }
    for (line, &part) in page.note_lines.iter().zip(&page.note_parts) {
        let note = layout.notes.get(line.paragraph);
        let note = note.and_then(|id| document.notes().get(*id));
        let path = tagging.map(|t| t.note(line.paragraph, part).0);
        let paragraph = note.and_then(|note| note.paragraphs.get(part));
        found.line(line, paragraph, path.as_ref(), still);
    }
    for placed in &page.objects {
        let around = tagging.and_then(|t| Around::on_page(t, &placed.object, 0));
        found.object(placed, around, still);
    }
    found.out
}

/// The sides of a box: left, top, right and bottom.
pub type Sides = (f32, f32, f32, f32);

/// The links in the part of a paragraph on a line, each with its box.
fn line_links<'a>(
    line: &PlacedLine,
    paragraph: Option<&'a Paragraph>,
) -> impl Iterator<Item = (&'a str, Sides)> {
    let mut end = 0;
    (paragraph.into_iter().flat_map(Paragraph::runs)).filter_map(move |run| {
        let start = end;
        end += run.len();
        let link = run.attrs.link.as_ref()?.as_deref()?;
        let from = start.max(line.line.range.start);
        let to = end.min(line.line.range.end);
        (from < to).then(|| (link, line_box(line, from, to)))
    })
}

/// The links of a cell with their boxes from the top left corner of the
/// table: that of the whole cell, or those in its text (B-317).
pub fn cell_links(table: &Table, cell: &CellLayout) -> Vec<(Arc<str>, Sides)> {
    if let Some(link) = &cell.link {
        let whole = |line: &PlacedLine| line_box(line, line.line.range.start, line.line.range.end);
        return (cell.lines.iter())
            .map(|line| (link.clone(), whole(line)))
            .collect();
    }
    let Content::Text(text) = &table.cell(cell.row, cell.col).content else {
        return Vec::new();
    };
    if text.is_plain() {
        return Vec::new();
    }
    let paragraphs = text.paragraphs();
    (cell.lines.iter())
        .flat_map(|line| line_links(line, paragraphs.get(line.paragraph)))
        .map(|(link, rect)| (link.into(), rect))
        .collect()
}

/// The box of the text of a line from one offset to another.
fn line_box(line: &PlacedLine, from: usize, to: usize) -> Sides {
    let x = [from, to].map(|at| line.origin.0 + line.line.caret_x(at));
    (x[0].min(x[1]), line.top(), x[0].max(x[1]), line.bottom())
}

/// The links found on a page so far.
struct Found<'a> {
    links: Links<'a>,
    heads: &'a HashMap<NodeId, NodeId>,
    page: usize,
    out: Vec<PageLink>,
}

impl Found<'_> {
    /// Adds a link over a box, left, top, right and bottom, of what
    /// `to_page` puts on the page: the upright box that holds it.
    fn add(
        &mut self,
        link: &str,
        (x0, y0, x1, y1): (f32, f32, f32, f32),
        path: Option<&Path>,
        to_page: ToPage,
    ) {
        let Some(target) = (self.links.target)(self.page, link) else {
            return;
        };
        let corners = [(x0, y0), (x1, y0), (x0, y1), (x1, y1)].map(to_page);
        let edge = |of: fn(&(f32, f32)) -> f32, pick: fn(f32, f32) -> f32| {
            corners.iter().map(of).reduce(pick).unwrap_or_default()
        };
        let (left, top) = (edge(|c| c.0, f32::min), edge(|c| c.1, f32::min));
        let (right, bottom) = (edge(|c| c.0, f32::max), edge(|c| c.1, f32::max));
        self.out.push(PageLink {
            rect: (left, top, right - left, bottom - top),
            target,
            path: path.cloned(),
        });
    }

    /// Adds the links of a line of a paragraph.
    fn line(
        &mut self,
        line: &PlacedLine,
        paragraph: Option<&Paragraph>,
        path: Option<&Path>,
        to_page: ToPage,
    ) {
        for (link, rect) in line_links(line, paragraph) {
            self.add(link, line.on_page(rect), path, to_page);
        }
    }

    /// Adds the link of an object and those of what it holds, as
    /// `object_item` draws them.
    fn object(&mut self, placed: &PlacedObject, around: Option<Around>, to_page: ToPage) {
        let object = &placed.object;
        let path = around.and_then(|around| around.object(object));
        let path = path.as_ref();
        let (x, y) = (placed.x, placed.y);
        let (right, bottom) = (x + placed.width, y + placed.height);
        let turned: ToPage = &|(px, py)| to_page(placed.to_page(px - x, py - y));
        if let Some(link) = &object.link {
            self.add(link, (x, y, right, bottom), path, turned);
        }
        for title in [true, false] {
            let lines = if title {
                &placed.title
            } else {
                &placed.caption
            };
            let text = object.shown_caption(title);
            let path = path.map(|path| tags::caption(path, u64::from(!title)));
            for line in lines {
                let paragraph = text.and_then(|text| text.paragraphs.get(line.paragraph));
                self.line(line, paragraph, path.as_ref(), to_page);
            }
        }
        match &object.kind {
            ObjectKind::Group(_) if object.flip_horizontal || object.flip_vertical => {
                let mut upright = placed.clone();
                upright.object.rotation = 0;
                for member in upright.members() {
                    self.object(&member, around, turned);
                }
            }
            ObjectKind::Group(_) => {
                for child in &placed.children {
                    self.object(child, around, turned);
                }
            }
            ObjectKind::Table(table) => {
                let Some(laid) = &placed.table else { return };
                let cells = path.filter(|_| around.is_some_and(|around| around.cells(table)));
                for cell in &laid.cells {
                    let path = cells.map(|path| tags::cell(path, table, cell.row, cell.col));
                    let (cx, cy, cw, ch) = cell.rect;
                    for (link, (left, top, right, bottom)) in cell_links(table, cell) {
                        // What does not fit in the cell does not show.
                        let rect = (
                            x + left.max(cx),
                            y + top.max(cy),
                            x + right.min(cx + cw),
                            y + bottom.min(cy + ch),
                        );
                        if rect.0 < rect.2 && rect.1 < rect.3 {
                            self.add(&link, rect, path.as_ref(), turned);
                        }
                    }
                    for (id, _) in &cell.objects {
                        let inline = placed.inline.iter().find(|o| o.object.id == *id);
                        if let Some(inline) = inline {
                            let around = around.zip(path.as_deref());
                            let around = around.map(|(a, path)| Around { path, ..a });
                            self.object(inline, around, turned);
                        }
                    }
                }
            }
            _ => {
                // The text of linked boxes is all in the first.
                let head = self.heads.get(&object.id);
                let head = head.and_then(|id| self.links.document.objects().get(*id));
                let Some(text) = head.unwrap_or(object).text_box() else {
                    return;
                };
                let paths = around
                    .zip(path)
                    .and_then(|(around, path)| around.text(object, path));
                for line in placed.lines.iter().filter(|line| placed.shows_line(line)) {
                    let path = paths.as_ref().and_then(|paths| paths.get(line.paragraph));
                    let paragraph = text.paragraphs.get(line.paragraph);
                    self.line(line, paragraph, path.map(|(_, path)| path), turned);
                }
                for inline in &placed.inline {
                    if placed.shows_inline(inline) {
                        let around = around
                            .zip(paths.as_deref())
                            .and_then(|(a, text)| a.line(&inline.object, text));
                        self.object(inline, around, turned);
                    }
                }
            }
        }
    }
}

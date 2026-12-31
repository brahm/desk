// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The sheets that print and export as PDF (W034, W173, EXP-03 to EXP-05):
//! the pages of a laid out document, with or without the backgrounds of
//! their sections, with the marks of tracked changes as the view of
//! markup shows them, and, when the comments print, each page made
//! smaller at the right of a column that lists its comments, numbered as
//! the marks in the margin beside their text, as Pages 15.4 prints them
//! (B-077, B-097, EXP-04).
//!
//! The marks and the comments are worked out by the window, which knows
//! where each change and comment is on the pages; this module only draws
//! them, so that print and PDF come out the same.

use std::sync::Arc;

use desk_layout::{DocumentLayout, Turn};
use desk_model::{CharFormat, FontWeight, Length, PageSetup, ParaFormat, Rgba};
use desk_text::{ParagraphText, TextSystem};

use crate::display::{DisplayList, Item, LinkTarget, PageLink};
use crate::links::{Links, page_links};
use crate::tags::Tagging;

/// What prints besides the pages, as the print dialog and the PDF export
/// of Pages 15.4 offer it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PrintOptions {
    /// Whether the backgrounds of the sections print: Print page
    /// backgrounds, on by default.
    pub backgrounds: bool,
    /// Whether the comments print beside the pages: Print comments, or
    /// Include comments of the PDF export (EXP-04, B-077).
    pub comments: bool,
}

impl Default for PrintOptions {
    fn default() -> Self {
        Self {
            backgrounds: true,
            comments: false,
        }
    }
}

/// What a tracked change did to what its mark is on (W148, REV-04).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MarkKind {
    /// Text added: a line under it.
    Added,
    /// Text deleted: a line through it.
    Deleted,
    /// Text whose formatting changed: a dashed line under it.
    Formatted,
    /// An object moved or resized: a dashed frame around it (REV-01).
    Moved,
    /// A cell changed: a triangle in its top right corner (REV-05).
    Cell,
}

/// A piece of a page that a mark is on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PrintedPlace {
    /// The page, from 0.
    pub page: usize,
    /// Its left, top, right and bottom, in points, as its line is laid out.
    pub rect: (f32, f32, f32, f32),
    /// How that line is turned on the page (D-243).
    pub turn: Option<Turn>,
}

impl PrintedPlace {
    /// What is drawn over it, turned as its line is.
    fn turned(&self, item: Item) -> Item {
        match self.turn {
            Some(turn) => Item::Group {
                transform: turn.matrix(),
                opacity: 1.0,
                items: vec![item],
            },
            None => item,
        }
    }
}

/// The mark of a tracked change on a page.
#[derive(Clone, Debug, PartialEq)]
pub struct PrintedMark {
    /// What it marks.
    pub place: PrintedPlace,
    /// What the change did.
    pub kind: MarkKind,
    /// The colour of its author.
    pub color: Rgba,
}

/// A change bar in the margin, beside a line with tracked changes.
#[derive(Clone, Debug, PartialEq)]
pub struct PrintedBar {
    /// The page, from 0.
    pub page: usize,
    /// Where it is across the page, in points.
    pub x: f32,
    /// The top and bottom of the line.
    pub y: (f32, f32),
    /// Whether the line only changed its formatting, which makes it
    /// lighter.
    pub light: bool,
}

/// A comment, with where its text starts and the replies of its thread.
#[derive(Clone, Debug, PartialEq)]
pub struct PrintedComment {
    /// The page its text starts on, from 0, where the column lists it.
    pub page: usize,
    /// The text under it, tinted in the colour of its author. The first is
    /// where its text starts.
    pub places: Vec<PrintedPlace>,
    /// The colour of its author: its ink, for the number and the line
    /// under the heading.
    pub color: Rgba,
    /// The tint of the text under it.
    pub highlight: Rgba,
    /// Who wrote it, as the column writes it.
    pub heading: String,
    /// When, as the column writes it on the line under, or empty.
    pub date: String,
    /// Its text.
    pub text: String,
    /// The replies, each who wrote it, when and its text.
    pub replies: Vec<(String, String, String)>,
}

/// A link of an entry of a table of contents, as the PDF keeps it (W173).
#[derive(Clone, Debug, PartialEq)]
pub struct PrintedLink {
    /// The page, from 0.
    pub page: usize,
    /// The paragraph of the body, by its index.
    pub paragraph: usize,
    /// The left, top, right and bottom of the text that links, in
    /// points.
    pub rect: (f32, f32, f32, f32),
    /// Where it goes.
    pub target: LinkTarget,
}

/// A place that links go to: a bookmark, a heading listed by a table of
/// contents, or the top of a page (W173).
#[derive(Clone, Debug, PartialEq)]
pub struct PrintedDestination {
    /// The page, from 0.
    pub page: usize,
    /// Its name, which links name.
    pub name: String,
    /// Its left and top on the page, in points.
    pub at: (f32, f32),
}

/// An entry of the outline of a PDF, which its viewers show beside the
/// pages: an entry of the table of contents (W173).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OutlineEntry {
    /// What it reads.
    pub title: String,
    /// Its level, from 0 for the first level of the table.
    pub level: usize,
    /// The destination it goes to.
    pub destination: String,
}

/// The marks and comments of a document as its pages show them, and
/// its links.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Printed {
    /// The marks of tracked changes; none in the Final view.
    pub marks: Vec<PrintedMark>,
    /// The change bars.
    pub bars: Vec<PrintedBar>,
    /// The comments, in the order of the document.
    pub comments: Vec<PrintedComment>,
    /// The links of the tables of contents.
    pub links: Vec<PrintedLink>,
    /// The places that links go to.
    pub destinations: Vec<PrintedDestination>,
    /// The outline of a PDF of the pages.
    pub outline: Vec<OutlineEntry>,
}

/// How much smaller each page prints beside the column of comments, as
/// Pages 15.4 makes it (B-097).
const PAGE_SCALE: f32 = 0.6805;
/// The margin around the column and the page, and between them.
const COLUMN_MARGIN: f32 = 18.0;
/// How far from the top of the sheet the column starts.
const COLUMN_TOP: f32 = 25.4;
/// How far the text of a comment is indented, past its number.
const COLUMN_INDENT: f32 = 9.67;
/// How much wider the indent is for each digit of a number past the
/// first, as a digit of the column in bold is about as wide.
const DIGIT_WIDTH: f32 = 4.5;
/// The size of the text of the column.
const COLUMN_SIZE: i32 = 8;
/// The size of the date of a comment.
const DATE_SIZE: i32 = 7;
/// How far before the margin of the page the number of a comment ends,
/// in points of the page.
const NUMBER_GAP: f32 = 20.0;
/// The room a number takes in the margin, in points of the page.
const NUMBER_ROOM: f32 = 16.0;
/// The font of the column, which the metric-compatible fonts of GNOME
/// have.
const COLUMN_FONT: &str = "Liberation Sans";

/// The sheets that print: one for each page, and after a page more
/// sheets when its comments do not fit beside it.
pub fn sheets(
    layout: &DocumentLayout,
    printed: &Printed,
    options: PrintOptions,
    system: &mut TextSystem,
) -> Vec<DisplayList> {
    paged_sheets(layout, printed, options, None, None, system)
        .into_iter()
        .map(|(_, sheet)| sheet)
        .collect()
}

/// The sheets that print, as [`sheets`] makes them, each with the page it
/// is of, from 0, and with the elements of a tagged PDF when given what
/// they come from (SF-15 AC-10) and its links when given where they go.
pub fn paged_sheets(
    layout: &DocumentLayout,
    printed: &Printed,
    options: PrintOptions,
    tagging: Option<&Tagging>,
    links: Option<Links>,
    system: &mut TextSystem,
) -> Vec<(usize, DisplayList)> {
    let heads = links.map(|links| links.document.text_box_heads());
    let mut out = Vec::with_capacity(layout.pages.len());
    let mut number = 0;
    // When the comments print, every page is made smaller, those with no
    // comments too, as in Pages 15.4 (B-097).
    let beside = options.comments && !printed.comments.is_empty();
    for (index, page) in layout.pages.iter().enumerate() {
        let mut list = if options.backgrounds || page.background.is_none() {
            DisplayList::laid_out(layout, page, tagging)
        } else {
            let mut bare = page.clone();
            bare.background = None;
            DisplayList::laid_out(layout, &bare, tagging)
        };
        // The marks and links are where the text was laid out, and a page
        // of vertical text turns with them (W071).
        add_marks(&mut list, index, printed);
        add_links(&mut list, index, printed, tagging);
        if let Some((links, heads)) = links.zip(heads.as_ref()) {
            let links = page_links(layout, index, links, heads, tagging);
            list.links.extend(links);
        }
        if layout.setup.turns_text() {
            list.turn();
        }
        let comments: Vec<&PrintedComment> = if options.comments {
            printed
                .comments
                .iter()
                .filter(|c| c.page == index)
                .collect()
        } else {
            Vec::new()
        };
        if !beside {
            out.push((index, list));
            continue;
        }
        let first = number + 1;
        number += comments.len();
        // The left margin of this page, the outside one on a left page of
        // facing pages.
        let margin = page.margins.0;
        let sheets = beside_comments(list, &comments, first, margin, tagging.is_some(), system);
        out.extend(sheets.into_iter().map(|sheet| (index, sheet)));
    }
    out
}

/// Adds the links of a page and the places on it that links go to.
fn add_links(list: &mut DisplayList, page: usize, printed: &Printed, tagging: Option<&Tagging>) {
    for link in printed.links.iter().filter(|l| l.page == page) {
        let (x0, y0, x1, y1) = link.rect;
        list.links.push(PageLink {
            rect: (x0, y0, x1 - x0, y1 - y0),
            target: link.target.clone(),
            path: tagging.and_then(|tagging| tagging.body(link.paragraph)),
        });
    }
    for destination in printed.destinations.iter().filter(|d| d.page == page) {
        list.destinations
            .push((destination.name.clone(), destination.at));
    }
}

/// Adds the marks of the tracked changes of a page and the tint of the
/// text under its comments, over what it draws.
fn add_marks(list: &mut DisplayList, page: usize, printed: &Printed) {
    for comment in printed.comments.iter() {
        for place in comment.places.iter().filter(|place| place.page == page) {
            let (x0, y0, x1, y1) = place.rect;
            list.items.push(place.turned(Item::Rect {
                x: x0,
                y: y0,
                width: x1 - x0,
                height: y1 - y0,
                color: Rgba {
                    a: 110,
                    ..comment.highlight
                },
            }));
        }
    }
    for bar in printed.bars.iter().filter(|b| b.page == page) {
        let alpha = if bar.light { 77 } else { 179 };
        list.items.push(Item::Stroke {
            points: vec![(bar.x, bar.y.0), (bar.x, bar.y.1)],
            closed: false,
            width: 2.0,
            color: Rgba {
                r: 102,
                g: 102,
                b: 102,
                a: alpha,
            },
            dashes: Vec::new(),
        });
    }
    for mark in printed.marks.iter().filter(|m| m.place.page == page) {
        let (x0, y0, x1, y1) = mark.place.rect;
        let line = |y: f32, dashes: Vec<f32>| Item::Stroke {
            points: vec![(x0, y), (x1, y)],
            closed: false,
            width: 1.0,
            color: mark.color,
            dashes,
        };
        let item = match mark.kind {
            MarkKind::Added => line(y1 - (y1 - y0) * 0.12, Vec::new()),
            MarkKind::Formatted => line(y1 - (y1 - y0) * 0.12, vec![3.0, 3.0]),
            MarkKind::Deleted => line((y0 + y1) / 2.0, Vec::new()),
            MarkKind::Moved => Item::Stroke {
                points: vec![
                    (x0 - 2.0, y0 - 2.0),
                    (x1 + 2.0, y0 - 2.0),
                    (x1 + 2.0, y1 + 2.0),
                    (x0 - 2.0, y1 + 2.0),
                ],
                closed: true,
                width: 1.0,
                color: mark.color,
                dashes: vec![3.0, 3.0],
            },
            MarkKind::Cell => {
                let side = (x1 - x0).min(y1 - y0).min(8.0);
                Item::Path {
                    path: vec![
                        crate::PathOp::Move(x1 - side, y0),
                        crate::PathOp::Line(x1, y0),
                        crate::PathOp::Line(x1, y0 + side),
                        crate::PathOp::Close,
                    ],
                    fill: Some(crate::Paint::Color(mark.color)),
                    stroke: None,
                }
            }
        };
        list.items.push(mark.place.turned(item));
    }
}

/// A page made smaller at the right of a sheet of its size, in the middle
/// of its height, with a column at the left that lists its comments from
/// `first`, the number of the first, and each comment numbered in the
/// margin of the page, `margin` from its left, beside the line where its
/// text starts, as Pages 15.4 prints them (B-097): the sheet, and the
/// sheets of the column that did not fit.
fn beside_comments(
    page: DisplayList,
    comments: &[&PrintedComment],
    first: usize,
    margin: f32,
    tagged: bool,
    system: &mut TextSystem,
) -> Vec<DisplayList> {
    let (width, height) = (page.width, page.height);
    let scale = PAGE_SCALE;
    let left = (width - COLUMN_MARGIN - width * scale).max(0.0);
    let top = (height - height * scale) / 2.0;
    let mut items = vec![Item::Group {
        transform: [scale, 0.0, 0.0, scale, left, top],
        opacity: 1.0,
        items: page.items,
    }];
    let mut links: Vec<_> = page
        .links
        .into_iter()
        .map(|link| {
            let (x, y, w, h) = link.rect;
            PageLink {
                rect: (left + x * scale, top + y * scale, w * scale, h * scale),
                ..link
            }
        })
        .collect();
    let mut destinations: Vec<_> = page
        .destinations
        .into_iter()
        .map(|(name, (x, y))| (name, (left + x * scale, top + y * scale)))
        .collect();
    // The edge of the page made smaller, so that the column does not
    // seem part of it.
    let (right, bottom) = (left + width * scale, top + height * scale);
    items.push(Item::Stroke {
        points: vec![(left, top), (right, top), (right, bottom), (left, bottom)],
        closed: true,
        width: 0.5,
        color: Rgba {
            r: 154,
            g: 153,
            b: 150,
            a: 255,
        },
        dashes: Vec::new(),
    });
    // The number of each comment, in the margin beside the line where its
    // text starts, those of one line side by side toward the edge; on a
    // page of vertical text, over its start (W071).
    let mut placed: Vec<f32> = Vec::new();
    for (n, comment) in comments.iter().enumerate() {
        let Some(&PrintedPlace { rect, turn, .. }) = comment.places.first() else {
            continue;
        };
        let (x0, y0, _, y1) = rect;
        let label = (first + n).to_string();
        let (x, y) = if page.vertical {
            let (x, y) = (width - y0, x0);
            (left + x * scale, top + y * scale)
        } else {
            let middle = (y0 + y1) / 2.0;
            let middle = turn.map_or(middle, |turn| turn.on_page(x0, middle).1);
            let before = placed.iter().filter(|y| (*y - middle).abs() < 4.0).count();
            placed.push(middle);
            // Inside the page, however narrow its margin.
            let end = (margin - NUMBER_GAP).max(NUMBER_ROOM) - NUMBER_ROOM * before as f32;
            (left + end.max(NUMBER_ROOM) * scale, top + middle * scale)
        };
        items.extend(number_label(
            &label,
            comment.color,
            (x, y),
            page.vertical,
            system,
        ));
    }
    // The column, laid out on pages of its own size.
    // At least room for a few words, which on paper too narrow for both
    // may run over the page.
    let column = (left - COLUMN_MARGIN).max(COLUMN_MARGIN * 3.0);
    let texts = column_texts(comments, first);
    let setup = PageSetup {
        width: Length::from_pt(f64::from(column)),
        height: Length::from_pt(f64::from(height)),
        margin_top: Length::from_pt(f64::from(COLUMN_TOP)),
        margin_bottom: Length::from_pt(f64::from(COLUMN_MARGIN)),
        margin_left: Length::from_pt(f64::from(COLUMN_MARGIN)),
        margin_right: Length::ZERO,
        headers: false,
        ..PageSetup::default()
    };
    let laid = desk_layout::paginate_texts(setup, &texts, system);
    let mut sheets = Vec::with_capacity(laid.pages.len());
    for (i, column) in laid.pages.iter().enumerate() {
        let mut list = DisplayList::default();
        // The comments are read after the page.
        let path = |paragraph| tagged.then(|| Tagging::comment(first, paragraph));
        let lines = column.lines.iter().map(|line| (line, path(line.paragraph)));
        list.lines(lines);
        let (mut sheet, links, destinations) = if i == 0 {
            (
                std::mem::take(&mut items),
                std::mem::take(&mut links),
                std::mem::take(&mut destinations),
            )
        } else {
            (Vec::new(), Vec::new(), Vec::new())
        };
        sheet.push(Item::Group {
            transform: [1.0, 0.0, 0.0, 1.0, 0.0, 0.0],
            opacity: 1.0,
            items: list.items,
        });
        sheets.push(DisplayList {
            width,
            height,
            items: sheet,
            links,
            destinations,
            vertical: false,
        });
    }
    if sheets.is_empty() {
        sheets.push(DisplayList {
            width,
            height,
            items,
            links,
            destinations,
            vertical: false,
        });
    }
    sheets
}

/// The paragraphs of the column, as Pages 15.4 prints them: for each
/// comment its number and who wrote it in bold, the date under, and its
/// text, indented past the number; then its replies, each the same.
fn column_texts(comments: &[&PrintedComment], first: usize) -> Vec<ParagraphText> {
    let plain = column_format(false, Rgba::BLACK);
    let gray = Rgba {
        r: 94,
        g: 92,
        b: 100,
        a: 255,
    };
    let date = CharFormat {
        font_size: Length::from_points(DATE_SIZE),
        ..column_format(false, gray)
    };
    let paragraph = |space_before: f32, indent: f32, first_line: f32| ParaFormat {
        space_before: Length::from_pt(f64::from(space_before)),
        left_indent: Length::from_pt(f64::from(indent)),
        first_line_indent: Length::from_pt(f64::from(first_line)),
        tab_stops: desk_model::TabStops::new([desk_model::TabStop::left(Length::from_pt(
            f64::from(indent),
        ))]),
        ..ParaFormat::default()
    };
    let mut texts = Vec::new();
    let entry = |texts: &mut Vec<ParagraphText>,
                 number: Option<String>,
                 space: f32,
                 (author, when, text): (&str, &str, &str),
                 color: Rgba,
                 indent: f32| {
        let bold = column_format(true, Rgba::BLACK);
        let mut runs = Vec::new();
        if let Some(number) = &number {
            runs.push((number.as_str(), column_format(true, color)));
        }
        runs.push((author, bold));
        let start = number.is_some();
        texts.push(ParagraphText::from_runs(
            paragraph(space, indent, if start { -indent } else { 0.0 }),
            plain.clone(),
            runs,
        ));
        if !when.is_empty() {
            texts.push(ParagraphText::from_runs(
                paragraph(2.0, indent, 0.0),
                date.clone(),
                [(when, date.clone())],
            ));
        }
        if !text.is_empty() {
            texts.push(ParagraphText::from_runs(
                paragraph(1.5, indent, 0.0),
                plain.clone(),
                [(text, plain.clone())],
            ));
        }
    };
    for (n, comment) in comments.iter().enumerate() {
        let number = (first + n).to_string();
        // Past the widest number, so that 10 lines up as 9 does.
        let indent = COLUMN_INDENT + DIGIT_WIDTH * (number.len() - 1) as f32;
        entry(
            &mut texts,
            Some(format!("{number}.\t")),
            if n == 0 { 0.0 } else { 9.0 },
            (&comment.heading, &comment.date, &comment.text),
            comment.color,
            indent,
        );
        for (author, when, text) in &comment.replies {
            entry(&mut texts, None, 4.0, (author, when, text), gray, indent);
        }
    }
    texts
}

/// The format of the text of the column.
fn column_format(bold: bool, color: Rgba) -> CharFormat {
    CharFormat {
        font_family: Arc::from(COLUMN_FONT),
        font_size: Length::from_points(COLUMN_SIZE),
        weight: if bold {
            FontWeight::BOLD
        } else {
            FontWeight::NORMAL
        },
        color,
        ..CharFormat::default()
    }
}

/// The number of a comment, in the margin ending at its point or `over`
/// it: small, in white on a disc of the colour of its author.
fn number_label(
    label: &str,
    color: Rgba,
    (x, y): (f32, f32),
    over: bool,
    system: &mut TextSystem,
) -> Vec<Item> {
    let format = CharFormat {
        font_family: Arc::from(COLUMN_FONT),
        font_size: Length::from_points(6),
        weight: FontWeight::BOLD,
        color: Rgba::WHITE,
        ..CharFormat::default()
    };
    let text = ParagraphText::from_runs(ParaFormat::default(), format.clone(), [(label, format)]);
    let setup = PageSetup {
        width: Length::from_points(40),
        height: Length::from_points(40),
        margin_top: Length::ZERO,
        margin_bottom: Length::ZERO,
        margin_left: Length::ZERO,
        margin_right: Length::ZERO,
        headers: false,
        ..PageSetup::default()
    };
    let laid = desk_layout::paginate_texts(setup, &[text], system);
    let glyphs = DisplayList::pages(&laid)
        .into_iter()
        .next()
        .map(|l| l.items)
        .unwrap_or_default();
    let advance = glyph_width(&glyphs).max(3.5);
    let (w, h) = (advance + 4.0, 8.0);
    // Above the start of the text, so that it hides none of it; in the
    // margin, ending at `x` and level with the middle of its line.
    let (left, top) = if over {
        (x - w / 2.0, y - h)
    } else {
        (x - w, y - h / 2.0)
    };
    let mut items = vec![Item::Path {
        path: rounded(left, top, w, h, h / 2.0),
        fill: Some(crate::Paint::Color(color)),
        stroke: None,
    }];
    items.push(Item::Group {
        transform: [1.0, 0.0, 0.0, 1.0, left + 2.0, top + 0.6],
        opacity: 1.0,
        items: glyphs,
    });
    items
}

/// How wide the glyphs of a label are, by where the last ends.
fn glyph_width(items: &[Item]) -> f32 {
    items
        .iter()
        .filter_map(|item| match item {
            Item::Glyphs { glyphs, size, .. } => {
                glyphs.iter().map(|g| g.x + size * 0.6).reduce(f32::max)
            }
            _ => None,
        })
        .reduce(f32::max)
        .unwrap_or(0.0)
}

/// A rectangle with rounded corners of radius `r`, as a path.
fn rounded(x: f32, y: f32, w: f32, h: f32, r: f32) -> Vec<crate::PathOp> {
    use crate::PathOp::{Close, Curve, Line, Move};
    let r = r.min(w / 2.0).min(h / 2.0);
    let k = r * 0.552_284_8;
    vec![
        Move(x + r, y),
        Line(x + w - r, y),
        Curve(x + w - r + k, y, x + w, y + r - k, x + w, y + r),
        Line(x + w, y + h - r),
        Curve(x + w, y + h - r + k, x + w - r + k, y + h, x + w - r, y + h),
        Line(x + r, y + h),
        Curve(x + r - k, y + h, x, y + h - r + k, x, y + h - r),
        Line(x, y + r),
        Curve(x, y + r - k, x + r - k, y, x + r, y),
        Close,
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn layout(texts: &[&str]) -> DocumentLayout {
        let format = column_format(false, Rgba::BLACK);
        let texts: Vec<ParagraphText> = texts
            .iter()
            .map(|t| {
                ParagraphText::from_runs(
                    ParaFormat::default(),
                    format.clone(),
                    [(*t, format.clone())],
                )
            })
            .collect();
        desk_layout::paginate_texts(PageSetup::default(), &texts, &mut TextSystem::new())
    }

    fn comment(page: usize, text: &str) -> PrintedComment {
        PrintedComment {
            page,
            places: vec![PrintedPlace {
                page,
                rect: (72.0, 72.0, 120.0, 84.0),
                turn: None,
            }],
            color: Rgba {
                r: 28,
                g: 113,
                b: 216,
                a: 255,
            },
            highlight: Rgba {
                r: 153,
                g: 193,
                b: 241,
                a: 255,
            },
            heading: "Ana".into(),
            date: "22 November 2026, 20:33".into(),
            text: text.into(),
            replies: vec![(
                "Bruno".into(),
                "23 November 2026, 09:10".into(),
                "Done.".into(),
            )],
        }
    }

    #[test]
    fn exp_03_a_page_prints_as_it_shows_without_options() {
        let laid = layout(&["One page"]);
        let sheets = sheets(
            &laid,
            &Printed::default(),
            PrintOptions::default(),
            &mut TextSystem::new(),
        );
        assert_eq!(
            format!("{sheets:?}"),
            format!("{:?}", DisplayList::pages(&laid))
        );
    }

    #[test]
    fn exp_04_comments_print_beside_their_page_only_when_asked() {
        let laid = layout(&["One page"]);
        let printed = Printed {
            comments: vec![comment(0, "Check this")],
            ..Printed::default()
        };
        let mut system = TextSystem::new();
        let without = sheets(&laid, &printed, PrintOptions::default(), &mut system);
        assert_eq!(without.len(), 1);
        // The text under the comment is still tinted.
        assert!(
            without[0]
                .items
                .iter()
                .any(|i| matches!(i, Item::Rect { .. }))
        );
        let with = sheets(
            &laid,
            &printed,
            PrintOptions {
                comments: true,
                ..PrintOptions::default()
            },
            &mut system,
        );
        assert_eq!(with.len(), 1);
        // The page made smaller at the right, in the middle of the
        // height, 18 points from the edge, as Pages 15.4 prints it; then
        // the column, at the left.
        let groups: Vec<_> = with[0]
            .items
            .iter()
            .filter_map(|i| match i {
                Item::Group { transform, .. } => Some(*transform),
                _ => None,
            })
            .collect();
        let page = groups[0];
        let (width, height) = (with[0].width, with[0].height);
        assert!((page[0] - PAGE_SCALE).abs() < 1e-6);
        assert!((page[4] + width * PAGE_SCALE - (width - 18.0)).abs() < 0.01);
        assert!((page[5] * 2.0 + height * PAGE_SCALE - height).abs() < 0.01);
        assert!(groups.last().is_some_and(|t| t[4] == 0.0));
        // The number, in the margin of the page, before its text.
        let disc = with[0]
            .items
            .iter()
            .find_map(|i| match i {
                Item::Path { path, .. } => Some(path.clone()),
                _ => None,
            })
            .unwrap();
        let crate::PathOp::Move(x, _) = disc[0] else {
            panic!("{disc:?}")
        };
        let margin = laid.setup.margin_left.to_pt() as f32;
        assert!(x < page[4] + margin * PAGE_SCALE, "{x}");
    }

    #[test]
    fn b097_numbers_of_one_line_go_side_by_side() {
        let laid = layout(&["One page"]);
        let printed = Printed {
            comments: vec![comment(0, "One"), comment(0, "Two")],
            ..Printed::default()
        };
        let options = PrintOptions {
            comments: true,
            ..PrintOptions::default()
        };
        let out = sheets(&laid, &printed, options, &mut TextSystem::new());
        let starts: Vec<f32> = out[0]
            .items
            .iter()
            .filter_map(|i| match i {
                Item::Path { path, .. } => match path.first() {
                    Some(crate::PathOp::Move(x, _)) => Some(*x),
                    _ => None,
                },
                _ => None,
            })
            .collect();
        assert_eq!(starts.len(), 2);
        assert!(starts[1] < starts[0] - 5.0, "{starts:?}");
    }

    #[test]
    fn b097_the_text_of_comment_10_lines_up_past_its_number() {
        let comments = [comment(0, "Ten")];
        let refs: Vec<&PrintedComment> = comments.iter().collect();
        let texts = column_texts(&refs, 10);
        let indent = texts[0].paragraph().left_indent.to_pt() as f32;
        assert!(indent > COLUMN_INDENT, "{indent}");
        assert_eq!(
            texts[0].paragraph().first_line_indent.to_pt() as f32,
            -indent
        );
    }

    #[test]
    fn b097_every_page_prints_smaller_once_comments_print() {
        let laid = layout(&["One page"; 1]);
        let printed = Printed {
            comments: vec![comment(5, "On another page")],
            ..Printed::default()
        };
        let options = PrintOptions {
            comments: true,
            ..PrintOptions::default()
        };
        let out = sheets(&laid, &printed, options, &mut TextSystem::new());
        assert!(matches!(
            out[0].items[0],
            Item::Group { transform, .. } if transform[0] < 1.0
        ));
    }

    #[test]
    fn a_long_column_goes_on_to_sheets_of_its_own() {
        let laid = layout(&["One page"]);
        let long = "A long comment that goes on. ".repeat(80);
        let printed = Printed {
            comments: (0..6).map(|_| comment(0, &long)).collect(),
            ..Printed::default()
        };
        let options = PrintOptions {
            comments: true,
            ..PrintOptions::default()
        };
        let out = sheets(&laid, &printed, options, &mut TextSystem::new());
        assert!(out.len() > 1);
        // The sheets after the first hold the column alone.
        assert_eq!(out[1].items.len(), 1);
    }

    #[test]
    fn exp_04_marks_print_on_their_page() {
        let laid = layout(&["One page"]);
        let printed = Printed {
            marks: vec![PrintedMark {
                place: PrintedPlace {
                    page: 0,
                    rect: (72.0, 72.0, 120.0, 84.0),
                    turn: None,
                },
                kind: MarkKind::Deleted,
                color: Rgba {
                    r: 224,
                    g: 27,
                    b: 36,
                    a: 255,
                },
            }],
            bars: vec![PrintedBar {
                page: 0,
                x: 60.0,
                y: (72.0, 84.0),
                light: false,
            }],
            ..Printed::default()
        };
        let out = sheets(
            &laid,
            &printed,
            PrintOptions::default(),
            &mut TextSystem::new(),
        );
        let strokes: Vec<_> = out[0]
            .items
            .iter()
            .filter_map(|i| match i {
                Item::Stroke { points, .. } => Some(points.clone()),
                _ => None,
            })
            .collect();
        // The bar, and the line through the middle of the text deleted.
        assert!(strokes.contains(&vec![(60.0, 72.0), (60.0, 84.0)]));
        assert!(strokes.contains(&vec![(72.0, 78.0), (120.0, 78.0)]));
    }
}

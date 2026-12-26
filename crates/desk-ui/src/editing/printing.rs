// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! What prints and exports as PDF (W034, W173): the pages of the
//! document as they are laid out, with the marks of its tracked changes
//! as the view of markup shows them, and its comments with where their
//! text is, for the column beside the pages (B-077, EXP-04); and the
//! links of its text, its bookmarks and its table of contents, which the
//! PDF keeps as links and as its outline (W173).

use desk_model::ChangeKind;
use desk_render::{
    LinkTarget, MarkKind, OutlineEntry, Printed, PrintedBar, PrintedComment, PrintedDestination,
    PrintedLink, PrintedMark, PrintedPlace,
};

use super::{Selection, Spot, TextEditor};
use crate::links::{Slide, Target};
use crate::text_nav::{self, SpanRect};

impl TextEditor {
    /// The document laid out on its pages, as they print.
    pub fn printed_layout(&self) -> desk_layout::DocumentLayout {
        Self::saved_layout(&self.state.borrow()).into_owned()
    }

    /// What the elements of the tagged PDF of the document come from
    /// (SF-15 AC-10), with the cells of every table or without those of
    /// large ones.
    pub fn tagging(&self, every_cell: bool) -> desk_render::Tagging {
        let state = self.state.borrow();
        let language = crate::language_region::system_language();
        desk_render::Tagging::new(Self::main_document(&state), language.tag(), every_cell)
    }

    /// The marks of the tracked changes and the comments of the pages,
    /// for the author of this computer named `local`, each comment with
    /// who wrote it and when, and those of its replies, as `heading`
    /// writes them from an author and a date.
    pub fn printed(
        &self,
        local: &str,
        heading: impl Fn(&str, Option<&str>) -> (String, String),
    ) -> Printed {
        let (marks, bars) = self.change_view(local);
        let marks = marks
            .into_iter()
            .map(|(rect, kind, color)| PrintedMark {
                place: printed_place(&rect),
                kind: match kind {
                    ChangeKind::Insertion => MarkKind::Added,
                    ChangeKind::Deletion => MarkKind::Deleted,
                    ChangeKind::Format => MarkKind::Formatted,
                    ChangeKind::Placement => MarkKind::Moved,
                    ChangeKind::Cell => MarkKind::Cell,
                },
                color: color.map_or(SEVERAL_AUTHORS, desk_model::AuthorColor::ink),
            })
            .collect();
        let bars = bars
            .into_iter()
            .map(|bar| PrintedBar {
                page: bar.page,
                x: bar.x as f32,
                y: (bar.y0 as f32, bar.y1 as f32),
                light: bar.format_only,
            })
            .collect();
        let color = self.comment_colors(local);
        let placed = self.printed_comment_marks();
        let document = self.document();
        let comments = self
            .comments_in_order()
            .into_iter()
            .filter_map(|super::CommentOn { id, .. }| {
                let comment = document.comments().get(id)?;
                let places: Vec<_> = placed
                    .iter()
                    .filter(|(of, _)| *of == id)
                    .map(|(_, rect)| printed_place(rect))
                    .collect();
                let page = places.first()?.page;
                let author = color(id);
                let (who, when) = heading(&comment.author, comment.date.as_deref());
                Some(PrintedComment {
                    page,
                    places,
                    color: author.ink(),
                    highlight: author.highlight(),
                    heading: who,
                    date: when,
                    text: comment.text.to_string(),
                    replies: comment
                        .replies
                        .iter()
                        .map(|r| {
                            let (who, when) = heading(&r.author, r.date.as_deref());
                            (who, when, r.text.to_string())
                        })
                        .collect(),
                })
            })
            .collect();
        let (links, destinations, outline) = self.printed_links();
        Printed {
            marks,
            bars,
            comments,
            links,
            destinations,
            outline,
        }
    }

    /// The links of the tables of contents, the places that the links of
    /// the document go to, and the outline (W173): each entry of a table
    /// goes to its heading, as in the PDF of Pages, and the entries of the
    /// first table are the outline.
    fn printed_links(&self) -> (Vec<PrintedLink>, Vec<PrintedDestination>, Vec<OutlineEntry>) {
        let state = self.state.borrow();
        let document = Self::main_document(&state);
        let layout = &*Self::saved_layout(&state);
        let body = document.body();
        let toc = &document.text_settings().toc;
        let rects = |paragraph: usize, start: usize, end: usize| {
            text_nav::selection_rects(
                layout,
                &Selection {
                    anchor: Spot::new(paragraph, start),
                    focus: Spot::new(paragraph, end),
                },
            )
        };
        // Where a place starts: its first rectangle, or the cursor there
        // for text with none, as an empty heading.
        let place = |paragraph: usize, start: usize, end: usize| {
            rects(paragraph, start, end.max(start + 1))
                .first()
                .map(|r| (r.page, (r.x0 as f32, r.y0 as f32)))
                .or_else(|| {
                    text_nav::caret(layout, Spot::new(paragraph, start))
                        .map(|c| (c.page, (c.x as f32, c.top as f32)))
                })
        };
        let (mut links, mut destinations, mut outline) = (Vec::new(), Vec::new(), Vec::new());
        let mut headings = Vec::new();
        let mut marked = std::collections::HashSet::new();
        // Whether the entries read are those of the first table, and
        // whether that table has ended.
        let (mut in_table, mut outlined) = (false, false);
        for (index, paragraph) in body.iter().enumerate() {
            let mut start = 0;
            for run in paragraph.runs() {
                let end = start + run.len();
                // A bookmark over several runs goes to where it starts.
                if let Some(name) = run.attrs.bookmark.clone().flatten()
                    && !marked.contains(&name)
                    && let Some((page, at)) = place(index, start, end)
                {
                    destinations.push(PrintedDestination {
                        page,
                        name: bookmark(&name),
                        at,
                    });
                    marked.insert(name);
                }
                start = end;
            }
            let entry = paragraph.attrs().toc_entry.flatten();
            let heading = entry.and_then(|e| e.target).and_then(|t| body.index_of(t));
            if entry.is_none() && in_table {
                outlined = true;
                in_table = false;
            }
            in_table |= entry.is_some();
            let Some(heading) = heading else {
                continue;
            };
            let name = format!("h:{heading}");
            links.extend(
                rects(index, 0, paragraph.len())
                    .into_iter()
                    .map(|r| PrintedLink {
                        page: r.page,
                        paragraph: index,
                        rect: (r.x0 as f32, r.y0 as f32, r.x1 as f32, r.y1 as f32),
                        target: LinkTarget::Destination(name.clone()),
                    }),
            );
            headings.push(heading);
            if !outlined {
                let level = toc.levels.iter().position(|l| l.entry == paragraph.style());
                // The text of the entry, without the tab and the page
                // number that end it when its level shows them, or when
                // it ends so though restyled.
                let text = paragraph.text();
                let numbered = level.is_some_and(|l| toc.levels[l].page_number);
                let title = match text.rsplit_once('\t') {
                    Some((title, number))
                        if numbered
                            || (!number.is_empty()
                                && number.len() <= 8
                                && number.chars().all(|c| c.is_alphanumeric())) =>
                    {
                        title
                    }
                    _ => text.as_str(),
                }
                .trim();
                if !title.is_empty() {
                    outline.push(OutlineEntry {
                        title: title.to_owned(),
                        level: level.unwrap_or(0),
                        destination: name,
                    });
                }
            }
        }
        headings.sort_unstable();
        headings.dedup();
        for heading in headings {
            let len = body.get(heading).map_or(0, |p| p.len());
            if let Some((page, at)) = place(heading, 0, len) {
                destinations.push(PrintedDestination {
                    page,
                    name: format!("h:{heading}"),
                    at,
                });
            }
        }
        destinations.extend((0..layout.pages.len()).map(|index| PrintedDestination {
            page: index,
            name: page(index + 1),
            at: (0.0, 0.0),
        }));
        (links, destinations, outline)
    }
}

/// The name of the destination of a bookmark.
fn bookmark(name: &str) -> String {
    format!("b:{name}")
}

/// The name of the destination of the top of a page, by its number from 1.
fn page(number: usize) -> String {
    format!("p:{number}")
}

/// Where a link on a page, from 0, of so many pages goes in the PDF of the
/// document (W173, B-315): to an address, a bookmark, or a page, a sheet or
/// a slide; none for a link that only the slideshow follows, or that a PDF
/// does not keep.
pub(crate) fn pdf_target(link: &str, on: usize, pages: usize) -> Option<LinkTarget> {
    let destination = |number: usize| Some(LinkTarget::Destination(page(number)));
    match Target::parse(link) {
        Target::Bookmark(name) => Some(LinkTarget::Destination(bookmark(&name))),
        Target::Page(number) | Target::Slide(Slide::Number(number)) => destination(number as usize),
        Target::Slide(Slide::Next) => destination(on + 2),
        Target::Slide(Slide::Previous) => destination(on),
        Target::Slide(Slide::First) => destination(1),
        Target::Slide(Slide::Last) => destination(pages),
        Target::Slide(Slide::LastViewed | Slide::Exit) => None,
        // A file beside the document, by its path.
        Target::Document { .. } if path(link) => Some(LinkTarget::Uri(link.to_owned())),
        _ => outside(link).then(|| LinkTarget::Uri(link.to_owned())),
    }
}

/// The scheme of a link: the text before a colon that comes before any
/// slash, question mark or number sign; none for a path.
fn scheme(link: &str) -> Option<&str> {
    let end = link.find(['/', '?', '#']).unwrap_or(link.len());
    link[..end].split_once(':').map(|(scheme, _)| scheme)
}

/// Whether a link is one that a PDF may keep: no spaces or control
/// characters, which viewers drop and so could read a scheme the checks
/// did not see.
fn clean(link: &str) -> bool {
    !link.is_empty() && !link.chars().any(|c| c.is_whitespace() || c.is_control())
}

/// Whether a link goes to an address that a PDF may keep as a link: a
/// web page, an e-mail message, a phone number or a file, never a script.
fn outside(link: &str) -> bool {
    clean(link)
        && scheme(link).is_some_and(|scheme| {
            ["http", "https", "mailto", "tel", "ftp", "file"]
                .iter()
                .any(|s| scheme.eq_ignore_ascii_case(s))
        })
}

/// Whether a link to a document is a path from the folder of the
/// document, or a `file:` address.
fn path(link: &str) -> bool {
    clean(link) && scheme(link).is_none_or(|s| s.eq_ignore_ascii_case("file"))
}

/// Where a mark of the view goes on paper.
fn printed_place(span: &SpanRect) -> PrintedPlace {
    let at = span.laid_out;
    let rect = at.map_or((span.x0, span.y0, span.x1, span.y1), |at| {
        (at.x0, at.y0, at.x1, at.y1)
    });
    PrintedPlace {
        page: span.page,
        rect: (rect.0 as f32, rect.1 as f32, rect.2 as f32, rect.3 as f32),
        turn: at.map(|at| at.turn),
    }
}

/// The gray of the mark of a cell that several authors changed, as the
/// pages show it (REV-05).
const SEVERAL_AUTHORS: desk_model::Rgba = desk_model::Rgba::rgb(119, 118, 123);

#[cfg(test)]
mod tests {
    use desk_model::Document;

    use super::*;
    use crate::text_nav::Spot;

    #[test]
    fn exp_04_comments_and_changes_print_where_they_show() {
        crate::with_gtk(|| {
            let mut document = Document::new_word_processing();
            document
                .transact("Typing", |edit| {
                    let start = edit.document().start();
                    edit.insert_text(start, "Hello world").map(|_| ())
                })
                .unwrap();
            let editor = TextEditor::new(&crate::view::DocumentView::new(), document);
            editor
                .add_comment((Spot::new(0, 0), Spot::new(0, 5)), "Ana", "Check this")
                .unwrap();
            let printed = editor.printed("Ana", |author, date| {
                (author.to_owned(), date.is_some().to_string())
            });
            assert_eq!(printed.comments.len(), 1);
            let comment = &printed.comments[0];
            assert_eq!(comment.page, 0);
            assert_eq!(comment.text, "Check this");
            assert_eq!((&*comment.heading, &*comment.date), ("Ana", "true"));
            // Over "Hello", on the first line of the page.
            let place = comment.places[0];
            assert_eq!((place.page, place.turn), (0, None));
            assert!(place.rect.2 > place.rect.0);
            assert!(printed.marks.is_empty() && printed.bars.is_empty());
        });
    }

    #[test]
    fn exp_04_a_comment_on_an_object_prints_over_it() {
        use desk_model::{Frame, Object, ObjectKind, Shape};
        crate::with_gtk(|| {
            let mut document = Document::new_word_processing();
            let shape = document
                .transact("Shape", |edit| {
                    let start = edit.document().start();
                    edit.insert_text(start, "one")?;
                    let object = Object::new(
                        edit.new_id(),
                        ObjectKind::Shape(Shape::Rectangle),
                        Frame::from_pt(200.0, 300.0, 100.0, 50.0),
                    );
                    let id = object.id;
                    edit.add_object(object)?;
                    Ok(id)
                })
                .unwrap()
                .0;
            let editor = TextEditor::new(&crate::view::DocumentView::new(), document);
            editor
                .add_comment_on(
                    super::super::CommentTarget::Object(shape),
                    "Ana",
                    "On the shape",
                )
                .unwrap();
            let printed = editor.printed("Ana", |author, _| (author.to_owned(), String::new()));
            assert_eq!(printed.comments.len(), 1);
            let place = printed.comments[0].places[0];
            assert_eq!((place.page, place.turn), (0, None));
            assert_eq!(place.rect, (200.0, 300.0, 300.0, 350.0));
        });
    }
    #[test]
    fn w173_links_bookmarks_and_the_table_of_contents_go_into_the_pdf() {
        use desk_model::{Position, TocLevel, TocSettings};
        crate::with_gtk(|| {
            let mut document = Document::new_word_processing();
            document
                .transact("Setup", |edit| {
                    let start = edit.document().start();
                    let at = edit.insert_text(start, "Chapter one")?;
                    let at = edit.split_paragraph(at)?;
                    let id = at.paragraph;
                    edit.insert_text(at, "See the site now")?;
                    let at = |o| Position::new(id, o);
                    edit.set_link(at(8), at(12), Some("https://a.b".into()))?;
                    edit.set_link(at(13), at(16), Some("#See".into()))?;
                    edit.set_bookmark(at(0), at(3), Some("See".into()))?;
                    let heading = edit.new_paragraph_style("Heading", start, start, false)?;
                    let entry = edit.new_paragraph_style("TOC Heading", start, start, false)?;
                    edit.set_paragraph_style(start, start, heading)?;
                    let mut settings = edit.document().text_settings().clone();
                    settings.toc = TocSettings {
                        levels: vec![TocLevel {
                            style: heading,
                            entry,
                            page_number: true,
                        }],
                        page_links: false,
                    };
                    edit.set_text_settings(settings)?;
                    edit.insert_table_of_contents(0, desk_model::TocScope::Document)
                })
                .unwrap();
            let editor = TextEditor::new(&crate::view::DocumentView::new(), document);
            let printed = editor.printed("Ana", |author, _| (author.to_owned(), String::new()));
            let options = desk_render::PrintOptions::default();
            let (sheets, _) = crate::export::sheets_and_outline(&editor, options, None);
            let goes = |target: &LinkTarget| {
                let links = sheets[0].1.links.iter();
                links.filter(|l| &l.target == target).collect::<Vec<_>>()
            };
            let site = goes(&LinkTarget::Uri("https://a.b".into()));
            assert_eq!(site.len(), 1, "{:?}", sheets[0].1.links);
            let (_, _, width, height) = site[0].rect;
            assert!(width > 0.0 && height > 0.0);
            assert_eq!(goes(&LinkTarget::Destination("b:See".into())).len(), 1);
            // The entry of the table goes to the heading, now after it.
            let heading = editor
                .document()
                .body()
                .iter()
                .position(|p| p.text() == "Chapter one")
                .unwrap();
            let name = format!("h:{heading}");
            assert_eq!(goes(&LinkTarget::Destination(name.clone())).len(), 1);
            let names: Vec<&str> = printed
                .destinations
                .iter()
                .map(|d| d.name.as_str())
                .collect();
            assert!(
                names.contains(&"b:See") && names.contains(&name.as_str()),
                "{names:?}"
            );
            assert_eq!(
                printed.outline,
                vec![OutlineEntry {
                    title: "Chapter one".into(),
                    level: 0,
                    destination: name,
                }]
            );
        });
    }

    /// S202 (B-169 AC-35).
    #[test]
    fn b315_a_link_to_a_slide_goes_to_its_page_of_the_pdf() {
        // From the second of four slides.
        let goes = |link: &str| pdf_target(link, 1, 4);
        let to = |number| Some(LinkTarget::Destination(page(number)));
        let link = |slide| Target::Slide(slide).link();
        assert_eq!(goes(&link(Slide::Next)), to(3));
        assert_eq!(goes(&link(Slide::Previous)), to(1));
        assert_eq!(goes(&link(Slide::First)), to(1));
        assert_eq!(goes(&link(Slide::Last)), to(4));
        assert_eq!(goes(&Target::Page(2).link()), to(2));
        assert_eq!(goes(&link(Slide::LastViewed)), None);
        assert_eq!(goes(&link(Slide::Exit)), None);
        assert_eq!(goes("javascript:alert(1)"), None);
    }

    #[test]
    fn w173_only_addresses_that_a_pdf_may_open_are_links() {
        assert!(outside("https://a.b") && outside("MAILTO:me@a.b") && outside("tel:+55"));
        assert!(outside("file:///tmp/a.pdf") && !outside("notes/a.pdf"));
        assert!(path("notes/a.pdf") && path("file:///tmp/a.pdf") && !path("https://a.b/c.pdf"));
        assert!(!path("a b.pdf") && !outside("www.example.org"));
        assert!(!outside("javascript:alert(1)") && !outside("data:text/html,x"));
        assert!(!outside(""));
        assert!(!outside(" javascript:alert(1)") && !outside("java\tscript:alert(1)"));
        assert!(!outside("javascript\n:alert(1)") && !outside("a b.pdf"));
        assert!(path("notes/a:b.pdf"));
    }
}

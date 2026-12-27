// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: MPL-2.0

//! The text of a document of iWork, of a page, a text box or a cell:
//! paragraphs of runs, with the fields in them, and the reader of the text
//! storages of iWork '09 (`sf:text-body`).

use crate::ns::{SF, SFA};
use crate::pages::PagesDocument;
use crate::sf::{Guard, Ids};
use crate::xml::{Element, Node};

/// A line break inside a paragraph (`sf:lnbr`), as the model writes it.
pub const LINE_BREAK: char = '\u{2028}';
/// A page break (`sf:pgbr`).
pub const PAGE_BREAK: char = '\u{c}';
/// A column break (`sf:contbr`).
pub const COLUMN_BREAK: char = '\u{b}';

/// What a field of the text shows (EST-27).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Field {
    /// The number of its page (`sf:page-number`).
    PageNumber {
        /// How the number is written (`sf:format`), as `lower-roman`;
        /// none for 1, 2, 3.
        format: Option<String>,
    },
    /// The number of pages (`sf:page-count`).
    PageCount {
        /// How the number is written, as for the page number.
        format: Option<String>,
    },
    /// A date and time (`sf:date-time`).
    DateTime {
        /// The pattern of the date, in the symbols of Unicode (`sf:format`).
        format: String,
        /// The text that Pages shows.
        shown: String,
        /// Whether it changes to the date of opening ("Automatically
        /// update on open", `sf:auto-update`).
        update: bool,
    },
    /// The name of the file (`sf:filename`).
    FileName {
        /// The text that Pages shows.
        shown: String,
        /// What it shows (`sf:display-format`), when the document says:
        /// 1 adds the folder, 2 the extension.
        display: Option<u8>,
    },
    /// A merge field (`sf:merge-field-ref` to an `sf:merge-field`), by the
    /// name it shows (`sf:table-field`), of the recipient or of the
    /// sender (`sf:category="from"`).
    Merge {
        /// The name of the field, as `First Name`.
        name: String,
        /// Whether it is a sender field.
        sender: bool,
        /// The text that Pages shows: the name, or what it filled in.
        shown: String,
    },
    /// Where the body refers to a footnote or an endnote (`sf:footnote`):
    /// the nth refers to the nth of [`PagesDocument::notes`].
    Note {
        /// The mark of its own that the note shows instead of a number,
        /// when it has one (`sf:mark`).
        mark: Option<String>,
    },
    /// The mark at the start of the text of a note (`sf:footnote-mark`).
    NoteMark,
    /// The number of the page of a paragraph, by the name of its mark
    /// (`sf:toc-pagenum`, in an entry of a table of contents).
    PageOf {
        /// `sf:bookmark`: a name of [`Paragraph::marks`].
        bookmark: String,
    },
    /// An object in the line of the text (`sf:attachment-ref`), by the
    /// object ID of its attachment in [`PagesDocument::attachments`].
    Object {
        /// `sfa:IDREF`.
        id: String,
    },
}

/// The character that a field takes in the text of its run.
pub const FIELD: char = '\u{fffc}';

/// A run of text with one character style.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Run {
    /// The character style, by `sf:style`, for text inside a span.
    pub style: Option<String>,
    /// The field that the run is, when it is one: its text is then one
    /// [`FIELD`].
    pub field: Option<Field>,
    /// `href` of the `sf:link` that the run is in (EST-25).
    pub link: Option<String>,
    /// `sf:name` of the `sf:bookmark` that the run is in (EST-26).
    pub bookmark: Option<String>,
    /// `sfa:ID` of the `sf:annotation-field` that the run is in: the
    /// comment on it is the [`Annotation`](crate::pages::Annotation) with
    /// that target (W149).
    pub comment: Option<String>,
    /// The reading over the run, its phonetic guide (W071): kept only by
    /// the current Pages. Shared, as the runs it is over hold it once.
    pub ruby: Option<std::sync::Arc<str>>,
    /// The text, with breaks as [`LINE_BREAK`], [`PAGE_BREAK`],
    /// [`COLUMN_BREAK`] and tabs as `\t`. A column break that ends a
    /// paragraph is not kept: the next paragraph starts a new column.
    pub text: String,
}

/// A paragraph.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Paragraph {
    /// The paragraph style, by `sf:style`.
    pub style: Option<String>,
    /// The level in its list, from 0 (`sf:list-level`).
    pub list_level: u8,
    /// Whether its list starts counting again here (`sf:restart-list`).
    pub restart_list: bool,
    /// Whether it starts a new column, because the paragraph before ended
    /// with a column break (`sf:contbr`).
    pub column_break_before: bool,
    /// The style of the section that starts at this paragraph, by
    /// `sf:style`: the first paragraph of each `sf:section`.
    pub section: Option<String>,
    /// The style of the layout that starts at this paragraph, by
    /// `sf:style`: the first paragraph of each `sf:layout`.
    pub layout: Option<String>,
    /// The names of the hidden marks (`sf:toc-bookmark`) in the paragraph,
    /// by which entries of tables of contents find it.
    pub marks: Vec<String>,
    /// Whether the paragraph is an entry of a table of contents (`sf:toc`).
    /// Neighbors are one table.
    pub toc: bool,
    /// Whether the paragraph reads from right to left (W071): kept only
    /// by the current Pages.
    pub right_to_left: bool,
    /// The text, in runs.
    pub runs: Vec<Run>,
}

/// Reads the paragraphs of a text body into the body of a document, and
/// returns how many paragraphs there are after each note break.
pub(crate) fn read_block(
    ids: &Ids<'_>,
    document: &mut PagesDocument,
    body: &Element,
    guard: Guard,
) -> Vec<usize> {
    let start = document.body.len();
    let mut reader = BodyReader {
        ids,
        document,
        section: None,
        layout: None,
        column_break: false,
        in_toc: false,
        link: None,
        bookmark: None,
        comment: None,
        marks: Vec::new(),
        note_break: false,
        note_ends: Vec::new(),
        guard,
    };
    reader.block(body);
    reader.note_ends.into_iter().map(|e| e - start).collect()
}

/// Elements that hold nothing to show, or that Pages saves only to lay
/// out faster.
const IGNORED: &[&str] = &[
    "container-hint",
    "page-start",
    "insertion-point",
    "selection-start",
    "selection-end",
    "stylesheet-ref",
    "crbr",
    "br",
    // The hidden marks of the headings that a table of contents lists.
    "toc-bookmark",
    // The alias of the file that a link to a document opens, which only
    // the Finder reads: the link has its path too.
    "file-alias",
    // The ends of a layout and of a section, which the elements around
    // the paragraphs record.
    "layoutbr",
    "sectbr",
];

/// Elements around text that the reader keeps, by recording the element
/// and reading what it holds: tracked changes, whose text Pages shows with
/// its markup, and bookmarks.
const WRAPPERS: &[&str] = &["change-ref", "changed-ref", "changes-ref"];

struct BodyReader<'a, 'b> {
    ids: &'a Ids<'a>,
    document: &'b mut PagesDocument,
    /// The section and layout that start at the next paragraph.
    section: Option<String>,
    layout: Option<String>,
    /// Whether the next paragraph starts a new column.
    column_break: bool,
    /// Whether the paragraphs read are entries of a table of contents.
    in_toc: bool,
    /// The link and the bookmark that the text read now is in, and the
    /// marks of the paragraph read.
    link: Option<String>,
    bookmark: Option<String>,
    marks: Vec<String>,
    /// The comment field that the text read now is in (W149).
    comment: Option<String>,
    /// Whether the paragraph being read ends a note.
    note_break: bool,
    /// The number of paragraphs read when each note ended.
    note_ends: Vec<usize>,
    /// Stops references that lead back to the text being read.
    guard: Guard,
}

impl<'a> BodyReader<'a, '_> {
    fn skip(&mut self, element: &Element) {
        self.skip_named(&element.name.local.clone());
    }

    fn skip_named(&mut self, name: &str) {
        match self.document.skipped.iter_mut().find(|(n, _)| n == name) {
            Some((_, count)) => *count += 1,
            None => self.document.skipped.push((name.to_owned(), 1)),
        }
    }

    /// Reads the paragraphs inside sections, layouts and other blocks.
    fn block(&mut self, element: &'a Element) {
        for child in element.elements() {
            if child.name.ns != SF {
                continue;
            }
            match child.name.local.as_str() {
                "p" => self.paragraph(child),
                "section" => {
                    self.section = child.attr(SF, "style").map(str::to_owned);
                    self.block(child);
                }
                "layout" => {
                    self.layout = child.attr(SF, "style").map(str::to_owned);
                    self.block(child);
                }
                "text-body" => self.block(child),
                // A table of contents: its entries, each a paragraph.
                "toc" => {
                    let outer = std::mem::replace(&mut self.in_toc, true);
                    for content in child.elements() {
                        for entry in content.elements() {
                            self.block(entry);
                        }
                    }
                    self.in_toc = outer;
                }
                name if IGNORED.contains(&name) => {}
                _ => self.skip(child),
            }
        }
    }

    fn paragraph(&mut self, element: &'a Element) {
        let mut paragraph = Paragraph {
            style: element.attr(SF, "style").map(str::to_owned),
            list_level: element
                .attr(SF, "list-level")
                .and_then(|v| v.trim().parse::<u8>().ok())
                .unwrap_or(0)
                .min(8),
            restart_list: element.attr(SF, "restart-list") == Some("true"),
            column_break_before: std::mem::take(&mut self.column_break),
            section: self.section.take(),
            layout: self.layout.take(),
            marks: Vec::new(),
            toc: self.in_toc,
            right_to_left: false,
            runs: Vec::new(),
        };
        self.inline(element, None, &mut paragraph.runs);
        paragraph.marks = std::mem::take(&mut self.marks);
        // A column break ends its paragraph, as a return does.
        if let Some(last) = paragraph.runs.last_mut()
            && last.text.ends_with(COLUMN_BREAK)
        {
            last.text.pop();
            self.column_break = true;
        }
        paragraph.runs.retain(|run| !run.text.is_empty());
        self.document.body.push(paragraph);
        if std::mem::take(&mut self.note_break) {
            self.note_ends.push(self.document.body.len());
        }
    }

    /// Reads the text inside a paragraph or a span into runs. A span can
    /// refer to another, so the guard stops a reference back to a span
    /// being read, which would otherwise loop until the stack overflows.
    fn inline(&mut self, element: &'a Element, style: Option<&str>, runs: &mut Vec<Run>) {
        if !self.guard.enter() {
            return;
        }
        self.inline_nodes(element, style, runs);
        self.guard.leave();
    }

    fn inline_nodes(&mut self, element: &'a Element, style: Option<&str>, runs: &mut Vec<Run>) {
        for node in &element.children {
            match node {
                Node::Text(text) => self.push(runs, style, text),
                Node::Element(child)
                    if child.name.ns == SF && WRAPPERS.contains(&child.name.local.as_str()) =>
                {
                    // A reference to a change holds the changed text, so it
                    // is read, not replaced by what it refers to.
                    self.skip(child);
                    self.inline(child, style, runs);
                }
                // A merge field holds the text that Pages shows for it,
                // its name or what it filled in from the contacts; the
                // field it refers to says its name and whether it is of
                // the sender (MAL-01).
                Node::Element(child)
                    if child.name.ns == SF && child.name.local == "merge-field-ref" =>
                {
                    let field = self
                        .guard
                        .deref(self.ids, child)
                        .filter(|f| f.name.ns == SF && f.name.local == "merge-field");
                    let name = field
                        .and_then(|f| f.child(SF, "table-field"))
                        .and_then(|t| t.attr(SFA, "string"))
                        .map_or_else(|| child.text(), str::to_owned);
                    // Its text is read as any other, line breaks and
                    // all, and the field takes the style of that text.
                    let mut held = Vec::new();
                    self.inline(child, style, &mut held);
                    let shown: String = held
                        .iter()
                        .filter(|r| r.field.is_none())
                        .map(|r| r.text.as_str())
                        .collect();
                    let inner = held
                        .first()
                        .map_or(style, |r| r.style.as_deref())
                        .map(str::to_owned);
                    let field = Field::Merge {
                        name: name.trim().to_owned(),
                        sender: field.and_then(|f| f.attr(SF, "category")) == Some("from"),
                        shown,
                    };
                    self.push_field(runs, inner.as_deref(), field);
                }
                Node::Element(child) if child.name.ns == SF => {
                    let Some(child) = self.guard.deref(self.ids, child) else {
                        continue;
                    };
                    match child.name.local.as_str() {
                        "span" => {
                            let inner = child.attr(SF, "style").or(style);
                            self.inline(child, inner, runs);
                        }
                        "link" => {
                            let outer = self.link.take();
                            self.link = child
                                .attr("", "href")
                                .or(child.attr(SF, "href"))
                                .map(str::to_owned);
                            let inner = child.attr(SF, "style").or(style);
                            self.inline(child, inner, runs);
                            self.link = outer;
                        }
                        "bookmark" => {
                            let outer = self.bookmark.take();
                            self.bookmark = child.attr(SF, "name").map(str::to_owned);
                            self.inline(child, style, runs);
                            self.bookmark = outer;
                        }
                        // Text under a comment, which the comment names.
                        "annotation-field" => {
                            let outer = self.comment.take();
                            self.comment = child.attr(SFA, "ID").map(str::to_owned);
                            self.inline(child, style, runs);
                            self.comment = outer;
                        }
                        "toc-bookmark" => {
                            if let Some(name) = child.attr(SF, "name") {
                                self.marks.push(name.to_owned());
                            }
                        }
                        "toc-pagenum" => {
                            let field = Field::PageOf {
                                bookmark: child.attr(SF, "bookmark").unwrap_or_default().to_owned(),
                            };
                            self.push_field(runs, style, field);
                        }
                        // Placeholder text of a template, which Pages
                        // shows and prints until it is replaced.
                        "ghost-text" | "ghost-text-ref" => self.inline(child, style, runs),
                        "lnbr" => self.push(runs, style, &LINE_BREAK.to_string()),
                        "pgbr" => self.push(runs, style, &PAGE_BREAK.to_string()),
                        "contbr" => self.push(runs, style, &COLUMN_BREAK.to_string()),
                        "tab" => self.push(runs, style, "\t"),
                        "page-number" => {
                            let format = child.attr(SF, "format").map(str::to_owned);
                            self.push_field(runs, style, Field::PageNumber { format });
                        }
                        "page-count" => {
                            let format = child.attr(SF, "format").map(str::to_owned);
                            self.push_field(runs, style, Field::PageCount { format });
                        }
                        "date-time" => {
                            let field = Field::DateTime {
                                format: child.attr(SF, "format").unwrap_or_default().to_owned(),
                                shown: child.text(),
                                update: child.attr(SF, "auto-update") == Some("true"),
                            };
                            self.push_field(runs, style, field);
                        }
                        "filename" => {
                            let field = Field::FileName {
                                shown: child.text(),
                                display: child
                                    .attr(SF, "display-format")
                                    .and_then(|d| d.trim().parse().ok()),
                            };
                            self.push_field(runs, style, field);
                        }
                        "footnote" => {
                            let field = Field::Note {
                                mark: child
                                    .attr(SF, "autonumber")
                                    .is_none()
                                    .then(|| child.attr(SF, "mark"))
                                    .flatten()
                                    .map(str::to_owned),
                            };
                            self.push_field(runs, style, field);
                        }
                        "footnote-mark" => self.push_field(runs, style, Field::NoteMark),
                        "attachment" => {
                            let id = child.attr(SFA, "ID").unwrap_or_default();
                            if self.document.attachments.iter().any(|(i, _)| i == id) {
                                let field = Field::Object { id: id.to_owned() };
                                self.push_field(runs, style, field);
                            } else {
                                self.skip(child);
                            }
                        }
                        "footnotebr" => self.note_break = true,
                        name if IGNORED.contains(&name) => {}
                        _ => self.skip(child),
                    }
                }
                Node::Element(child) => self.skip(child),
            }
        }
    }
}

impl BodyReader<'_, '_> {
    /// Adds text to the last run when it has the same style, link,
    /// bookmark and comment and is not a field.
    fn push(&self, runs: &mut Vec<Run>, style: Option<&str>, text: &str) {
        match runs.last_mut() {
            Some(last)
                if last.style.as_deref() == style
                    && last.field.is_none()
                    && last.link == self.link
                    && last.bookmark == self.bookmark
                    && last.comment == self.comment =>
            {
                last.text.push_str(text);
            }
            _ => runs.push(Run {
                style: style.map(str::to_owned),
                field: None,
                link: self.link.clone(),
                bookmark: self.bookmark.clone(),
                comment: self.comment.clone(),
                ruby: None,
                text: text.to_owned(),
            }),
        }
    }

    /// Adds a field, as a run of its own.
    fn push_field(&self, runs: &mut Vec<Run>, style: Option<&str>, field: Field) {
        runs.push(Run {
            style: style.map(str::to_owned),
            field: Some(field),
            link: self.link.clone(),
            bookmark: self.bookmark.clone(),
            comment: self.comment.clone(),
            ruby: None,
            text: FIELD.to_string(),
        });
    }
}

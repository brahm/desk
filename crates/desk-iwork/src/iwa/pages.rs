// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: MPL-2.0

//! A Pages document of the current apps, from its objects, as the same
//! [`PagesDocument`] that the reader of Pages '09 makes.
//!
//! The document is the object 1, of type 10000. Its field 4 is the text
//! of the body, an object of type 2001 whose field 3 is the text itself
//! and whose other fields are tables of what starts where in it, each an
//! entry (field 1) of a position (field 1) and an object (field 2): the
//! paragraph styles (5), the levels of lists (6), the character styles
//! (8), the objects in the text (9), the links (11) and the notes (16).
//! Positions count the units of UTF-16 of the text.
//!
//! The styles are objects of types 2021 (character) and 2022
//! (paragraph): field 1 their name (2) and parent (3), field 11 their
//! character properties and field 12 their paragraph properties. They
//! become the styles of the stylesheet, by the identifier `iwa-` and the
//! number of their object, with properties of the names that Pages '09
//! gives them, so the import reads them as it reads those.

use crate::error::IworkError;
use crate::iwa::archive::Archive;
use crate::iwa::proto::Message;
use crate::pages::{
    COLUMN_BREAK, FIELD, Field, LINE_BREAK, PAGE_BREAK, PagesDocument, Paragraph, Run,
};
use crate::sf::{
    Color, Family, LineSpacingMode, ListLabel, ListLabelGeometry, ListStyle, Properties, Style,
    Stylesheet, Tab, Value,
};

mod formulas;
mod looks;
mod objects;
mod tables;

pub use looks::style;
pub use objects::object;
pub use tables::table;

/// The types of the objects that the reader knows.
pub mod kind {
    /// The document of Pages.
    pub const DOCUMENT: u32 = 10000;
    /// A text: the body, a note, a cell.
    pub const TEXT: u32 = 2001;
    /// An object that stands for a text.
    pub const TEXT_REF: u32 = 6218;
    /// The start of the text of a note, where its mark is.
    pub const NOTE_START: u32 = 2004;
    /// A note.
    pub const NOTE: u32 = 2008;
    /// A character style.
    pub const CHARACTER_STYLE: u32 = 2021;
    /// A paragraph style.
    pub const PARAGRAPH_STYLE: u32 = 2022;
    /// A list style.
    pub const LIST_STYLE: u32 = 2023;
    /// The columns of a part of the body.
    pub const SECTION_STYLE: u32 = 2024;
    /// A link.
    pub const LINK: u32 = 2032;
    /// The reading of a run, its phonetic guide.
    pub const RUBY: u32 = 2042;
    /// The number of the page, or the number of pages.
    pub const PAGE_FIELD: u32 = 2043;
    /// The objects placed on the pages.
    pub const PAGE_GROUP: u32 = 10010;
    /// A page master: the headers and footers of a section.
    pub const PAGE_MASTER: u32 = 10011;
    /// The headers and footers of a page master.
    pub const HEADERS_AND_FOOTERS: u32 = 10143;
}

/// How deep texts are read inside texts: a note in the body, and no
/// note in a note.
const MAX_DEPTH: usize = 2;

/// The identifier of the style of an object.
pub fn style_ident(id: u64) -> String {
    format!("iwa-{id}")
}

/// Reads the document of Pages from its objects.
pub fn read(archive: &Archive) -> Result<PagesDocument, IworkError> {
    read_with(archive, &|_| true)
}

/// Reads the document of Pages from its objects, with the files of its
/// package at the first of their paths that `exists` finds.
pub fn read_with(
    archive: &Archive,
    exists: &dyn Fn(&str) -> bool,
) -> Result<PagesDocument, IworkError> {
    let root = match archive.get(1) {
        Some((kind::DOCUMENT, root)) => root,
        Some(_) => {
            return Err(IworkError::WrongType(
                "a document of another app of iWork".into(),
            ));
        }
        None => return Err(IworkError::Missing("the document object")),
    };
    let mut document = PagesDocument {
        stylesheet: stylesheet(archive),
        ..PagesDocument::default()
    };
    // The paper and its margins (fields 30 to 37), and whether it is
    // turned (42).
    let page = &mut document.page;
    let set = |field: &mut f64, number: u32| {
        if let Some(value) = root.float(number).filter(|v| *v >= 0.0) {
            *field = f64::from(value);
        }
    };
    set(&mut page.width, 30);
    set(&mut page.height, 31);
    set(&mut page.left, 32);
    set(&mut page.right, 33);
    set(&mut page.top, 34);
    set(&mut page.bottom, 35);
    set(&mut page.header, 36);
    set(&mut page.footer, 37);
    // The size as saved, turned only when the document says it is turned
    // the other way.
    if let Some(orientation) = root.uint(42)
        && (orientation == 1) == (page.width < page.height)
    {
        std::mem::swap(&mut page.width, &mut page.height);
    }
    let mut reader = Reader {
        archive,
        notes: Vec::new(),
        depth: 0,
        in_object: 0,
        budget: objects::MAX_OBJECTS,
        cells: 0,
        cell_text: tables::MAX_CELL_TEXT,
        tables: std::collections::HashMap::new(),
        lists: std::collections::HashMap::new(),
        skipped: Vec::new(),
        listed: Vec::new(),
        sections: Vec::new(),
        headers: Vec::new(),
        footers: Vec::new(),
        files: objects::data_files(archive, exists),
        attachments: Vec::new(),
    };
    if let Some(body) = root.reference(4) {
        document.body = reader.text(body);
    }
    // The objects placed on the pages.
    if let Some(group) = root
        .reference(3)
        .and_then(|id| archive.get_of(id, kind::PAGE_GROUP))
    {
        document.drawables = reader.placed(group);
    }
    document.has_body = true;
    // Vertical Text of the Document tab (39), seen on the Mac (B-097).
    document.vertical = root.uint(39) == Some(1);
    for _ in 0..archive.damaged {
        reader.skip("archive");
    }
    document.notes = reader.notes;
    document.attachments = reader.attachments;
    document.stylesheet.styles.extend(reader.listed);
    document.stylesheet.styles.extend(reader.sections);
    document.has_headers = !reader.headers.is_empty();
    document.has_footers = !reader.footers.is_empty();
    document.headers = reader.headers;
    document.footers = reader.footers;
    document.skipped = reader.skipped;
    Ok(document)
}

/// The styles of the document, wherever they are.
fn stylesheet(archive: &Archive) -> Stylesheet {
    let mut styles = Vec::new();
    for (kind, family) in [
        (kind::PARAGRAPH_STYLE, Family::Paragraph),
        (kind::CHARACTER_STYLE, Family::Character),
        (kind::SECTION_STYLE, Family::Layout),
    ] {
        for id in archive.of_kind(kind) {
            let Some(message) = archive.get_of(id, kind) else {
                continue;
            };
            let info = message.message(1).unwrap_or_default();
            let mut properties = Vec::new();
            if family == Family::Layout {
                if let Some(columns) = message.message(11).and_then(|m| m.message(7)) {
                    properties.extend(columns_property(columns));
                }
            } else if let Some(character) = message.message(11) {
                character_properties(character, &mut properties);
            }
            if family == Family::Paragraph
                && let Some(paragraph) = message.message(12)
            {
                paragraph_properties(paragraph, &mut properties);
            }
            styles.push(Style {
                family,
                id: Some(style_ident(id)),
                ident: Some(style_ident(id)),
                name: info.string(2).map(str::to_owned),
                parent: info.reference(3).map(style_ident),
                properties: Properties(properties),
            });
        }
    }
    let list_styles = archive
        .of_kind(kind::LIST_STYLE)
        .into_iter()
        .filter_map(|id| Some(list_style(id, archive.get_of(id, kind::LIST_STYLE)?)))
        .collect();
    Stylesheet::new(styles, list_styles)
}

/// The bullet of a level whose bullet is a picture the reader cannot
/// find.
const BULLET: &str = "\u{2022}";

/// A list style: field 1 its name and parent, and for each level its
/// kind of label (11: none, picture, bullet or number), the indent of
/// its text (12) and of its label (13), the size of its label (14), the
/// format of its number (15), its bullet (16) and whether its number
/// shows those of the levels above (25).
fn list_style(id: u64, m: Message<'_>) -> ListStyle {
    let info = m.message(1).unwrap_or_default();
    let kinds = m.uints(11);
    let formats = m.uints(15);
    let bullets = m.strings(16);
    let tiered = m.uints(25);
    let labels = (!kinds.is_empty()).then(|| {
        kinds
            .iter()
            .enumerate()
            .map(|(level, kind)| match kind {
                1 => ListLabel::Image(None),
                2 => ListLabel::Text {
                    kind: "bullet".into(),
                    format: bullets
                        .get(level)
                        .filter(|b| !b.is_empty())
                        .cloned()
                        .unwrap_or_else(|| BULLET.into()),
                    first: 1,
                },
                3 => {
                    let format = formats.get(level).copied().unwrap_or_default();
                    let kind = match format / 3 {
                        1 => "upper-roman",
                        2 => "lower-roman",
                        3 => "upper-alpha",
                        4 => "lower-alpha",
                        _ => "decimal",
                    };
                    let label = match format % 3 {
                        1 => "(%L)",
                        2 => "%L)",
                        _ => "%L.",
                    };
                    let above = if tiered.get(level).is_some_and(|t| *t != 0) {
                        "%P"
                    } else {
                        ""
                    };
                    ListLabel::Text {
                        kind: kind.into(),
                        format: format!("{above}{label}"),
                        first: 1,
                    }
                }
                _ => ListLabel::None,
            })
            .collect()
    });
    let lengths = |n| {
        let values: Vec<f64> = m.floats(n).into_iter().map(f64::from).collect();
        (!values.is_empty()).then_some(values)
    };
    let geometries: Vec<ListLabelGeometry> = m
        .messages(14)
        .map(|g| ListLabelGeometry {
            scale: g.float(1).map_or(1.0, f64::from),
            offset: g.float(2).map_or(0.0, f64::from),
            scale_with_text: g.bool(3).unwrap_or(true),
        })
        .collect();
    ListStyle {
        id: Some(style_ident(id)),
        ident: Some(style_ident(id)),
        name: info.string(2).map(str::to_owned),
        parent: info.reference(3).map(style_ident),
        labels,
        geometries: (!geometries.is_empty()).then_some(geometries),
        text_indents: lengths(12),
        label_indents: lengths(13),
    }
}

/// The columns of a section style: as many of the same width (field 1:
/// their number, 1, and the space between them, 2), or each its own
/// (field 2: the width of the first, 1, and for each next one, 2, the
/// space before it, 1, and its width, 2), as parts of the width of the
/// text.
fn columns_property(m: Message<'_>) -> Option<(String, Value)> {
    let part = |v: Option<f32>| f64::from(v.unwrap_or_default()).clamp(0.0, 1.0);
    if let Some(equal) = m.message(1) {
        let count = equal.uint(1).unwrap_or(1).clamp(1, 10) as usize;
        let spacing = part(equal.float(2));
        let width = ((1.0 - (count - 1) as f64 * spacing) / count as f64).max(0.0);
        let columns = (0..count)
            .map(|i| (width, if i + 1 < count { spacing } else { 0.0 }))
            .collect();
        return Some((
            "columns".into(),
            Value::Columns {
                equal: true,
                columns,
            },
        ));
    }
    let own = m.message(2)?;
    let mut columns = vec![(part(own.float(1)), 0.0)];
    for next in own.messages(2).take(9) {
        if let Some(last) = columns.last_mut() {
            last.1 = part(next.float(1));
        }
        columns.push((part(next.float(2)), 0.0));
    }
    Some((
        "columns".into(),
        Value::Columns {
            equal: false,
            columns,
        },
    ))
}

/// A color (`TSP.Color`): its red, green, blue and opacity in fields 3
/// to 6.
fn color(message: Message<'_>) -> Option<Color> {
    let part = |n| message.float(n).map(f64::from);
    Some(Color {
        r: part(3)?,
        g: part(4)?,
        b: part(5)?,
        a: part(6).unwrap_or(1.0),
    })
}

fn number(out: &mut Vec<(String, Value)>, name: &str, value: Option<f64>) {
    if let Some(value) = value {
        out.push((name.to_owned(), Value::Number(value)));
    }
}

fn flag(value: Option<bool>) -> Option<f64> {
    value.map(|v| f64::from(u8::from(v)))
}

/// The character properties of a style.
fn character_properties(m: Message<'_>, out: &mut Vec<(String, Value)>) {
    let float = |n| m.float(n).map(f64::from);
    number(out, "bold", flag(m.bool(1)));
    number(out, "italic", flag(m.bool(2)));
    number(out, "fontSize", float(3));
    if let Some(name) = m.string(5) {
        out.push(("fontName".into(), Value::String(name.to_owned())));
    }
    if let Some(c) = m.message(7).and_then(color) {
        out.push(("fontColor".into(), Value::Color(c)));
    }
    number(out, "superscript", m.uint(10).map(|v| v as f64));
    // None, single or double.
    number(out, "underline", m.uint(11).map(|v| v as f64));
    number(out, "strikethru", m.uint(12).map(|v| v as f64));
    number(out, "capitalization", m.uint(13).map(|v| v as f64));
    number(out, "baselineShift", float(14));
    number(
        out,
        "outline",
        float(19).map(|w| f64::from(u8::from(w > 0.0))),
    );
    if let Some(c) = m.message(26).and_then(color) {
        out.push(("textBackground".into(), Value::Color(c)));
    }
    number(out, "tracking", float(27));
}

/// The paragraph properties of a style.
fn paragraph_properties(m: Message<'_>, out: &mut Vec<(String, Value)>) {
    let float = |n| m.float(n).map(f64::from);
    // Left, right, centre, justified; natural (4) is left, and is the
    // start of the line, on the right from right to left (W071).
    number(
        out,
        "alignment",
        m.uint(1).map(|a| if a > 3 { 0.0 } else { a as f64 }),
    );
    if m.uint(1) == Some(4) {
        out.push(("alignmentNatural".into(), Value::Number(1.0)));
    }
    if let Some(c) = m.message(6).and_then(color) {
        out.push(("paragraphFill".into(), Value::Color(c)));
    }
    number(out, "firstLineIndent", float(7));
    number(out, "hyphenate", flag(m.bool(8)));
    number(out, "keepLinesTogether", flag(m.bool(9)));
    number(out, "keepWithNext", flag(m.bool(10)));
    number(out, "leftIndent", float(11));
    if let Some(spacing) = m.message(13)
        && let Some(amount) = spacing.float(2)
    {
        let mode = match spacing.uint(1) {
            None | Some(0) => LineSpacingMode::Relative,
            Some(1) => LineSpacingMode::Minimum,
            Some(2) => LineSpacingMode::Absolute,
            Some(4) => LineSpacingMode::Between,
            Some(other) => LineSpacingMode::Other(other.to_string()),
        };
        out.push((
            "lineSpacing".into(),
            Value::LineSpacing {
                mode,
                amount: f64::from(amount),
            },
        ));
    }
    number(out, "pageBreakBefore", flag(m.bool(14)));
    number(out, "rightIndent", float(19));
    number(out, "spaceAfter", float(20));
    number(out, "spaceBefore", float(21));
    if let Some(tabs) = m.message(25) {
        let tabs = tabs
            .messages(1)
            .filter_map(|tab| {
                Some(Tab {
                    position: f64::from(tab.float(1)?),
                    align: "left".into(),
                    leader: None,
                })
            })
            .collect();
        out.push(("tabs".into(), Value::Tabs(tabs)));
    }
    number(out, "widowControl", flag(m.bool(26)));
}

/// The entries of a table of a text, by position.
fn table<'a>(text: Message<'a>, number: u32) -> Vec<(usize, Message<'a>)> {
    let mut entries: Vec<(usize, Message<'a>)> = text
        .message(number)
        .into_iter()
        .flat_map(|t| t.messages(1))
        .filter_map(|e| Some((usize::try_from(e.uint(1)?).ok()?, e)))
        .collect();
    entries.sort_by_key(|(at, _)| *at);
    entries
}

/// The entries of a table that start at a position, taken from its
/// front.
fn starting<'a, 'b>(
    entries: &'b [(usize, Message<'a>)],
    next: &mut usize,
    at: usize,
) -> &'b [(usize, Message<'a>)] {
    let from = *next;
    while entries.get(*next).is_some_and(|(p, _)| *p <= at) {
        *next += 1;
    }
    entries.get(from..*next).unwrap_or_default()
}

struct Reader<'a> {
    archive: &'a Archive,
    notes: Vec<Vec<Paragraph>>,
    depth: usize,
    /// How many objects the text being read is inside: the text of an
    /// object has none of what only the body has, its sections, columns
    /// and notes.
    in_object: usize,
    /// How many more objects may be read, against a document whose
    /// groups name the same objects again and again.
    budget: usize,
    /// How many cells the tables read so far hold, against a document
    /// that places one table again and again (S-022).
    cells: usize,
    /// How many more bytes of text the cells of tables may hold, against
    /// cells that all name one long text (S-021).
    cell_text: usize,
    /// Each table read, by its model, with the cells and the bytes of
    /// text it took: a table placed again is not read again (S-022).
    tables: std::collections::HashMap<u64, (crate::pages::Table, usize, usize)>,
    /// Each list of a table read, by its object (S-022).
    lists: std::collections::HashMap<u64, std::rc::Rc<tables::List<'a>>>,
    /// What was left out, by the names that the reader of Pages '09
    /// gives it, and how many times.
    skipped: Vec<(String, usize)>,
    /// The styles of paragraphs in a list: each paragraph style with the
    /// list style it is in, which the text gives apart.
    listed: Vec<Style>,
    /// The sections, as section styles, by their page masters.
    sections: Vec<Style>,
    /// The headers and footers, named as Pages '09 names those of a
    /// section, after the identifier of its style.
    headers: Vec<(String, Vec<Paragraph>)>,
    footers: Vec<(String, Vec<Paragraph>)>,
    /// The files of the package, by their identifier.
    files: std::collections::HashMap<u64, String>,
    /// The objects in the line of the text, by the identifier of their
    /// attachment.
    attachments: Vec<(String, crate::pages::Drawable)>,
}

/// What the runs of a text are in.
#[derive(Clone, Default, PartialEq)]
struct Attrs {
    style: Option<String>,
    link: Option<String>,
}

impl Reader<'_> {
    /// Puts a paragraph in the list of this style, through a style of
    /// its own whose parent is its paragraph style, as Pages '09 keeps
    /// the list style of a paragraph.
    fn in_list(&mut self, paragraph: &mut Paragraph, list: Option<u64>) {
        let Some(list) = list else { return };
        let Some(message) = self.archive.get_of(list, kind::LIST_STYLE) else {
            return;
        };
        let parent = paragraph.style.clone();
        let ident = format!("{}+list-{list}", parent.as_deref().unwrap_or("none"));
        if !self
            .listed
            .iter()
            .any(|s| s.ident.as_deref() == Some(&ident))
        {
            let kinds = message.uints(11);
            let info = message.message(1).unwrap_or_default();
            self.listed.push(Style {
                family: Family::Paragraph,
                id: Some(ident.clone()),
                ident: Some(ident.clone()),
                name: None,
                parent,
                properties: Properties(vec![(
                    "listStyle".into(),
                    Value::ListStyle {
                        name: info.string(2).map(str::to_owned),
                        labels: kinds.iter().any(|k| *k != 0),
                        images: kinds.contains(&1),
                        id: Some(style_ident(list)),
                        ident: Some(style_ident(list)),
                    },
                )]),
            });
        }
        paragraph.style = Some(ident);
    }

    /// The section of a page master (type 10011), made the first time:
    /// whether it keeps the headers and footers of the section before
    /// (field 17), and its headers and footers (objects of type 10143 in
    /// fields 23 to 25, each with the texts of its headers in field 1 and
    /// of its footers in field 2), as the import filter of LibreOffice
    /// reads them: those of first pages, of left pages and of all pages.
    /// The identifier of its style, or none when it is no page master.
    ///
    /// Each section that starts at a page master has a style of its own,
    /// even when another section has the same page master, so that each
    /// has its headers and footers.
    fn section(&mut self, id: u64) -> Option<String> {
        let master = self.archive.get_of(id, kind::PAGE_MASTER)?;
        let uses = self
            .sections
            .iter()
            .filter(|s| {
                s.ident.as_deref().is_some_and(|i| {
                    i == style_ident(id) || i.starts_with(&format!("{}.", style_ident(id)))
                })
            })
            .count();
        let ident = match uses {
            0 => style_ident(id),
            n => format!("{}.{n}", style_ident(id)),
        };
        // Without the field, a section keeps the headers and footers of
        // the one before, as a new section of Pages does.
        let previous = master.bool(17).unwrap_or(true);
        let mut properties = vec![(
            "inheritPreviousHF".to_owned(),
            Value::Number(f64::from(u8::from(previous))),
        )];
        let mut first = false;
        let mut left = false;
        for (number, pages) in [(23, "first"), (24, "even"), (25, "odd")] {
            let Some(parts) = master
                .reference(number)
                .and_then(|hf| self.archive.get_of(hf, kind::HEADERS_AND_FOOTERS))
            else {
                continue;
            };
            // Headers of their own for first or left pages, even empty
            // ones, as a title page without a header.
            first |= pages == "first";
            left |= pages == "even";
            for (field, kind) in [(1, "header"), (2, "footer")] {
                let texts: Vec<u64> = parts.messages(field).filter_map(|t| t.uint(1)).collect();
                let paragraphs: Vec<Paragraph> =
                    texts.into_iter().flat_map(|t| self.text(t)).collect();
                if paragraphs.iter().all(|p| p.runs.is_empty()) {
                    continue;
                }
                let name = format!("{ident}-{pages}-page-{kind}");
                match kind {
                    "header" => self.headers.push((name, paragraphs)),
                    _ => self.footers.push((name, paragraphs)),
                }
            }
        }
        // Pages 15.4 keeps the three sets of headers in every master and
        // says in fields of their own whether the first page shows none
        // (28: Hide on First Page of Section) and whether left and right
        // pages differ (19), each 1 with its option on, as documents with
        // one option at a time show; a file without them is different
        // where it has headers of their own (B-097).
        if master.uint(19).is_some() || master.uint(28).is_some() {
            first = false;
            left = master.uint(19) == Some(1);
            properties.push((
                "pageMasterHideFirst".to_owned(),
                Value::Number(f64::from(u8::from(master.uint(28) == Some(1)))),
            ));
        }
        for (name, set) in [
            ("pageMasterFirstPageDifferent", first),
            ("pageMasterLeftRightPagesDifferent", left),
        ] {
            properties.push((name.to_owned(), Value::Number(f64::from(u8::from(set)))));
        }
        self.sections.push(Style {
            family: Family::Section,
            id: Some(ident.clone()),
            ident: Some(ident.clone()),
            name: None,
            parent: None,
            properties: Properties(properties),
        });
        Some(ident)
    }

    fn skip(&mut self, name: &str) {
        match self.skipped.iter_mut().find(|(n, _)| n == name) {
            Some((_, count)) => *count += 1,
            None => self.skipped.push((name.to_owned(), 1)),
        }
    }

    /// The paragraphs of a text, by the identifier of its object.
    fn text(&mut self, id: u64) -> Vec<Paragraph> {
        let archive = self.archive;
        let text = match archive.get(id) {
            Some((kind::TEXT_REF, m)) => {
                m.reference(1).and_then(|id| archive.get_of(id, kind::TEXT))
            }
            Some((kind::TEXT, m)) => Some(m),
            _ => None,
        };
        let Some(text) = text else {
            return Vec::new();
        };
        if self.depth >= MAX_DEPTH {
            return Vec::new();
        }
        self.depth += 1;
        let paragraphs = self.read_text(text);
        self.depth -= 1;
        paragraphs
    }

    fn read_text(&mut self, text: Message<'_>) -> Vec<Paragraph> {
        let archive = self.archive;
        // A part that is not UTF-8 keeps its place, so that the positions
        // after it still fall where they should.
        let string: String = text
            .fields()
            .filter_map(|(n, w)| match w {
                crate::iwa::proto::Wire::Bytes(b) if n == 3 => Some(String::from_utf8_lossy(b)),
                _ => None,
            })
            .collect();
        let styles = table(text, 5);
        let levels = table(text, 6);
        let lists = table(text, 7);
        let mut list = None;
        let characters = table(text, 8);
        let attachments = table(text, 9);
        let links = table(text, 11);
        let notes = table(text, 16);
        // The readings of runs (18), and the direction of each paragraph
        // (24: 1 from right to left), as Pages 15.4 saves them (B-097).
        let rubies = table(text, 18);
        let directions = table(text, 24);
        let mut ruby: Option<std::sync::Arc<str>> = None;
        let mut rtl = false;
        let comments = table(text, 23);
        // The page masters of the body: where each section starts, with
        // its headers and footers.
        let masters = if self.depth == 1 && self.in_object == 0 {
            table(text, 17)
        } else {
            Vec::new()
        };
        let layouts = if self.depth == 1 && self.in_object == 0 {
            table(text, 12)
        } else {
            Vec::new()
        };
        let mut next = [0usize; 12];
        let mut paragraphs = Vec::new();
        let mut paragraph = Paragraph::default();
        let mut attrs = Attrs::default();
        let mut at = 0usize;
        for c in string.chars() {
            let here = at;
            at += c.len_utf16();
            if let Some((_, e)) = starting(&styles, &mut next[0], here).last() {
                paragraph.style = e.reference(2).map(style_ident);
            }
            if let Some((_, e)) = starting(&levels, &mut next[1], here).last() {
                paragraph.list_level = e.uint(2).map_or(0, |l| l.min(8) as u8);
            }
            if let Some((_, e)) = starting(&masters, &mut next[8], here).last()
                && let Some(id) = e.reference(2)
            {
                paragraph.section = self.section(id);
            }
            if let Some((_, e)) = starting(&layouts, &mut next[9], here).last()
                && let Some(id) = e.reference(2)
            {
                paragraph.layout = Some(style_ident(id));
            }
            if let Some((_, e)) = starting(&lists, &mut next[7], here).last() {
                list = e.reference(2);
            }
            if let Some((_, e)) = starting(&directions, &mut next[11], here).last() {
                rtl = e.uint(2) == Some(1);
            }
            paragraph.right_to_left = rtl;
            if let Some((_, e)) = starting(&rubies, &mut next[10], here).last() {
                ruby = e
                    .reference(2)
                    .and_then(|id| archive.get_of(id, kind::RUBY))
                    .and_then(|r| r.string(2))
                    .filter(|r| !r.is_empty())
                    .map(std::sync::Arc::from);
            }
            if let Some((_, e)) = starting(&characters, &mut next[2], here).last() {
                attrs.style = e.reference(2).map(style_ident);
            }
            if let Some((_, e)) = starting(&links, &mut next[3], here).last() {
                attrs.link = e
                    .reference(2)
                    .and_then(|id| archive.get_of(id, kind::LINK))
                    .and_then(|link| link.string(2))
                    .map(str::to_owned);
            }
            // The objects in the text stand at a character of their own.
            let object = c == FIELD;
            let mut field = None;
            for (_, e) in starting(&attachments, &mut next[4], here) {
                let Some(id) = e.reference(2).filter(|_| object) else {
                    continue;
                };
                match self.attachment(id) {
                    Some(found) => field = field.or(Some(found)),
                    None => self.skip("attachment"),
                }
            }
            for (_, e) in starting(&comments, &mut next[6], here) {
                if e.message(2).is_some() {
                    self.skip("annotation");
                }
            }
            // Notes are of the body: a note in a note is left out.
            for (_, e) in starting(&notes, &mut next[5], here) {
                if field.is_some() || !object || self.depth != 1 || self.in_object != 0 {
                    continue;
                }
                match e.reference(2).and_then(|id| archive.get_of(id, kind::NOTE)) {
                    Some(note) => {
                        let body = note.reference(2).map(|t| self.text(t)).unwrap_or_default();
                        self.notes.push(body);
                        field = Some(Field::Note { mark: None });
                    }
                    None => self.skip("footnote"),
                }
            }
            if let Some(field) = field {
                paragraph.runs.push(Run {
                    style: attrs.style.clone(),
                    link: attrs.link.clone(),
                    field: Some(field),
                    text: FIELD.to_string(),
                    ..Run::default()
                });
                continue;
            }
            // A section break ends its paragraph, and starts a page
            // unless a section starts after it.
            let ends = matches!(c, '\n' | '\u{2029}' | '\u{4}');
            let shown = match c {
                '\n' | '\u{2029}' => None,
                '\u{4}' => {
                    let starts = masters.iter().any(|(p, e)| {
                        *p == at
                            && e.reference(2)
                                .is_some_and(|id| archive.get_of(id, kind::PAGE_MASTER).is_some())
                    });
                    (!starts).then_some(PAGE_BREAK)
                }
                '\r' | LINE_BREAK => Some(LINE_BREAK),
                '\u{5}' => Some(PAGE_BREAK),
                '\u{c}' => Some(COLUMN_BREAK),
                '\t' => Some('\t'),
                c if c < ' ' || c == FIELD => None,
                c => Some(c),
            };
            if let Some(shown) = shown {
                match paragraph.runs.last_mut() {
                    Some(run)
                        if run.field.is_none()
                            && run.style == attrs.style
                            && run.link == attrs.link
                            && run.ruby == ruby =>
                    {
                        run.text.push(shown);
                    }
                    _ => paragraph.runs.push(Run {
                        style: attrs.style.clone(),
                        link: attrs.link.clone(),
                        ruby: ruby.clone(),
                        text: shown.to_string(),
                        ..Run::default()
                    }),
                }
            }
            if ends {
                let style = paragraph.style.clone();
                let level = paragraph.list_level;
                self.in_list(&mut paragraph, list);
                paragraphs.push(std::mem::replace(
                    &mut paragraph,
                    Paragraph {
                        style,
                        list_level: level,
                        ..Paragraph::default()
                    },
                ));
            }
        }
        // A section that starts at the end, after a section break, is
        // an empty paragraph of its own.
        if let Some((_, e)) = starting(&masters, &mut next[8], at).last()
            && let Some(id) = e.reference(2)
            && let Some(section) = self.section(id)
        {
            paragraph.section = Some(section);
        }
        if let Some((_, e)) = starting(&directions, &mut next[11], at).last() {
            rtl = e.uint(2) == Some(1);
        }
        paragraph.right_to_left = rtl;
        if !paragraph.runs.is_empty() || paragraphs.is_empty() || paragraph.section.is_some() {
            self.in_list(&mut paragraph, list);
            paragraphs.push(paragraph);
        }
        paragraphs
    }

    /// The field of an object in the text.
    fn attachment(&mut self, id: u64) -> Option<Field> {
        let (kind, message) = self.archive.get(id)?;
        match kind {
            object::ATTACHMENT => self.attached(message, id).map(|id| Field::Object { id }),
            kind::NOTE_START => Some(Field::NoteMark),
            kind::PAGE_FIELD => match message.message(1)?.uint(2) {
                Some(0) | None => Some(Field::PageNumber { format: None }),
                Some(1) => Some(Field::PageCount { format: None }),
                _ => None,
            },
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::iwa::archive::write_archive;
    use crate::iwa::proto::Writer;

    fn entry(at: u64, id: u64) -> Writer {
        Writer::new().uint(1, at).reference(2, id)
    }

    fn table(entries: &[Writer]) -> Writer {
        entries.iter().fold(Writer::new(), |t, e| t.message(1, e))
    }

    #[test]
    fn reads_the_text_its_styles_and_notes() {
        let red = Writer::new()
            .float(3, 1.0)
            .float(4, 0.0)
            .float(5, 0.0)
            .float(6, 1.0);
        let body_style = Writer::new()
            .message(1, &Writer::new().string(2, "Body"))
            .message(11, &Writer::new().float(3, 11.0).string(5, "Helvetica"))
            .message(
                12,
                &Writer::new()
                    .uint(1, 3)
                    .float(21, 6.0)
                    .message(13, &Writer::new().uint(1, 2).float(2, 18.0)),
            );
        let heading = Writer::new()
            .message(1, &Writer::new().string(2, "Heading").reference(3, 20))
            .message(11, &Writer::new().bool(1, true));
        let emphasis = Writer::new().message(11, &Writer::new().bool(2, true).message(7, &red));
        // "Title\nA café, bold 😀 and a note.\x0e" with the note at its end.
        let text = "Title\nA café 😀 link\u{fffc} next\u{2028}line";
        let note_at = text.encode_utf16().position(|u| u == 0xfffc).unwrap() as u64;
        let link_at = note_at - 4;
        let body = Writer::new()
            .string(3, text)
            .message(5, &table(&[entry(0, 21), entry(6, 20)]))
            .message(8, &table(&[entry(8, 22), Writer::new().uint(1, 12)]))
            .message(
                11,
                &table(&[entry(link_at, 30), Writer::new().uint(1, note_at)]),
            )
            .message(16, &table(&[entry(note_at, 40)]));
        let note_text = Writer::new()
            .string(3, "\u{fffc}The note.")
            .message(9, &table(&[entry(0, 42)]));
        let document = Writer::new()
            .reference(4, 10)
            .float(30, 595.0)
            .float(31, 842.0)
            .float(32, 50.0);
        let bytes = write_archive(&[
            (1, kind::DOCUMENT, document),
            (10, kind::TEXT, body),
            (20, kind::PARAGRAPH_STYLE, body_style),
            (21, kind::PARAGRAPH_STYLE, heading),
            (22, kind::CHARACTER_STYLE, emphasis),
            (
                30,
                kind::LINK,
                Writer::new().string(2, "https://example.org"),
            ),
            (40, kind::NOTE, Writer::new().reference(2, 41)),
            (41, kind::TEXT, note_text),
            (42, kind::NOTE_START, Writer::new()),
        ]);
        let mut archive = Archive::new();
        archive.add(&bytes).unwrap();
        let document = read(&archive).unwrap();
        assert_eq!(document.page.width, 595.0);
        assert_eq!(document.page.height, 842.0);
        assert_eq!(document.page.left, 50.0);
        assert_eq!(document.page.top, 72.0);
        let body = &document.body;
        assert_eq!(body.len(), 2);
        assert_eq!(body[0].style.as_deref(), Some("iwa-21"));
        assert_eq!(body[0].runs[0].text, "Title");
        assert_eq!(body[1].style.as_deref(), Some("iwa-20"));
        let runs: Vec<(&str, Option<&str>, Option<&str>)> = body[1]
            .runs
            .iter()
            .map(|r| (r.text.as_str(), r.style.as_deref(), r.link.as_deref()))
            .collect();
        assert_eq!(
            runs,
            [
                ("A ", None, None),
                ("café", Some("iwa-22"), None),
                (" 😀 ", None, None),
                ("link", None, Some("https://example.org")),
                ("\u{fffc}", None, None),
                (" next\u{2028}line", None, None),
            ]
        );
        assert_eq!(body[1].runs[4].field, Some(Field::Note { mark: None }));
        assert_eq!(document.notes.len(), 1);
        let note = &document.notes[0][0];
        assert_eq!(note.runs[0].field, Some(Field::NoteMark));
        assert_eq!(note.runs[1].text, "The note.");
        let sheet = &document.stylesheet;
        let body_style = sheet.find("iwa-20").unwrap();
        assert_eq!(body_style.name.as_deref(), Some("Body"));
        assert_eq!(body_style.properties.number("fontSize"), Some(11.0));
        assert_eq!(body_style.properties.string("fontName"), Some("Helvetica"));
        assert_eq!(body_style.properties.number("alignment"), Some(3.0));
        assert_eq!(body_style.properties.number("spaceBefore"), Some(6.0));
        assert!(matches!(
            body_style.properties.get("lineSpacing"),
            Some(Value::LineSpacing { mode: LineSpacingMode::Absolute, amount }) if *amount == 18.0
        ));
        let heading = sheet.find("iwa-21").unwrap();
        assert_eq!(heading.parent.as_deref(), Some("iwa-20"));
        assert_eq!(
            sheet.parent(heading).map(|s| s.name.as_deref()),
            Some(Some("Body"))
        );
        let emphasis = sheet.find("iwa-22").unwrap();
        assert_eq!(emphasis.family, Family::Character);
        assert!(matches!(
            emphasis.properties.get("fontColor"),
            Some(Value::Color(Color { r, .. })) if *r == 1.0
        ));
    }

    #[test]
    fn double_lines_and_the_size_of_the_paper_are_kept() {
        let style = Writer::new().message(11, &Writer::new().uint(11, 2).uint(12, 1));
        // Landscape, and no orientation saved.
        let bytes = write_archive(&[
            (
                1,
                kind::DOCUMENT,
                Writer::new().float(30, 842.0).float(31, 595.0),
            ),
            (20, kind::CHARACTER_STYLE, style),
        ]);
        let mut archive = Archive::new();
        archive.add(&bytes).unwrap();
        let document = read(&archive).unwrap();
        assert_eq!((document.page.width, document.page.height), (842.0, 595.0));
        let style = document.stylesheet.find("iwa-20").unwrap();
        assert_eq!(style.properties.number("underline"), Some(2.0));
        assert_eq!(style.properties.number("strikethru"), Some(1.0));
    }

    #[test]
    fn refuses_a_document_of_another_app() {
        let mut archive = Archive::new();
        archive
            .add(&write_archive(&[(1, 1, Writer::new())]))
            .unwrap();
        assert!(matches!(read(&archive), Err(IworkError::WrongType(_))));
        assert!(matches!(read(&Archive::new()), Err(IworkError::Missing(_))));
    }

    #[test]
    fn what_is_left_out_is_counted() {
        // An object in the line, a comment, and two objects on a page.
        let body = Writer::new()
            .string(3, "a\u{fffc}b")
            .message(9, &table(&[entry(1, 50)]))
            .message(23, &table(&[entry(0, 51), Writer::new().uint(1, 2)]));
        let page = Writer::new()
            .uint(1, 0)
            .message(4, &Writer::new().reference(1, 60))
            .message(4, &Writer::new().reference(1, 61));
        let bytes = write_archive(&[
            (
                1,
                kind::DOCUMENT,
                Writer::new().reference(4, 10).reference(3, 11),
            ),
            (10, kind::TEXT, body),
            (11, kind::PAGE_GROUP, Writer::new().message(1, &page)),
            (50, 2003, Writer::new()),
        ]);
        let mut archive = Archive::new();
        archive.add(&bytes).unwrap();
        let document = read(&archive).unwrap();
        assert_eq!(document.body[0].runs[0].text, "ab");
        let mut skipped = document.skipped.clone();
        skipped.sort();
        assert_eq!(
            skipped,
            [
                ("annotation".to_owned(), 1),
                ("attachment".to_owned(), 1),
                ("drawables".to_owned(), 2),
            ]
        );
    }

    #[test]
    fn a_note_in_a_note_is_not_followed() {
        // A note whose text refers to itself.
        let note_text = Writer::new()
            .string(3, "\u{fffc}")
            .message(16, &table(&[entry(0, 40)]));
        let bytes = write_archive(&[
            (1, kind::DOCUMENT, Writer::new().reference(4, 41)),
            (40, kind::NOTE, Writer::new().reference(2, 41)),
            (41, kind::TEXT, note_text),
        ]);
        let mut archive = Archive::new();
        archive.add(&bytes).unwrap();
        let document = read(&archive).unwrap();
        assert_eq!(document.notes.len(), 1);
        assert!(document.notes[0][0].runs.is_empty());
    }
}

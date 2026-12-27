// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Word documents (`.docx`) into the model (W170, DOC-23).
//!
//! `desk-ooxml` reads the package into a [`w::WordDocument`], which this
//! module turns into the ODF text document of `desk-odf`, as the reader of
//! ODF would have read it, and [`crate::odt::import`] makes the document
//! of that, as it does for an ODT file. So a Word document comes in with
//! all that the import of ODF knows: styles, lists, sections with their
//! headers and footers, notes, comments with their replies, tracked
//! insertions and deletions, bookmarks, links, fields, tables,
//! pictures, charts (B-366), and shapes and text boxes with their text (W170).
//!
//! Word and ODF are close: both have common styles over direct
//! formatting, which become the common and the automatic styles of ODF.
//! Where they differ, this module does what Word shows:
//!
//! - A list of Word is a definition (`w:abstractNum`) that paragraphs
//!   name through an instance (`w:num`); the instances of one definition
//!   count on together, unless one starts again at a number. Each
//!   definition becomes a list style, an instance that starts again sets
//!   the number of its first item, and one that changes a level overrides
//!   the level of its items.
//! - A section of Word ends with the paragraph that holds its properties;
//!   a section of ODF starts with the paragraph that names its style. A
//!   section that names no headers and footers has those of the section
//!   before.
//! - A tracked deletion of Word keeps its text in its place; in ODF it is
//!   a mark where the text was, and the region of the change holds the
//!   text, as [`crate::odt`] writes it.
//! - A break of the page or of the column inside a paragraph starts a
//!   paragraph of its own, as Desk keeps breaks before paragraphs.
//!
//! What the model cannot hold is left out and logged: changes of
//! formatting, which are kept as accepted, pictures in formats that Desk
//! does not draw, as EMF, fields that Desk does not have, whose text is
//! kept, and tables in tables, whose text is kept.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use desk_model::{BorderStyle, Document, Frame, Length, LineColor, Picture, Rgba, TextOutline};
use desk_odf as odf;
use desk_ooxml as w;
use desk_ooxml::chart::Fill;

use crate::FilterError;
use crate::log::{Content, ImportLog, Warning};
use crate::numbers;
use crate::odt::{TextFills, chart_picture};
use crate::office::units::color;
use crate::office::{charts, fills, pictures, shapes, units};
use crate::picture::{OBJECT_MAX_SIDE, picture_within};

/// The most columns a table of Word gets: a span of millions would
/// otherwise make as many cells in each row.
const MAX_COLUMNS: usize = 1024;

/// Reads a Word document.
pub fn read_docx(bytes: &[u8]) -> Result<Document, FilterError> {
    Ok(read_docx_logged(bytes)?.0)
}

/// Reads a Word document, with what was left out.
pub fn read_docx_logged(bytes: &[u8]) -> Result<(Document, ImportLog), FilterError> {
    let word = w::read_docx(bytes)?;
    let (source, log) = convert(&word);
    let document = crate::odt::import(&source)?;
    Ok((document, log))
}

/// The ODF text document of a Word document, with what was left out.
pub(crate) fn convert(word: &w::WordDocument) -> (odf::TextDocument, ImportLog) {
    let mut converter = Converter::new(word);
    converter.styles();
    converter.lists();
    converter.body();
    converter.settings();
    // The letters have no pictures.
    (converter.fills).finish(&mut converter.out, &mut Vec::new());
    (converter.out, converter.log)
}

/// A length of Word in twips, in points.
fn twips(value: i64) -> odf::Length {
    odf::Length(value as f64 / 20.0)
}

/// The name shown of a style of Word: the names of its own styles are in
/// lower case, as `heading 1`, and it shows them as `Heading 1`.
fn shown_name(name: &str) -> String {
    if name.chars().any(char::is_uppercase) {
        return name.to_owned();
    }
    name.split(' ')
        .map(|word| {
            let mut chars = word.chars();
            match chars.next() {
                Some(first) => first.to_uppercase().chain(chars).collect(),
                None => String::new(),
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// The text properties of ODF for the formatting of text of Word.
fn text_properties(r: &w::RunProps) -> odf::TextProperties {
    let mut t = odf::TextProperties {
        font_family: r.font.clone(),
        font_size: r.size.map(|s| odf::Length(f64::from(s) / 2.0)),
        font_weight: r.bold.map(|b| if b { 700 } else { 400 }),
        italic: r.italic,
        underline: r.underline.map(|u| match u {
            w::Underline::None => odf::Line::None,
            w::Underline::Double => odf::Line::Double,
            _ => odf::Line::Single,
        }),
        underline_color: r.underline_color.map(|c| odf::LineColor::Color(color(c))),
        color: r.color.map(color),
        position: r.vertical.map(|v| match v {
            w::VerticalAlign::Superscript => odf::TextPosition::Super,
            w::VerticalAlign::Subscript => odf::TextPosition::Sub,
            w::VerticalAlign::Baseline => odf::TextPosition::Percent(0.0),
        }),
        small_caps: r.small_caps,
        letter_spacing: r.spacing.map(|s| twips(i64::from(s))),
        outline: match r.text_line {
            Some(Some(_)) => Some(r.text_fill == Some(Fill::None)),
            line => r.outline.or(line.map(|_| false)),
        },
        outline_line: r.text_line.flatten().and_then(|line| {
            let line = TextOutline {
                style: match line.dash {
                    w::TextDash::Solid => BorderStyle::Solid,
                    w::TextDash::Dash => BorderStyle::Dashed,
                    w::TextDash::LongDash => BorderStyle::LongDashed,
                    w::TextDash::Dot => BorderStyle::Dotted,
                    w::TextDash::RoundDot => BorderStyle::RoundDots,
                },
                color: LineColor::Custom(Rgba::rgb(line.color.0, line.color.1, line.color.2)),
                width: Some(Length::from_pt(f64::from(line.width) / 12_700.0)),
                filled: r.text_fill != Some(Fill::None),
            };
            crate::odt::odf_outline(line)
        }),
        emphasis: r.emphasis.as_deref().map(|e| {
            match e {
                "dot" => "dot above",
                "comma" => "accent above",
                "circle" => "circle above",
                "underDot" => "dot below",
                _ => "none",
            }
            .to_owned()
        }),
        shadow: r.shadow.map(|s| {
            if s {
                odf::TextShadow::Shadow {
                    dx: odf::Length(1.0),
                    dy: odf::Length(1.0),
                    blur: None,
                    color: None,
                }
            } else {
                odf::TextShadow::None
            }
        }),
        ..odf::TextProperties::default()
    };
    t.line_through = match (r.double_strike, r.strike) {
        (Some(true), _) => Some(odf::Line::Double),
        (_, Some(true)) => Some(odf::Line::Single),
        (Some(false), _) | (_, Some(false)) => Some(odf::Line::None),
        (None, None) => None,
    };
    t.transform = match r.caps {
        Some(true) => Some(odf::TextTransform::Uppercase),
        Some(false) => Some(odf::TextTransform::None),
        None => None,
    };
    t.background = match (r.shading, r.highlight) {
        (Some(c), _) => Some(odf::Background::Color(color(c))),
        (None, true) => Some(odf::Background::Color(odf::Color {
            r: 255,
            g: 255,
            b: 0,
        })),
        (None, false) => None,
    };
    if let Some(tag) = &r.language {
        let mut parts = tag.split(['-', '_']);
        t.language = parts.next().filter(|l| !l.is_empty()).map(str::to_owned);
        for part in parts {
            match part.len() {
                4 => t.script = Some(part.to_owned()),
                2 | 3 => t.country = Some(part.to_owned()),
                _ => {}
            }
        }
    }
    t
}

fn border(b: Option<w::Border>) -> Option<odf::Border> {
    let b = b?;
    Some(match b.style {
        w::BorderStyle::Nil => odf::Border::None,
        style => odf::Border::Line {
            width: odf::Length(f64::from(b.size) / 8.0),
            style: match style {
                w::BorderStyle::Dashed => odf::BorderLine::Dashed,
                w::BorderStyle::Dotted => odf::BorderLine::Dotted,
                _ => odf::BorderLine::Solid,
            },
            color: color(b.color),
        },
    })
}

/// The paragraph and text properties of ODF for the formatting of a
/// paragraph of Word.
/// `inherited_rtl` is whether the style of the paragraph, or the style a
/// style is based on, runs from right to left.
fn paragraph_properties(p: &w::ParaProps, inherited_rtl: bool) -> odf::Properties {
    // Left and right are the start and the end of a paragraph from right
    // to left, for its alignment and its indents (W071). The margins of
    // ODF are the start and the end too, as LibreOffice reads them, and
    // the alignment the side of the page.
    let rtl = p.bidi.unwrap_or(inherited_rtl);
    let mut out = odf::ParagraphProperties {
        align: p.alignment.map(|a| match a {
            w::Justification::Left if rtl => odf::TextAlign::Right,
            w::Justification::Right if rtl => odf::TextAlign::Left,
            w::Justification::Left => odf::TextAlign::Left,
            w::Justification::Center => odf::TextAlign::Center,
            w::Justification::Right => odf::TextAlign::Right,
            w::Justification::Both => odf::TextAlign::Justify,
        }),
        writing_mode: p.bidi.map(|bidi| {
            if bidi {
                odf::WritingMode::RlTb
            } else {
                odf::WritingMode::LrTb
            }
        }),
        margin_top: p.space_before.map(|s| twips(i64::from(s))),
        margin_bottom: p.space_after.map(|s| twips(i64::from(s))),
        margin_left: p.left.map(|l| twips(i64::from(l))),
        margin_right: p.right.map(|r| twips(i64::from(r))),
        text_indent: p.first_line.map(|f| twips(i64::from(f))),
        keep_with_next: p.keep_next,
        keep_together: p.keep_lines,
        break_before: p.page_break_before.map(|b| {
            if b {
                odf::Break::Page
            } else {
                odf::Break::Auto
            }
        }),
        background: p.shading.map(|c| odf::Background::Color(color(c))),
        ..odf::ParagraphProperties::default()
    };
    match p.line {
        Some(w::LineSpacing::Auto(n)) => {
            out.line_height = Some(odf::LineHeight::Percent(f64::from(n) * 100.0 / 240.0));
        }
        Some(w::LineSpacing::AtLeast(n)) => out.line_height_at_least = Some(twips(i64::from(n))),
        Some(w::LineSpacing::Exact(n)) => {
            out.line_height = Some(odf::LineHeight::Exactly(twips(i64::from(n))));
        }
        None => {}
    }
    if let Some(control) = p.widow_control {
        let lines = if control { 2 } else { 0 };
        out.widows = Some(lines);
        out.orphans = Some(lines);
    }
    if !p.tabs.is_empty() {
        out.tab_stops = Some(
            p.tabs
                .iter()
                .map(|t| {
                    let (leader_style, leader_text) = match t.leader {
                        w::TabLeader::None => (odf::LeaderStyle::None, None),
                        w::TabLeader::Dot => (odf::LeaderStyle::Dotted, Some('.')),
                        w::TabLeader::Hyphen => (odf::LeaderStyle::Dash, Some('-')),
                        w::TabLeader::Underscore => (odf::LeaderStyle::Solid, Some('_')),
                    };
                    odf::TabStop {
                        position: twips(i64::from(t.position)),
                        kind: match t.kind {
                            w::TabKind::Left => odf::TabType::Left,
                            w::TabKind::Center => odf::TabType::Center,
                            w::TabKind::Right => odf::TabType::Right,
                            w::TabKind::Decimal => odf::TabType::Char,
                        },
                        char: (t.kind == w::TabKind::Decimal).then_some('.'),
                        leader_style,
                        leader_text,
                    }
                })
                .collect(),
        );
    }
    if let Some(b) = &p.borders {
        out.border_top = border(b.top);
        out.border_bottom = border(b.bottom);
        out.border_left = border(b.left);
        out.border_right = border(b.right);
        let space = |b: Option<w::Border>| b.map(|b| odf::Length(f64::from(b.space)));
        out.padding_top = space(b.top);
        out.padding_bottom = space(b.bottom);
        out.padding_left = space(b.left);
        out.padding_right = space(b.right);
    }
    odf::Properties {
        paragraph: out,
        text: odf::TextProperties {
            hyphenate: p.suppress_hyphens.map(|s| !s),
            ..odf::TextProperties::default()
        },
        ..odf::Properties::default()
    }
}

/// How the numbers of pages are written in ODF, none for 1, 2, 3.
fn num_format(format: w::NumFormat) -> Option<String> {
    crate::odt::fields::num_format(numbers::from_word(format))
}

/// The format of numbers that the `\*` switch of a field asks for.
fn number_switch(args: &[String]) -> Option<String> {
    let at = args.iter().position(|a| a == "\\*")?;
    match args.get(at + 1)?.as_str() {
        "ROMAN" => Some("I"),
        "roman" => Some("i"),
        "ALPHABETIC" => Some("A"),
        "alphabetic" => Some("a"),
        _ => None,
    }
    .map(str::to_owned)
}

/// The picture of a date field of Word, as `dddd, d MMMM yyyy`, as a
/// pattern of Unicode (LDML), as `EEEE, d MMMM y`.
fn date_pattern(picture: &str) -> String {
    let mut out = String::new();
    let mut chars = picture.chars().peekable();
    while let Some(c) = chars.next() {
        let mut n = 1;
        if c != '\'' {
            while chars.peek() == Some(&c) {
                chars.next();
                n += 1;
            }
        }
        match c {
            'y' | 'Y' => out.push_str(if n == 2 { "yy" } else { "y" }),
            'M' => out.push_str(&"M".repeat(n.min(4))),
            'd' | 'D' if n >= 4 => out.push_str("EEEE"),
            'd' | 'D' if n == 3 => out.push_str("EEE"),
            'd' | 'D' => out.push_str(&"d".repeat(n)),
            'H' => out.push_str(&"H".repeat(n.min(2))),
            'h' => out.push_str(&"h".repeat(n.min(2))),
            'm' => out.push_str(&"m".repeat(n.min(2))),
            's' | 'S' => out.push_str(&"s".repeat(n.min(2))),
            'A' | 'a' => {
                // AM/PM, am/pm or A/P.
                while chars
                    .peek()
                    .is_some_and(|&next| next == '/' || next.is_ascii_alphabetic())
                {
                    chars.next();
                }
                out.push('a');
            }
            '\'' => {
                out.push('\'');
                for q in chars.by_ref() {
                    if q == '\'' {
                        break;
                    }
                    out.push(q);
                }
                out.push('\'');
            }
            c if c.is_ascii_alphabetic() => {
                out.push('\'');
                out.push_str(&c.to_string().repeat(n));
                out.push('\'');
            }
            c => out.push_str(&c.to_string().repeat(n)),
        }
    }
    out
}

/// A bullet of Word as Unicode has it: Word writes those of the fonts of
/// symbols, as Symbol and Wingdings, in the private area of Unicode.
fn bullet(c: char) -> char {
    match c {
        '\u{f0b7}' | '\u{f0a8}' => '\u{2022}',
        '\u{f0a7}' | '\u{f06e}' => '\u{25aa}',
        '\u{f071}' => '\u{25a1}',
        '\u{f076}' => '\u{2756}',
        '\u{f0d8}' => '\u{27a2}',
        '\u{f0fc}' => '\u{2713}',
        '\u{f000}'..='\u{f0ff}' => '\u{2022}',
        c => c,
    }
}

/// The text of some inline content, for comments: deleted text left out.
fn plain_text(content: &[w::Inline], out: &mut String) {
    for inline in content {
        match inline {
            w::Inline::Run(run) => run_text(run, out),
            w::Inline::Hyperlink { content, .. } | w::Inline::Inserted { content, .. } => {
                plain_text(content, out);
            }
            w::Inline::Field { shown, .. } => {
                for run in shown {
                    run_text(run, out);
                }
            }
            _ => {}
        }
    }
}

fn run_text(run: &w::Run, out: &mut String) {
    for content in &run.content {
        match content {
            w::RunContent::Text(text) => out.push_str(text),
            w::RunContent::Tab => out.push('\t'),
            w::RunContent::Break(_) => out.push('\n'),
            _ => {}
        }
    }
}

/// Whether a header or footer shows anything.
fn has_content(blocks: &[w::Block]) -> bool {
    blocks.iter().any(|block| match block {
        w::Block::Table(_) => true,
        w::Block::Paragraph(p) => p.content.iter().any(|inline| {
            let mut text = String::new();
            plain_text(std::slice::from_ref(inline), &mut text);
            !text.trim().is_empty() || inline_has_drawing(inline)
        }),
    })
}

fn inline_has_drawing(inline: &w::Inline) -> bool {
    match inline {
        w::Inline::Run(run) => run
            .content
            .iter()
            .any(|c| matches!(c, w::RunContent::Drawing(_))),
        w::Inline::Hyperlink { content, .. } | w::Inline::Inserted { content, .. } => {
            content.iter().any(inline_has_drawing)
        }
        w::Inline::Field { instruction, .. } => {
            // A page number, alone in a footer, shows.
            !instruction.trim().is_empty()
        }
        _ => false,
    }
}

/// The comments that the text marks, where it starts or by a reference.
fn marked_comments(blocks: &[w::Block], out: &mut HashSet<u32>) {
    fn inlines(content: &[w::Inline], out: &mut HashSet<u32>) {
        for inline in content {
            match inline {
                w::Inline::CommentStart(id) => {
                    out.insert(*id);
                }
                w::Inline::Run(run) => {
                    for c in &run.content {
                        if let w::RunContent::CommentReference(id) = c {
                            out.insert(*id);
                        }
                    }
                }
                w::Inline::Hyperlink { content, .. }
                | w::Inline::Inserted { content, .. }
                | w::Inline::Deleted { content, .. } => inlines(content, out),
                _ => {}
            }
        }
    }
    for block in blocks {
        match block {
            w::Block::Paragraph(p) => inlines(&p.content, out),
            w::Block::Table(t) => {
                for cell in t.rows.iter().flat_map(|r| &r.cells) {
                    marked_comments(&cell.content, out);
                }
            }
        }
    }
}

/// A span that is only a field.
fn mark(field: odf::Field) -> odf::Span {
    odf::Span {
        field: Some(field),
        ..odf::Span::default()
    }
}

/// How many characters the document has of a paragraph read so far: those
/// of its text, and one for each field, note and object in it.
fn characters(paragraph: &odf::Paragraph) -> usize {
    let of = |span: &odf::Span| match &span.field {
        None => span.text.chars().count(),
        Some(
            odf::Field::Annotation(_)
            | odf::Field::AnnotationEnd { .. }
            | odf::Field::Change { .. }
            | odf::Field::ChangeStart { .. }
            | odf::Field::ChangeEnd { .. },
        ) => 0,
        Some(_) => 1,
    };
    paragraph.spans.iter().map(of).sum()
}

/// Whether a paragraph has anything shown yet.
fn has_text(paragraph: &odf::Paragraph) -> bool {
    !paragraph.frames.is_empty()
        || paragraph.spans.iter().any(|s| {
            !s.text.is_empty()
                || matches!(
                    s.field,
                    Some(
                        odf::Field::Note(_)
                            | odf::Field::Object(_)
                            | odf::Field::PageNumber { .. }
                            | odf::Field::PageCount { .. }
                            | odf::Field::Date { .. }
                            | odf::Field::FileName { .. }
                            | odf::Field::Database { .. }
                            | odf::Field::PageOf { .. }
                    )
                )
        })
}

/// A paragraph that a deletion takes whole after the break before it,
/// empty, as [`crate::odt`] keeps it in the region of the deletion.
fn taken(paragraph: &odf::Paragraph) -> odf::Paragraph {
    odf::Paragraph {
        style: paragraph.style.clone(),
        outline_level: paragraph.outline_level,
        list: paragraph.list.clone(),
        section: paragraph.section.clone(),
        toc: paragraph.toc,
        toc_scope: paragraph.toc_scope.clone(),
        marks: paragraph.marks.clone(),
        ..odf::Paragraph::default()
    }
}

/// The paragraphs that one paragraph of Word becomes: more than one when
/// breaks of pages or columns are in it.
struct Pieces {
    /// Each piece, with the break before it, the last the one being
    /// written.
    pieces: Vec<(odf::Paragraph, Option<odf::Break>)>,
    /// Whether the number of a note was just met, whose space after it
    /// Desk leaves out.
    after_number: bool,
}

impl Pieces {
    fn new() -> Self {
        Self {
            pieces: vec![(odf::Paragraph::default(), None)],
            after_number: false,
        }
    }

    fn current(&mut self) -> &mut odf::Paragraph {
        if self.pieces.is_empty() {
            self.pieces.push((odf::Paragraph::default(), None));
        }
        let last = self.pieces.len() - 1;
        &mut self.pieces[last].0
    }

    fn push(&mut self, span: odf::Span) {
        self.after_number = false;
        self.current().spans.push(span);
    }
}

/// The key of a change of Word: what it did, who made it and when, or
/// its identifier when it has no date. The pieces of one change are
/// regions of their own in ODF, which share a name (B-073).
type ChangeKey = (odf::ChangeKind, String, Result<String, u32>);

/// A comment as ODF has it.
fn annotation(comment: &w::Comment) -> odf::Annotation {
    let mut text = String::new();
    for (i, paragraph) in comment.content.iter().enumerate() {
        if i > 0 {
            text.push('\n');
        }
        plain_text(&paragraph.content, &mut text);
    }
    odf::Annotation {
        name: Some(format!("wComment{}", comment.id)),
        parent: comment.parent.map(|p| format!("wComment{p}")),
        creator: (!comment.author.is_empty()).then(|| comment.author.clone()),
        date: comment.date.clone(),
        text: text.trim_end_matches('\n').to_owned(),
    }
}

/// The parts of a document that its text names, by their identifiers: the
/// first one where two have the same.
struct Parts<'a> {
    styles: HashMap<&'a str, &'a w::Style>,
    /// The default paragraph style.
    default: Option<&'a w::Style>,
    footnotes: HashMap<u32, &'a w::Note>,
    endnotes: HashMap<u32, &'a w::Note>,
    comments: HashMap<u32, &'a w::Comment>,
    /// The comments that answer each comment, in their order.
    replies: HashMap<u32, Vec<u32>>,
}

impl<'a> Parts<'a> {
    fn new(word: &'a w::WordDocument) -> Self {
        let notes = |notes: &'a [w::Note]| notes.iter().rev().map(|n| (n.id, n)).collect();
        let mut replies: HashMap<u32, Vec<u32>> = HashMap::new();
        for comment in &word.comments {
            if let Some(parent) = comment.parent {
                replies.entry(parent).or_default().push(comment.id);
            }
        }
        Self {
            styles: word.styles.iter().rev().map(|s| (&*s.id, s)).collect(),
            default: word
                .styles
                .iter()
                .find(|s| s.kind == w::StyleKind::Paragraph && s.default),
            footnotes: notes(&word.footnotes),
            endnotes: notes(&word.endnotes),
            comments: word.comments.iter().rev().map(|c| (c.id, c)).collect(),
            replies,
        }
    }

    /// A style and those that it is based on, a few levels up.
    fn style_and_bases(&self, id: Option<&str>) -> impl Iterator<Item = &'a w::Style> {
        let first = id.and_then(|id| self.styles.get(id).copied());
        let base = |s: &&'a w::Style| s.based_on.as_deref().and_then(|id| self.styles.get(id));
        std::iter::successors(first, move |s| base(s).copied()).take(32)
    }
}

struct Converter<'a> {
    word: &'a w::WordDocument,
    parts: Parts<'a>,
    out: odf::TextDocument,
    /// The gradients of the letters.
    fills: TextFills,
    log: ImportLog,
    /// The automatic styles made, by their content and the part of the
    /// file they are in, with their names.
    automatic: HashMap<String, String>,
    /// How many styles were made, for their names.
    made: usize,
    /// The places of those of the text among its automatic styles, by name.
    style_places: HashMap<String, usize>,
    /// The names in ODF of the paragraph styles of Word, by identifier.
    paragraph_names: HashMap<String, String>,
    /// The names in ODF of the character styles of Word, by identifier.
    text_names: HashMap<String, String>,
    /// The pictures put in the package.
    pictures: pictures::Taken,
    /// The number of each change, by key, for the names of their regions.
    changes: HashMap<ChangeKey, usize>,
    /// The place of each region and the number of its change, by its
    /// identifier.
    regions: HashMap<String, (usize, usize)>,
    /// The regions that are deletions.
    deletions: HashSet<String>,
    /// The bookmarks open, by identifier, with their names.
    bookmarks: Vec<(u32, String)>,
    /// The comments put in the text, and those the text marks.
    comments_put: HashSet<u32>,
    comments_marked: HashSet<u32>,
    /// The levels of lists whose instance started again, met.
    restarted: HashSet<(u32, u8)>,
    /// The change of the break that ended the paragraph before, which
    /// goes on in the next.
    pending: Option<String>,
    /// Whether the text is that of a header or a footer, whose styles are
    /// in `styles.xml`.
    margin: bool,
    /// How deep in tables the text is.
    in_table: usize,
    /// How many notes were met, for their numbers.
    notes: usize,
    /// Whether a note is being read, so a reference inside it is skipped.
    in_note: bool,
    /// The reading of the run read now (W071).
    ruby: Option<String>,
    /// The cells of the tables read so far, held under
    /// `desk_odf::MAX_DOCUMENT_CELLS` as the ODF reader holds them.
    cells: usize,
    /// What is left for the charts to take: one in a header is read again for
    /// each section.
    charts_left: usize,
    /// How many charts were read, for the names of their pictures.
    charts_made: usize,
    /// The pictures of the fills of the charts, by their place in the file: each
    /// is read once, however many charts have it.
    chart_pictures: HashMap<usize, Option<Picture>>,
}

impl<'a> Converter<'a> {
    fn new(word: &'a w::WordDocument) -> Self {
        let mut comments_marked = HashSet::new();
        marked_comments(&word.body, &mut comments_marked);
        for blocks in word.headers.iter().chain(&word.footers) {
            marked_comments(blocks, &mut comments_marked);
        }
        for note in word.footnotes.iter().chain(&word.endnotes) {
            marked_comments(&note.content, &mut comments_marked);
        }
        Self {
            word,
            parts: Parts::new(word),
            out: odf::TextDocument::default(),
            fills: TextFills::new(),
            log: ImportLog::default(),
            automatic: HashMap::new(),
            made: 0,
            style_places: HashMap::new(),
            paragraph_names: HashMap::new(),
            text_names: HashMap::new(),
            pictures: pictures::Taken::default(),
            changes: HashMap::new(),
            regions: HashMap::new(),
            deletions: HashSet::new(),
            bookmarks: Vec::new(),
            comments_put: HashSet::new(),
            comments_marked,
            restarted: HashSet::new(),
            pending: None,
            margin: false,
            in_table: 0,
            notes: 0,
            in_note: false,
            ruby: None,
            cells: 0,
            charts_left: w::chart::MAX_VALUES,
            charts_made: 0,
            chart_pictures: HashMap::new(),
        }
    }

    /// The text properties of ODF for the formatting of text of Word, with the
    /// color or the gradient inside the letters.
    fn text_properties(&mut self, r: &w::RunProps) -> odf::TextProperties {
        let mut t = text_properties(r);
        match &r.text_fill {
            Some(Fill::Solid((inside, _))) => {
                t.color = Some(color(*inside));
                self.fills.properties(None, &mut t);
            }
            Some(Fill::Gradient { stops, way }) => {
                let gradient = fills::read_gradient(stops, *way);
                self.fills.properties(Some(&gradient), &mut t);
            }
            _ => {}
        }
        t
    }

    /// An automatic style with some properties, the same one for the same
    /// properties.
    fn automatic_style(
        &mut self,
        family: odf::Family,
        parent: Option<String>,
        list_style: Option<String>,
        properties: odf::Properties,
    ) -> String {
        let key = format!(
            "{}|{family:?}|{parent:?}|{list_style:?}|{properties:?}",
            self.margin
        );
        if let Some(name) = self.automatic.get(&key) {
            return name.clone();
        }
        let name = self.new_style(family, parent, list_style, properties);
        self.automatic.insert(key, name.clone());
        name
    }

    /// A new automatic style, in the part of the file of the text.
    fn new_style(
        &mut self,
        family: odf::Family,
        parent: Option<String>,
        list_style: Option<String>,
        properties: odf::Properties,
    ) -> String {
        self.made += 1;
        let prefix = match family {
            odf::Family::Paragraph => "P",
            odf::Family::Text => "T",
            odf::Family::Graphic => "fr",
            odf::Family::Table => "Table",
            odf::Family::TableColumn => "Col",
            odf::Family::TableRow => "Row",
            odf::Family::TableCell => "Cell",
            odf::Family::List => "L",
        };
        let name = format!("w{prefix}{}", self.made);
        let style = odf::Style {
            name: name.clone(),
            family,
            parent,
            list_style,
            properties,
            ..odf::Style::default()
        };
        if self.margin {
            self.out.master_styles.push(style);
        } else {
            let place = self.out.automatic_styles.len();
            self.style_places.insert(name.clone(), place);
            self.out.automatic_styles.push(style);
        }
        name
    }

    /// The ODF name of a paragraph style of Word, or of the default.
    fn paragraph_style(&self, id: Option<&str>) -> String {
        id.and_then(|id| self.paragraph_names.get(id))
            .cloned()
            .unwrap_or_else(|| "Standard".to_owned())
    }

    /// The name of the list style of a list that Word names by its
    /// instance, empty for none.
    fn list_name(&self, num_id: u32) -> String {
        let Some(num) = num_id
            .checked_sub(1)
            .and_then(|i| self.word.nums.get(i as usize))
        else {
            return String::new();
        };
        if self.word.abstract_nums.get(num.abstract_num).is_none() {
            return String::new();
        }
        format!("wList{}", num.abstract_num)
    }

    fn styles(&mut self) {
        let word = self.word;
        let default = self.parts.default.map(|s| &s.id);
        let mut used = HashSet::new();
        used.insert("Standard".to_owned());
        for style in &word.styles {
            match style.kind {
                w::StyleKind::Paragraph => {
                    let name = if Some(&style.id) == default {
                        "Standard".to_owned()
                    } else {
                        let mut name = style.id.clone();
                        while !used.insert(name.clone()) {
                            name.push('_');
                        }
                        name
                    };
                    self.paragraph_names.insert(style.id.clone(), name);
                }
                // The default character style is no style.
                w::StyleKind::Character if !style.default => {
                    self.text_names.insert(style.id.clone(), style.id.clone());
                }
                w::StyleKind::Character => {}
            }
        }
        let (run, paragraph) = &word.defaults;
        let mut defaults = paragraph_properties(paragraph, false);
        defaults.text = odf::TextProperties {
            hyphenate: defaults.text.hyphenate,
            ..self.text_properties(run)
        };
        defaults.paragraph.tab_stop_distance =
            Some(twips(i64::from(word.settings.default_tab_stop)));
        self.out.default_style = defaults;
        let mut has_standard = false;
        for style in &word.styles {
            let out = match style.kind {
                w::StyleKind::Paragraph => {
                    let name = self.paragraph_style(Some(&style.id));
                    let standard = name == "Standard";
                    has_standard |= standard;
                    let mut properties = paragraph_properties(
                        &style.paragraph,
                        self.style_rtl(style.based_on.as_deref()),
                    );
                    properties.text = odf::TextProperties {
                        hyphenate: properties.text.hyphenate,
                        ..self.text_properties(&style.run)
                    };
                    odf::Style {
                        name,
                        display_name: Some(shown_name(&style.name)),
                        family: odf::Family::Paragraph,
                        parent: if standard {
                            None
                        } else {
                            Some(self.paragraph_style(style.based_on.as_deref()))
                        },
                        next: style
                            .next
                            .as_deref()
                            .and_then(|n| self.paragraph_names.get(n))
                            .cloned(),
                        list_style: style
                            .paragraph
                            .numbering
                            .map(|(num, _)| self.list_name(num)),
                        properties,
                        ..odf::Style::default()
                    }
                }
                w::StyleKind::Character => {
                    let Some(name) = self.text_names.get(&style.id).cloned() else {
                        continue;
                    };
                    odf::Style {
                        name,
                        display_name: Some(shown_name(&style.name)),
                        family: odf::Family::Text,
                        parent: style
                            .based_on
                            .as_deref()
                            .and_then(|b| self.text_names.get(b))
                            .cloned(),
                        properties: odf::Properties {
                            text: self.text_properties(&style.run),
                            ..odf::Properties::default()
                        },
                        ..odf::Style::default()
                    }
                }
            };
            self.out.styles.push(out);
        }
        if !has_standard {
            self.out.styles.insert(
                0,
                odf::Style {
                    name: "Standard".to_owned(),
                    family: odf::Family::Paragraph,
                    ..odf::Style::default()
                },
            );
        }
    }

    /// The level of a list of ODF for a level of Word.
    fn list_level(index: usize, level: &w::Level, start: u32) -> odf::ListLevelStyle {
        let number = index + 1;
        let label = match level.format {
            w::NumFormat::Bullet => match level.text.chars().next() {
                Some(c) => odf::ListLabel::Bullet(bullet(c)),
                None => odf::ListLabel::Number {
                    format: String::new(),
                    prefix: String::new(),
                    suffix: String::new(),
                    display_levels: 1,
                    start,
                },
            },
            w::NumFormat::None => odf::ListLabel::Number {
                format: String::new(),
                prefix: level.text.replace('%', ""),
                suffix: String::new(),
                display_levels: 1,
                start,
            },
            format => {
                let format = numbers::odf(numbers::from_word(format));
                // The levels whose numbers the label shows, as %1.%2.
                let text = &level.text;
                let places: Vec<(usize, usize)> = text
                    .char_indices()
                    .filter(|(_, c)| *c == '%')
                    .filter_map(|(at, _)| {
                        let digit = text.get(at + 1..at + 2)?.parse::<usize>().ok()?;
                        Some((at, digit))
                    })
                    .collect();
                let lowest = places.iter().map(|(_, d)| *d).min().unwrap_or(number);
                let (prefix, suffix) = match (places.first(), places.last()) {
                    (Some((first, _)), Some((last, _))) => (
                        text.get(..*first).unwrap_or_default().to_owned(),
                        text.get(last + 2..).unwrap_or_default().to_owned(),
                    ),
                    _ => (text.clone(), String::new()),
                };
                odf::ListLabel::Number {
                    format: format.to_owned(),
                    prefix,
                    suffix,
                    display_levels: number.saturating_sub(lowest).saturating_add(1).clamp(1, 10)
                        as u8,
                    start,
                }
            }
        };
        let hanging = level.hanging.max(0);
        odf::ListLevelStyle {
            level: number as u8,
            label,
            space_before: Some(twips(i64::from(level.left - hanging))),
            min_label_width: Some(twips(i64::from(hanging))),
            followed_by: match level.suffix {
                w::LevelSuffix::Tab => None,
                w::LevelSuffix::Space => Some("space".to_owned()),
                w::LevelSuffix::Nothing => Some("nothing".to_owned()),
            },
            relative_size: None,
            text: odf::TextProperties {
                color: level.run.color.map(color),
                font_size: level.run.size.map(|s| odf::Length(f64::from(s) / 2.0)),
                ..odf::TextProperties::default()
            },
        }
    }

    fn lists(&mut self) {
        let word = self.word;
        for (index, definition) in word.abstract_nums.iter().enumerate() {
            let style = odf::ListStyle {
                name: format!("wList{index}"),
                display_name: definition.name.clone(),
                levels: definition
                    .levels
                    .iter()
                    .take(10)
                    .enumerate()
                    .map(|(i, l)| Self::list_level(i, l, l.start))
                    .collect(),
            };
            // A list with a name, as a list style of the program that made
            // it, is a list style of the document.
            if definition.name.is_some() {
                self.out.list_styles.push(style);
            } else {
                self.out.automatic_list_styles.push(style);
            }
        }
        // The instances that change levels: the levels their items take.
        for (index, num) in word.nums.iter().enumerate() {
            if num.levels.is_empty() {
                continue;
            }
            let Some(definition) = word.abstract_nums.get(num.abstract_num) else {
                continue;
            };
            let levels = (0..definition.levels.len().min(10))
                .filter_map(|i| {
                    let level = num
                        .levels
                        .iter()
                        .find(|(l, _)| usize::from(*l) == i)
                        .map(|(_, l)| l)
                        .or_else(|| definition.levels.get(i))?;
                    Some(Self::list_level(i, level, level.start))
                })
                .collect();
            self.out.automatic_list_styles.push(odf::ListStyle {
                name: format!("wOverride{}", index + 1),
                display_name: None,
                levels,
            });
        }
    }

    /// The level of a list that an item of an instance has.
    fn level_of(&self, num_id: u32, level: u8) -> Option<&'a w::Level> {
        let num = self.word.nums.get(num_id.checked_sub(1)? as usize)?;
        num.levels
            .iter()
            .find(|(l, _)| *l == level)
            .map(|(_, l)| l)
            .or_else(|| {
                self.word
                    .abstract_nums
                    .get(num.abstract_num)?
                    .levels
                    .get(usize::from(level))
            })
    }

    /// Whether a paragraph style of Word runs from right to left, by its
    /// own `w:bidi`, that of the styles it is based on, or the defaults;
    /// no style is the default paragraph style (W071).
    fn style_rtl(&self, id: Option<&str>) -> bool {
        let id = id.or(self.parts.default.map(|s| &*s.id));
        self.parts
            .style_and_bases(id)
            .find_map(|s| s.paragraph.bidi)
            .or(self.word.defaults.1.bidi)
            .unwrap_or(false)
    }

    /// Whether a paragraph style of Word, or one it is based on, sets the
    /// left indent or that of the first line.
    fn style_indents(&self, id: Option<&str>) -> (bool, bool) {
        self.parts
            .style_and_bases(id)
            .fold((false, false), |(left, first), s| {
                let p = &s.paragraph;
                (left | p.left.is_some(), first | p.first_line.is_some())
            })
    }

    /// The body, by sections.
    fn body(&mut self) {
        let word = self.word;
        let mut sections: Vec<&w::Section> = Vec::new();
        let mut starts = vec![0];
        let mut body = Vec::new();
        for block in &word.body {
            self.block(block, &mut body);
            if let w::Block::Paragraph(p) = block
                && let Some(section) = &p.section
            {
                sections.push(section);
                starts.push(body.len());
            }
        }
        self.close_pending(&mut body);
        sections.push(&word.section);
        if body.is_empty() {
            body.push(odf::Paragraph::default());
        }

        // The pages, from the first section.
        let first = sections.first().copied().unwrap_or(&word.section);
        let headers_on = word.headers.iter().any(|h| has_content(h));
        let footers_on = word.footers.iter().any(|f| has_content(f));
        let (top, right, bottom, left) = first.margins;
        let (top, bottom) = (i64::from(top).abs(), i64::from(bottom).abs());
        let (header, footer) = (
            i64::from(first.header_footer.0),
            i64::from(first.header_footer.1),
        );
        let layout = &mut self.out.page_layout;
        layout.width = Some(twips(i64::from(first.page.0)));
        layout.height = Some(twips(i64::from(first.page.1)));
        layout.margin_left = Some(twips(i64::from(left)));
        layout.margin_right = Some(twips(i64::from(right)));
        layout.mirrored = Some(word.settings.mirror_margins);
        // Vertical text (W071).
        layout.writing_mode = first.vertical.then(|| "tb-rl".to_owned());
        // The margin of ODF is above the header, and the body below it.
        if headers_on {
            layout.margin_top = Some(twips(header.min(top)));
            layout.header = Some(odf::HeaderFooterStyle {
                min_height: Some(twips((top - header).max(0))),
                spacing: Some(odf::Length(0.0)),
            });
        } else {
            layout.margin_top = Some(twips(top));
            self.out.text_settings.header_margin = Some(twips(header).to_string());
        }
        if footers_on {
            layout.margin_bottom = Some(twips(footer.min(bottom)));
            layout.footer = Some(odf::HeaderFooterStyle {
                min_height: Some(twips((bottom - footer).max(0))),
                spacing: Some(odf::Length(0.0)),
            });
        } else {
            layout.margin_bottom = Some(twips(bottom));
            self.out.text_settings.footer_margin = Some(twips(footer).to_string());
        }

        // The headers and footers of each section: those it names, and
        // those of the section before for the pages it names none for.
        let mut headers: HashMap<HeaderKindKey, usize> = HashMap::new();
        let mut footers: HashMap<HeaderKindKey, usize> = HashMap::new();
        let even = word.settings.even_and_odd_headers;
        for (index, section) in sections.iter().enumerate() {
            let Some(&start) = starts.get(index) else {
                break;
            };
            if start >= body.len() {
                continue;
            }
            let own = !section.headers.is_empty() || !section.footers.is_empty();
            for (kind, at) in &section.headers {
                headers.insert(HeaderKindKey::from(*kind), *at);
            }
            for (kind, at) in &section.footers {
                footers.insert(HeaderKindKey::from(*kind), *at);
            }
            let new_page = section.start != w::SectionStart::Continuous;
            let name = format!("wSection{}", index + 1);
            self.out.section_styles.push(odf::SectionStyle {
                name: name.clone(),
                columns: (section.columns.0 > 1).then(|| odf::Columns {
                    count: section.columns.0.min(16) as u8,
                    gap: Some(twips(i64::from(section.columns.1))),
                    columns: Vec::new(),
                }),
                writing_mode: section.bidi.then_some(odf::WritingMode::RlTb),
                new_page: (index > 0 && new_page).then_some(true),
                section_start: (index == 0 || new_page).then_some(match section.start {
                    w::SectionStart::EvenPage => odf::SectionStart::Left,
                    w::SectionStart::OddPage => odf::SectionStart::Right,
                    _ => odf::SectionStart::Any,
                }),
                first_page_different: section.title_page.then_some(true),
                left_right_different: even.then_some(true),
                page_number_format: num_format(section.number_format),
                ..odf::SectionStyle::default()
            });
            let master = (index == 0 || (own && new_page))
                .then(|| self.master(section, &headers, &footers, headers_on, footers_on));
            let Some(paragraph) = body.get_mut(start) else {
                continue;
            };
            paragraph.section = Some(name);
            let master_name = match master {
                Some(master) if index == 0 => {
                    self.out.master = master;
                    None
                }
                Some(master) => {
                    let name = format!("wPage{}", index + 1);
                    self.out.masters.push((name.clone(), master));
                    Some(name)
                }
                None => None,
            };
            let number = section.first_number.filter(|_| index == 0 || new_page);
            if master_name.is_some() || number.is_some() {
                let mut paragraph_taken = std::mem::take(paragraph);
                self.restyle(&mut paragraph_taken, |style| {
                    if let Some(name) = master_name {
                        style.master_page = Some(name);
                    }
                    if let Some(number) = number {
                        style.properties.paragraph.page_number = Some(Some(number));
                    }
                });
                if let Some(paragraph) = body.get_mut(start) {
                    *paragraph = paragraph_taken;
                }
            }
        }
        self.out.body = self.take_deletions(body);
    }

    /// The headers and footers of a section.
    fn master(
        &mut self,
        section: &w::Section,
        headers: &HashMap<HeaderKindKey, usize>,
        footers: &HashMap<HeaderKindKey, usize>,
        headers_on: bool,
        footers_on: bool,
    ) -> odf::MasterPage {
        let word = self.word;
        let even = word.settings.even_and_odd_headers;
        let mut part = |parts: &HashMap<HeaderKindKey, usize>,
                        all: &[Vec<w::Block>],
                        kind: HeaderKindKey,
                        display: bool|
         -> Option<odf::HeaderFooter> {
            let wanted = match kind {
                HeaderKindKey::Default => true,
                HeaderKindKey::First => section.title_page,
                HeaderKindKey::Even => even,
            };
            if !wanted {
                return None;
            }
            let blocks = parts.get(&kind).and_then(|at| all.get(*at));
            let paragraphs = match blocks {
                Some(blocks) => self.story(blocks, true),
                None => Vec::new(),
            };
            Some(odf::HeaderFooter {
                display,
                paragraphs,
                ..odf::HeaderFooter::default()
            })
        };
        odf::MasterPage {
            header: part(headers, &word.headers, HeaderKindKey::Default, headers_on),
            header_first: part(headers, &word.headers, HeaderKindKey::First, headers_on),
            header_left: part(headers, &word.headers, HeaderKindKey::Even, headers_on),
            footer: part(footers, &word.footers, HeaderKindKey::Default, footers_on),
            footer_first: part(footers, &word.footers, HeaderKindKey::First, footers_on),
            footer_left: part(footers, &word.footers, HeaderKindKey::Even, footers_on),
            num_format: num_format(section.number_format),
            ..odf::MasterPage::default()
        }
    }

    /// The paragraphs of a text of its own: a header, a footer or a note.
    fn story(&mut self, blocks: &[w::Block], margin: bool) -> Vec<odf::Paragraph> {
        let bookmarks = std::mem::take(&mut self.bookmarks);
        let pending = self.pending.take();
        let was_margin = std::mem::replace(&mut self.margin, margin);
        let mut out = Vec::new();
        for block in blocks {
            self.block(block, &mut out);
        }
        self.close_pending(&mut out);
        if out.is_empty() {
            out.push(odf::Paragraph::default());
        }
        let out = self.take_deletions(out);
        self.margin = was_margin;
        self.pending = pending;
        self.bookmarks = bookmarks;
        out
    }

    /// Ends the change of the last break of a text, which no paragraph
    /// after it takes.
    fn close_pending(&mut self, out: &mut [odf::Paragraph]) {
        if let Some(id) = self.pending.take()
            && let Some(last) = out.last_mut()
        {
            last.spans.push(mark(odf::Field::ChangeEnd { id }));
        }
    }

    /// Gives a paragraph a style of its own over the one it has.
    fn restyle(&mut self, paragraph: &mut odf::Paragraph, change: impl FnOnce(&mut odf::Style)) {
        let name = paragraph.style.clone();
        let automatic = name
            .as_ref()
            .and_then(|name| self.style_places.get(name))
            .and_then(|&at| self.out.automatic_styles.get(at).cloned());
        let mut style = automatic.unwrap_or_else(|| odf::Style {
            family: odf::Family::Paragraph,
            parent: Some(name.unwrap_or_else(|| "Standard".to_owned())),
            ..odf::Style::default()
        });
        change(&mut style);
        let new = self.new_style(
            odf::Family::Paragraph,
            style.parent.clone(),
            style.list_style.clone(),
            style.properties.clone(),
        );
        if let Some(&at) = self.style_places.get(&new) {
            self.out.automatic_styles[at].master_page = style.master_page;
        }
        paragraph.style = Some(new);
    }

    fn block(&mut self, block: &w::Block, out: &mut Vec<odf::Paragraph>) {
        match block {
            w::Block::Paragraph(p) => self.paragraph(p, out),
            w::Block::Table(t) if self.in_table > 0 => {
                // A table in a cell: its text, as the cells of Desk hold
                // text.
                self.log.add(Warning::Content(Content::Tables), 1);
                for cell in t.rows.iter().flat_map(|r| &r.cells) {
                    for block in &cell.content {
                        self.block(block, out);
                    }
                }
            }
            w::Block::Table(t) => {
                let mut paragraph = self.table(t);
                if let Some(id) = self.pending.take() {
                    paragraph
                        .spans
                        .insert(0, mark(odf::Field::ChangeEnd { id }));
                }
                out.push(paragraph);
            }
        }
    }

    fn paragraph(&mut self, p: &w::Paragraph, out: &mut Vec<odf::Paragraph>) {
        let mut pieces = Pieces::new();
        if let Some(id) = self.pending.take() {
            pieces.push(mark(odf::Field::ChangeEnd { id }));
        }
        self.inlines(&mut pieces, &p.content, None);
        if let Some((revision, inserted)) = &p.mark_change {
            let kind = if *inserted {
                odf::ChangeKind::Insertion
            } else {
                odf::ChangeKind::Deletion
            };
            self.pending = Some(self.change_start(&mut pieces, kind, revision));
        }

        let parent = self.paragraph_style(p.props.style.as_deref());
        let mut properties =
            paragraph_properties(&p.props, self.style_rtl(p.props.style.as_deref()));
        let mut list_style = None;
        let mut member = None;
        match p.props.numbering {
            Some((0, _)) => list_style = Some(String::new()),
            Some((num_id, level)) => {
                let name = self.list_name(num_id);
                if let Some(definition) = self.level_of(num_id, level)
                    && !name.is_empty()
                {
                    // The indents of the item are from its level, which
                    // Desk adds to the indents of the paragraph.
                    let (style_left, style_first) = self.style_indents(p.props.style.as_deref());
                    let hanging = definition.hanging.max(0);
                    properties.paragraph.margin_left = match p.props.left {
                        Some(l) => Some(twips(i64::from(l) - i64::from(definition.left))),
                        None if style_left => Some(odf::Length(0.0)),
                        None => None,
                    }
                    .filter(|l| l.0 != 0.0 || style_left);
                    properties.paragraph.text_indent = match p.props.first_line {
                        Some(f) if f == -hanging => style_first.then_some(odf::Length(0.0)),
                        None if style_first => Some(odf::Length(0.0)),
                        Some(f) => Some(twips(i64::from(f + hanging))),
                        None => None,
                    };
                    let num = self.word.nums.get(num_id as usize - 1);
                    let start = num
                        .and_then(|n| n.restarts.iter().find(|(l, _)| *l == level))
                        .map(|(_, s)| *s)
                        .filter(|_| self.restarted.insert((num_id, level)));
                    member = Some(odf::ListMember {
                        style: name,
                        level,
                        start,
                        style_override: num
                            .filter(|n| !n.levels.is_empty())
                            .map(|_| format!("wOverride{num_id}")),
                        first: false,
                        continues: true,
                        header: false,
                    });
                }
            }
            None => {}
        }

        for (index, (mut piece, broken)) in pieces.pieces.into_iter().enumerate() {
            let mut properties = properties.clone();
            if let Some(kind) = broken {
                properties.paragraph.break_before = Some(kind);
            } else if index > 0 {
                properties.paragraph.break_before = None;
            }
            // Word numbers the paragraph once, before its first break: the
            // text after a break goes on in the item without a number.
            let list_style = if index == 0 { list_style.clone() } else { None };
            piece.style = Some(
                if properties == odf::Properties::default() && list_style.is_none() {
                    parent.clone()
                } else {
                    self.automatic_style(
                        odf::Family::Paragraph,
                        Some(parent.clone()),
                        list_style,
                        properties,
                    )
                },
            );
            piece.list = member.take();
            out.push(piece);
        }
    }

    fn inlines(&mut self, pieces: &mut Pieces, content: &[w::Inline], link: Option<&str>) {
        for inline in content {
            match inline {
                w::Inline::Run(run) => self.run(pieces, run, link),
                w::Inline::Hyperlink { target, content } => {
                    let url = match target {
                        w::LinkTarget::External(url) => url.clone(),
                        w::LinkTarget::Bookmark(name) => format!("#{name}"),
                    };
                    self.inlines(pieces, content, Some(&url));
                }
                w::Inline::Inserted { change, content } => {
                    let id = self.change_start(pieces, odf::ChangeKind::Insertion, change);
                    self.inlines(pieces, content, link);
                    pieces.push(mark(odf::Field::ChangeEnd { id }));
                }
                w::Inline::Deleted { change, content } => {
                    let id = self.change_start(pieces, odf::ChangeKind::Deletion, change);
                    self.inlines(pieces, content, link);
                    pieces.push(mark(odf::Field::ChangeEnd { id }));
                }
                w::Inline::BookmarkStart { id, name } => {
                    let current = pieces.current();
                    if !has_text(current) {
                        current.marks.push(name.clone());
                    }
                    // A bookmark of Word's own, as those that the page
                    // references of a table of contents name, is only a
                    // place.
                    if !name.starts_with('_') {
                        self.bookmarks.push((*id, name.clone()));
                    }
                }
                w::Inline::BookmarkEnd { id } => self.bookmarks.retain(|(b, _)| b != id),
                w::Inline::CommentStart(id) => self.annotation(pieces, *id),
                w::Inline::CommentEnd(id) => {
                    if self.comments_put.contains(id) {
                        pieces.push(mark(odf::Field::AnnotationEnd {
                            name: format!("wComment{id}"),
                        }));
                    }
                }
                w::Inline::Field { instruction, shown } => {
                    self.field(pieces, instruction, shown, link);
                }
            }
        }
    }

    /// The region of a change that starts here: the one that ended just
    /// before, when it is the same change, or a new one.
    fn change_start(
        &mut self,
        pieces: &mut Pieces,
        kind: odf::ChangeKind,
        revision: &w::Revision,
    ) -> String {
        let key: ChangeKey = (
            kind,
            revision.author.clone(),
            revision.date.clone().ok_or(revision.id),
        );
        let next = self.changes.len() + 1;
        let change = *self.changes.entry(key).or_insert(next);
        let current = pieces.current();
        if let Some(odf::Span {
            field: Some(odf::Field::ChangeEnd { id }),
            ..
        }) = current.spans.last()
            && self.regions.get(id).is_some_and(|r| r.1 == change)
        {
            let id = id.clone();
            current.spans.pop();
            return id;
        }
        let place = self.out.tracked_changes.len();
        let id = format!("wct{}", place + 1);
        self.out.tracked_changes.push(odf::ChangedRegion {
            id: id.clone(),
            kind,
            creator: (!revision.author.is_empty()).then(|| revision.author.clone()),
            date: revision.date.clone(),
            change_name: Some(format!("wChange{change}")),
            ..odf::ChangedRegion::default()
        });
        self.regions.insert(id.clone(), (place, change));
        if kind == odf::ChangeKind::Deletion {
            self.deletions.insert(id.clone());
        }
        pieces.push(mark(odf::Field::ChangeStart { id: id.clone() }));
        id
    }

    /// A comment where its text starts, with the replies that have no
    /// place of their own.
    fn annotation(&mut self, pieces: &mut Pieces, id: u32) {
        // Not by recursion: a file may answer each comment with the next.
        let mut next = vec![id];
        while let Some(id) = next.pop() {
            let Some(comment) = self.parts.comments.get(&id).copied() else {
                continue;
            };
            if !self.comments_put.insert(id) {
                continue;
            }
            pieces.push(mark(odf::Field::Annotation(Box::new(annotation(comment)))));
            let replies = self.parts.replies.get(&id).into_iter().flatten();
            next.extend(replies.rev().filter(|r| !self.comments_marked.contains(r)));
        }
    }

    /// The name of the bookmark the text is in.
    fn bookmark(&self) -> Option<String> {
        self.bookmarks.last().map(|(_, name)| name.clone())
    }

    /// The style of the spans of a run: its character style, with its
    /// formatting over it.
    fn text_style(&mut self, props: &w::RunProps) -> Option<String> {
        let parent = props
            .style
            .as_deref()
            .and_then(|s| self.text_names.get(s))
            .cloned();
        let text = self.text_properties(props);
        if text == odf::TextProperties::default() {
            return parent;
        }
        Some(self.automatic_style(
            odf::Family::Text,
            parent,
            None,
            odf::Properties {
                text,
                ..odf::Properties::default()
            },
        ))
    }

    fn push_text(
        &mut self,
        pieces: &mut Pieces,
        text: &str,
        style: &Option<String>,
        link: Option<&str>,
    ) {
        let mut text = text;
        if pieces.after_number {
            text = text.strip_prefix(' ').unwrap_or(text);
        }
        if text.is_empty() {
            return;
        }
        let bookmark = self.bookmark();
        let link = link.map(str::to_owned);
        pieces.after_number = false;
        let current = pieces.current();
        if let Some(last) = current.spans.last_mut()
            && last.field.is_none()
            && last.style == *style
            && last.link == link
            && last.bookmark == bookmark
            && last.ruby == self.ruby
        {
            last.text.push_str(text);
            return;
        }
        current.spans.push(odf::Span {
            ruby: self.ruby.clone(),
            style: style.clone(),
            text: text.to_owned(),
            field: None,
            link,
            bookmark,
        });
    }

    fn run(&mut self, pieces: &mut Pieces, run: &w::Run, link: Option<&str>) {
        if run.former.is_some() {
            self.log.add(Warning::Content(Content::AcceptedChanges), 1);
        }
        let style = self.text_style(&run.props);
        self.ruby.clone_from(&run.ruby);
        for content in &run.content {
            match content {
                w::RunContent::Text(text) => self.push_text(pieces, text, &style, link),
                w::RunContent::Tab => self.push_text(pieces, "\t", &style, link),
                w::RunContent::Break(w::BreakKind::Line) => {
                    self.push_text(pieces, &odf::LINE_BREAK.to_string(), &style, link);
                }
                w::RunContent::Break(kind) => {
                    let kind = if *kind == w::BreakKind::Page {
                        odf::Break::Page
                    } else {
                        odf::Break::Column
                    };
                    let index = pieces.pieces.len() - 1;
                    if has_text(pieces.current()) {
                        pieces.pieces.push((odf::Paragraph::default(), Some(kind)));
                    } else if let Some(piece) = pieces.pieces.get_mut(index) {
                        piece.1 = Some(kind);
                    }
                }
                w::RunContent::FootnoteReference(id) | w::RunContent::EndnoteReference(id) => {
                    let endnote = matches!(content, w::RunContent::EndnoteReference(_));
                    self.note(pieces, *id, endnote, &style, link);
                }
                w::RunContent::NoteNumber => pieces.after_number = true,
                w::RunContent::CommentReference(id) => {
                    // A comment that no range marks is at its reference.
                    self.annotation(pieces, *id);
                }
                w::RunContent::Drawing(drawing) => self.drawing(pieces, drawing, link),
            }
        }
    }

    fn note(
        &mut self,
        pieces: &mut Pieces,
        id: u32,
        endnote: bool,
        style: &Option<String>,
        link: Option<&str>,
    ) {
        let notes = if endnote {
            &self.parts.endnotes
        } else {
            &self.parts.footnotes
        };
        // A note inside a note has nowhere to go in ODF, and following it
        // could recurse without end on a note that names itself.
        if self.in_note {
            return;
        }
        let Some(note) = notes.get(&id).copied() else {
            return;
        };
        self.notes += 1;
        self.in_note = true;
        let body = self.story(&note.content, self.margin);
        self.in_note = false;
        pieces.push(odf::Span {
            ruby: None,
            style: style.clone(),
            text: self.notes.to_string(),
            field: Some(odf::Field::Note(Box::new(odf::Note {
                id: Some(format!("wNote{}", self.notes)),
                endnote,
                label: None,
                body,
            }))),
            link: link.map(str::to_owned),
            bookmark: self.bookmark(),
        });
    }

    fn field(
        &mut self,
        pieces: &mut Pieces,
        instruction: &str,
        shown: &[w::Run],
        link: Option<&str>,
    ) {
        let args = w::arguments(instruction);
        let name = args.first().map(|a| a.to_uppercase()).unwrap_or_default();
        let mut text = String::new();
        for run in shown {
            run_text(run, &mut text);
        }
        let after = |switch: &str| {
            args.iter()
                .position(|a| a == switch)
                .and_then(|at| args.get(at + 1))
                .cloned()
        };
        let field = match name.as_str() {
            "PAGE" => Some(odf::Field::PageNumber {
                num_format: number_switch(&args),
            }),
            "NUMPAGES" | "SECTIONPAGES" => Some(odf::Field::PageCount {
                num_format: number_switch(&args),
            }),
            "DATE" | "TIME" => Some(odf::Field::Date {
                pattern: after("\\@").map(|p| date_pattern(&p)),
                fixed: false,
            }),
            "FILENAME" => Some(odf::Field::FileName {
                display: if args.iter().any(|a| a.eq_ignore_ascii_case("\\p")) {
                    "full"
                } else {
                    "name-and-extension"
                }
                .to_owned(),
            }),
            "PAGEREF" => args
                .get(1)
                .map(|name| odf::Field::PageOf { name: name.clone() }),
            "MERGEFIELD" => args.get(1).map(|column| odf::Field::Database {
                database: crate::odt::fields::MERGE_DATABASE.to_owned(),
                table: "Recipients".to_owned(),
                column: column.clone(),
                sender: false,
                single_line: false,
                filled: text != format!("«{column}»"),
                datum: None,
            }),
            _ => None,
        };
        let Some(field) = field else {
            // A field that Desk does not have keeps the text it shows.
            if !name.is_empty() {
                self.log.add(Warning::Content(Content::Fields), 1);
            }
            for run in shown {
                self.run(pieces, run, link);
            }
            return;
        };
        let style = shown.first().and_then(|r| self.text_style(&r.props));
        pieces.push(odf::Span {
            ruby: None,
            style,
            text,
            field: Some(field),
            link: link.map(str::to_owned),
            bookmark: self.bookmark(),
        });
    }

    /// A drawing of Word, a picture or a shape, as an object of ODF in the
    /// text or beside it; one that Desk cannot read is logged.
    fn drawing(&mut self, pieces: &mut Pieces, drawing: &w::Drawing, link: Option<&str>) {
        let mut size = (
            units::length(drawing.size.0.max(1)),
            units::length(drawing.size.1.max(1)),
        );
        let mut corner = (odf::Length(0.0), odf::Length(0.0));
        let mut graphic = odf::GraphicProperties::default();
        let mut rotation = 0.0;
        let mut object = match &drawing.content {
            w::DrawingContent::Picture { media: index, name } => {
                let Some(media) = self.word.media.get(*index) else {
                    return;
                };
                // Pictures that Desk does not draw, as those of Windows.
                if !pictures::is_drawn(media) {
                    self.log.add(Warning::Content(Content::UnreadObjects), 1);
                    return;
                }
                let (taken, package) = (&mut self.pictures, &mut self.out.pictures);
                let Some(href) = taken.path(&self.word.media, *index, package) else {
                    return;
                };
                odf::DrawObject::new(odf::DrawKind::Image {
                    href,
                    fallback: None,
                    // The Alt Text of Word (W163).
                    description: Some(drawing.description.trim())
                        .filter(|d| !d.is_empty())
                        .map(str::to_owned),
                    file_name: name.as_deref().and_then(pictures::file_name),
                })
            }
            w::DrawingContent::Shape(shape) => {
                let Some((object, look, frame)) = self.shape(shape, size) else {
                    return;
                };
                graphic = look;
                let points = |length: Length| odf::Length(length.to_pt());
                size = (points(frame.width), points(frame.height));
                corner = (points(frame.x), points(frame.y));
                rotation = shapes::rotation(shape);
                object
            }
            w::DrawingContent::Chart(index) => {
                let Some(kind) = self.chart(*index) else {
                    self.log.add(Warning::Content(Content::UnreadObjects), 1);
                    return;
                };
                odf::DrawObject::new(kind)
            }
        };
        object.name = (!drawing.name.is_empty()).then(|| drawing.name.clone());
        object.width = Some(size.0);
        object.height = Some(size.1);
        object.link = link.map(str::to_owned);
        match &drawing.placement {
            w::Placement::Inline => {
                object.anchor = Some("as-char".to_owned());
                if rotation != 0.0 || matches!(object.kind, odf::DrawKind::Line { .. }) {
                    shapes::place(&mut object, size, rotation, Default::default());
                    object.x = None;
                    object.y = None;
                }
                if graphic != odf::GraphicProperties::default() {
                    object.style = Some(self.automatic_style(
                        odf::Family::Graphic,
                        None,
                        None,
                        odf::Properties {
                            graphic,
                            ..odf::Properties::default()
                        },
                    ));
                }
                pieces.push(mark(odf::Field::Object(Box::new(object))));
            }
            w::Placement::Anchored {
                from,
                offset,
                wrap,
                behind,
                order,
                distance,
            } => {
                let page = *from == w::AnchorFrom::Page;
                // From the line that it is in: the pin goes after the
                // character that follows it there (B-313).
                object.pin = (*from == w::AnchorFrom::Line)
                    .then(|| format!("{} 0pt", characters(pieces.current()) + 1));
                object.anchor = Some(if page { "page" } else { "paragraph" }.to_owned());
                let at = (
                    odf::Length(units::length(offset.0).0 + corner.0.0),
                    odf::Length(units::length(offset.1).0 + corner.1.0),
                );
                shapes::place(&mut object, size, rotation, at);
                object.z_index = Some(*order);
                let (wrap, run_through) = match wrap {
                    w::WrapKind::Square => ("parallel", None),
                    w::WrapKind::Largest => ("biggest", None),
                    w::WrapKind::Left => ("left", None),
                    w::WrapKind::Right => ("right", None),
                    w::WrapKind::TopAndBottom => ("none", None),
                    w::WrapKind::None => (
                        "run-through",
                        Some(if *behind { "background" } else { "foreground" }),
                    ),
                };
                let graphic = odf::GraphicProperties {
                    wrap: Some(wrap.to_owned()),
                    run_through: run_through.map(str::to_owned),
                    margin: Some(units::length(*distance)),
                    horizontal_pos: Some("from-left".to_owned()),
                    horizontal_rel: Some("page".to_owned()),
                    vertical_pos: Some("from-top".to_owned()),
                    vertical_rel: Some(if page { "page" } else { "paragraph" }.to_owned()),
                    ..graphic
                };
                object.style = Some(self.automatic_style(
                    odf::Family::Graphic,
                    None,
                    None,
                    odf::Properties {
                        graphic,
                        ..odf::Properties::default()
                    },
                ));
                pieces.current().frames.push(object);
            }
        }
    }

    /// A chart of Word as one that Desk wrote in ODF (B-366), with the pictures
    /// of its fills in the package.
    fn chart(&mut self, index: usize) -> Option<odf::DrawKind> {
        let source = self.word.charts.get(index)?;
        self.charts_left = self.charts_left.checked_sub(charts::cost(source))?;
        let media = &self.word.media;
        let known = RefCell::new(std::mem::take(&mut self.chart_pictures));
        let picture = |at: usize| {
            let read = || {
                let media = media.get(at).filter(|media| pictures::is_drawn(media))?;
                picture_within(Arc::clone(&media.data), OBJECT_MAX_SIDE)
            };
            known.borrow_mut().entry(at).or_insert_with(read).clone()
        };
        let locale = crate::odt::odf_locale(&self.out);
        let chart = charts::read(source, &locale, &picture);
        self.chart_pictures = known.take();
        let chart = chart?;
        // The data of a picture tell it from the others.
        let data = |picture: &Picture| Arc::as_ptr(&picture.shared_data());
        let places: HashMap<_, _> = (self.chart_pictures.iter())
            .filter_map(|(at, picture)| Some((data(picture.as_ref()?), *at)))
            .collect();
        let (taken, package) = (&mut self.pictures, &mut self.out.pictures);
        self.charts_made += 1;
        let href = format!("./Chart {}", self.charts_made);
        for (at, picture) in chart.pictures().enumerate() {
            let place = places.get(&data(picture));
            if let Some(path) = place.and_then(|place| taken.path(media, *place, package)) {
                self.out.fill_images.push(odf::FillImage {
                    name: chart_picture(&href, at),
                    href: path,
                });
            }
        }
        Some(odf::DrawKind::Object {
            href,
            desk: serde_json::to_string(&chart).ok(),
            latex: None,
        })
    }

    /// A shape or a text box of Word as a shape of ODF, with its fill,
    /// outline and text (W170). A shape of a geometry of its own is left
    /// out and logged; its text, if any, is kept in a text box.
    fn shape(
        &mut self,
        shape: &w::Shape,
        size: (odf::Length, odf::Length),
    ) -> Option<(odf::DrawObject, odf::GraphicProperties, Frame)> {
        if shape.geometry.is_empty() {
            self.log.add(Warning::Content(Content::UnreadObjects), 1);
        }
        // In a header or a footer, its styles go with theirs.
        let text = if shape.text.is_empty() {
            Vec::new()
        } else {
            self.story(&shape.text, self.margin)
        };
        shapes::read(shape, text, size)
    }

    /// A table, in a paragraph of its own.
    fn table(&mut self, t: &w::Table) -> odf::Paragraph {
        self.in_table += 1;
        let mut grid: Vec<u32> = t.grid.clone();
        let wanted: usize = t
            .rows
            .iter()
            .map(|r| {
                r.cells
                    .iter()
                    .map(|c| c.span.max(1) as usize)
                    .fold(0usize, usize::saturating_add)
            })
            .max()
            .unwrap_or(1)
            .clamp(1, MAX_COLUMNS);
        grid.truncate(MAX_COLUMNS);
        while grid.len() < wanted {
            grid.push(1440);
        }
        let total: i64 = grid.iter().map(|g| i64::from(*g)).sum();
        let table_style = self.automatic_style(
            odf::Family::Table,
            None,
            None,
            odf::Properties {
                table: odf::TableProperties {
                    width: Some(twips(total)),
                    // The columns from the right (W139).
                    writing_mode: t.bidi_visual.then_some(odf::WritingMode::RlTb),
                    ..odf::TableProperties::default()
                },
                ..odf::Properties::default()
            },
        );
        let columns = grid
            .iter()
            .map(|width| odf::TableColumn {
                style: Some(self.automatic_style(
                    odf::Family::TableColumn,
                    None,
                    None,
                    odf::Properties {
                        table: odf::TableProperties {
                            column_width: Some(twips(i64::from(*width))),
                            ..odf::TableProperties::default()
                        },
                        ..odf::Properties::default()
                    },
                )),
                default_cell_style: None,
            })
            .collect::<Vec<_>>();
        let mut rows: Vec<odf::TableRow> = Vec::with_capacity(t.rows.len());
        // The cell that starts the cells merged down each column, by row
        // and place in it.
        let mut origins: Vec<Option<(usize, usize)>> = vec![None; grid.len()];
        for (r, row) in t.rows.iter().enumerate() {
            if self.cells.saturating_add(grid.len()) > odf::MAX_DOCUMENT_CELLS {
                self.log.add(Warning::Content(Content::Tables), 1);
                break;
            }
            self.cells += grid.len();
            let mut cells: Vec<odf::TableCell> = Vec::new();
            let mut column = 0;
            for cell in &row.cells {
                let span =
                    (cell.span.max(1) as usize).min(grid.len().saturating_sub(column).max(1));
                let covered = || odf::TableCell {
                    covered: true,
                    columns_spanned: 1,
                    rows_spanned: 1,
                    ..odf::TableCell::default()
                };
                if cell.vertical_merge == Some(false) {
                    if let Some(Some((row0, at))) = origins.get(column)
                        && let Some(origin) = rows.get_mut(*row0).and_then(|r| r.cells.get_mut(*at))
                    {
                        origin.rows_spanned += 1;
                    }
                    for _ in 0..span {
                        cells.push(covered());
                    }
                } else {
                    let built = self.cell(cell, span);
                    if let Some(origin) = origins.get_mut(column) {
                        *origin = (cell.vertical_merge == Some(true)).then_some((r, cells.len()));
                    }
                    cells.push(built);
                    for _ in 1..span {
                        cells.push(covered());
                    }
                }
                column += span;
            }
            while cells.len() < grid.len() {
                cells.push(odf::TableCell {
                    columns_spanned: 1,
                    rows_spanned: 1,
                    ..odf::TableCell::default()
                });
            }
            cells.truncate(grid.len());
            let style = row.height.map(|height| {
                let height = Some(twips(i64::from(height)));
                self.automatic_style(
                    odf::Family::TableRow,
                    None,
                    None,
                    odf::Properties {
                        table: odf::TableProperties {
                            row_height: height.filter(|_| row.exact),
                            min_row_height: height.filter(|_| !row.exact),
                            ..odf::TableProperties::default()
                        },
                        ..odf::Properties::default()
                    },
                )
            });
            rows.push(odf::TableRow { style, cells });
        }
        self.in_table -= 1;
        let header_rows = t.rows.iter().take_while(|r| r.header).count();
        let table = odf::Table {
            name: None,
            style: Some(table_style),
            template: None,
            columns,
            header_columns: 0,
            header_rows,
            rows,
            desk: None,
        };
        let mut object = odf::DrawObject::new(odf::DrawKind::Table(table));
        object.anchor = Some("as-char".to_owned());
        odf::Paragraph {
            spans: vec![mark(odf::Field::Object(Box::new(object)))],
            ..odf::Paragraph::default()
        }
    }

    fn cell(&mut self, cell: &w::Cell, span: usize) -> odf::TableCell {
        let bookmarks = std::mem::take(&mut self.bookmarks);
        let pending = self.pending.take();
        let mut paragraphs = Vec::new();
        for block in &cell.content {
            self.block(block, &mut paragraphs);
        }
        self.pending = pending;
        self.bookmarks = bookmarks;
        // The text of a cell is plain: what changes made is accepted, and
        // its comments are on the cell.
        let mut annotations = Vec::new();
        let mut changed = false;
        // A deletion can run on from one paragraph into the next, as one
        // region that only the first starts.
        let mut deleting = Vec::new();
        for paragraph in &mut paragraphs {
            let spans = std::mem::take(&mut paragraph.spans);
            for span in spans {
                match span.field {
                    Some(odf::Field::ChangeStart { ref id }) => {
                        changed = true;
                        if self.deletions.contains(id) {
                            deleting.push(id.clone());
                        }
                    }
                    Some(odf::Field::ChangeEnd { ref id }) => deleting.retain(|d| d != id),
                    Some(odf::Field::Annotation(annotation)) => annotations.push(*annotation),
                    Some(odf::Field::AnnotationEnd { .. }) => {}
                    _ if !deleting.is_empty() => {}
                    _ => paragraph.spans.push(span),
                }
            }
        }
        if changed {
            self.log.add(Warning::Content(Content::TrackedChanges), 1);
        }
        let first = cell.content.iter().find_map(|b| match b {
            w::Block::Paragraph(p) => Some(p),
            w::Block::Table(_) => None,
        });
        let mut properties = odf::Properties::default();
        properties.table.background = cell.shading.map(color);
        properties.table.padding = cell
            .margin
            .map(|margin| odf::Length(f64::from(margin) / 20.0));
        properties.table.border_top = border(cell.borders.top);
        properties.table.border_bottom = border(cell.borders.bottom);
        properties.table.border_left = border(cell.borders.left);
        properties.table.border_right = border(cell.borders.right);
        properties.table.vertical_align = cell.vertical_align.map(|a| {
            match a {
                w::CellAlign::Top => "top",
                w::CellAlign::Center => "middle",
                w::CellAlign::Bottom => "bottom",
            }
            .to_owned()
        });
        if let Some(p) = first {
            properties.paragraph.align =
                paragraph_properties(&p.props, self.style_rtl(p.props.style.as_deref()))
                    .paragraph
                    .align;
            let run = p.content.iter().find_map(|i| match i {
                w::Inline::Run(run) => Some(run),
                w::Inline::Hyperlink { content, .. } => content.iter().find_map(|i| match i {
                    w::Inline::Run(run) => Some(run),
                    _ => None,
                }),
                _ => None,
            });
            if let Some(run) = run {
                properties.text = self.text_properties(&run.props);
            }
        }
        let style = (properties != odf::Properties::default())
            .then(|| self.automatic_style(odf::Family::TableCell, None, None, properties));
        odf::TableCell {
            covered: false,
            style,
            columns_spanned: span as u32,
            rows_spanned: 1,
            paragraphs,
            annotations,
            ..odf::TableCell::default()
        }
    }

    /// Takes the deleted text of a text out to the regions of its
    /// deletions, joining the paragraphs whose breaks they took, as
    /// [`crate::odt`] writes them.
    fn take_deletions(&mut self, body: Vec<odf::Paragraph>) -> Vec<odf::Paragraph> {
        let deletes = |p: &odf::Paragraph| {
            p.spans.iter().any(|s| {
                matches!(&s.field, Some(odf::Field::ChangeStart { id }) if self.deletions.contains(id))
            })
        };
        if !body.iter().any(deletes) {
            return body;
        }
        let mut out: Vec<odf::Paragraph> = Vec::with_capacity(body.len());
        let mut current: Option<odf::Paragraph> = None;
        let mut deleting: Option<(String, odf::Paragraph)> = None;
        let mut taken_by: Vec<(String, odf::Paragraph)> = Vec::new();
        for paragraph in body {
            let mut here = match current.take() {
                Some(mut here) => {
                    here.frames.extend(paragraph.frames.iter().cloned());
                    here
                }
                None => odf::Paragraph {
                    spans: Vec::new(),
                    ..paragraph.clone()
                },
            };
            if let Some((_, taking)) = &mut deleting {
                *taking = taken(&paragraph);
            }
            for span in paragraph.spans {
                match &span.field {
                    Some(odf::Field::ChangeStart { id }) if self.deletions.contains(id) => {
                        here.spans.push(mark(odf::Field::Change { id: id.clone() }));
                        deleting = Some((
                            id.clone(),
                            odf::Paragraph {
                                style: paragraph.style.clone(),
                                ..odf::Paragraph::default()
                            },
                        ));
                    }
                    Some(odf::Field::ChangeEnd { id }) if self.deletions.contains(id) => {
                        if let Some(taking) = deleting.take() {
                            taken_by.push(taking);
                        }
                    }
                    // Comments stay in the text, where deleted text was.
                    Some(odf::Field::Annotation(_) | odf::Field::AnnotationEnd { .. }) => {
                        here.spans.push(span);
                    }
                    _ => match &mut deleting {
                        Some((_, taking)) => taking.spans.push(span),
                        None => here.spans.push(span),
                    },
                }
            }
            match &mut deleting {
                // The deletion took the break: the next paragraph joins
                // this one.
                Some((id, taking)) => {
                    taken_by.push((id.clone(), std::mem::take(taking)));
                    current = Some(here);
                }
                None => out.push(here),
            }
        }
        out.extend(current);
        for (id, paragraph) in taken_by {
            if let Some(&(place, _)) = self.regions.get(&id) {
                self.out.tracked_changes[place].deleted.push(paragraph);
            }
        }
        out
    }

    fn settings(&mut self) {
        let word = self.word;
        let settings = &word.settings;
        self.out.tabs_relative_to_indent = Some(false);
        self.out.track_changes = settings.track_revisions;
        let text = &mut self.out.text_settings;
        text.hyphenation = Some(settings.auto_hyphenation);
        let endnotes_only = word.footnotes.is_empty() && !word.endnotes.is_empty();
        let notes = if endnotes_only {
            text.note_kind = Some(
                if settings.endnotes_per_section {
                    "section"
                } else {
                    "document"
                }
                .to_owned(),
            );
            settings.endnotes
        } else {
            if !word.footnotes.is_empty() {
                text.note_kind = Some("footnote".to_owned());
            }
            settings.footnotes
        };
        text.note_format = match notes.format {
            w::NumFormat::LowerRoman | w::NumFormat::UpperRoman => Some("roman".to_owned()),
            w::NumFormat::Chicago => Some("symbols".to_owned()),
            _ => None,
        };
        text.note_numbering = match notes.restart {
            w::NoteRestart::Continuous => None,
            w::NoteRestart::EachPage => Some("page".to_owned()),
            w::NoteRestart::EachSection => Some("section".to_owned()),
        };
        let properties = &word.properties;
        let some = |s: &String| (!s.is_empty()).then(|| s.clone());
        self.out.meta = odf::Meta {
            title: some(&properties.title),
            description: some(&properties.description),
            keywords: properties.keywords.clone(),
            initial_creator: some(&properties.creator),
            ..odf::Meta::default()
        };
    }
}

/// The pages a header or footer is for, as a key.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum HeaderKindKey {
    Default,
    First,
    Even,
}

impl From<w::HeaderKind> for HeaderKindKey {
    fn from(kind: w::HeaderKind) -> Self {
        match kind {
            w::HeaderKind::Default => Self::Default,
            w::HeaderKind::First => Self::First,
            w::HeaderKind::Even => Self::Even,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates_of_word_become_patterns_of_unicode() {
        assert_eq!(date_pattern("dddd, d MMMM yyyy"), "EEEE, d MMMM y");
        assert_eq!(date_pattern("dd/MM/yy HH:mm"), "dd/MM/yy HH:mm");
        assert_eq!(date_pattern("h:mm AM/PM"), "h:mm a");
        assert_eq!(date_pattern("d 'de' MMMM"), "d 'de' MMMM");
    }

    #[test]
    fn bullets_of_fonts_of_symbols_are_those_of_unicode() {
        assert_eq!(bullet('\u{f0b7}'), '•');
        assert_eq!(bullet('o'), 'o');
        assert_eq!(bullet('–'), '–');
    }

    #[test]
    fn names_of_word_styles_show_as_word_shows_them() {
        assert_eq!(shown_name("heading 1"), "Heading 1");
        assert_eq!(shown_name("footnote text"), "Footnote Text");
        assert_eq!(shown_name("Title"), "Title");
    }
}

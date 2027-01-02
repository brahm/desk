// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: MPL-2.0

//! Writes a [`WordDocument`] as a `.docx` package: the parts of
//! WordprocessingML, their relationships and the content types, in a zip
//! container, as ECMA-376 part 2 (Open Packaging Conventions) puts them.

use std::borrow::Cow;
use std::collections::HashMap;
use std::collections::hash_map::Entry;
use std::io::{Cursor, Write};

use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

use crate::chart;
use crate::error::OoxmlError;
use crate::wml::*;
use crate::xml::Xml;

/// The namespace of WordprocessingML.
pub const W: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
const R: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const WP: &str = "http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing";
const A: &str = "http://schemas.openxmlformats.org/drawingml/2006/main";
const PIC: &str = "http://schemas.openxmlformats.org/drawingml/2006/picture";
const WPS: &str = "http://schemas.microsoft.com/office/word/2010/wordprocessingShape";
const MC: &str = "http://schemas.openxmlformats.org/markup-compatibility/2006";
const W14: &str = "http://schemas.microsoft.com/office/word/2010/wordml";
const W15: &str = "http://schemas.microsoft.com/office/word/2012/wordml";
const RELATIONSHIPS: &str = "http://schemas.openxmlformats.org/package/2006/relationships";
const REL: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/";

/// The media type of a `.docx` file.
pub const MEDIA_TYPE: &str =
    "application/vnd.openxmlformats-officedocument.wordprocessingml.document";

const WML: &str = "application/vnd.openxmlformats-officedocument.wordprocessingml.";

/// The relationships of one part: to other parts of the package, and to
/// addresses out of it.
#[derive(Default)]
struct Rels {
    entries: Vec<(String, String, String, bool)>,
    /// The identifier of each, by its kind, its target and whether it is
    /// external.
    ids: HashMap<(String, String, bool), String>,
}

impl Rels {
    /// The identifier of a relationship, added when it is new.
    fn add(&mut self, kind: &str, target: &str, external: bool) -> String {
        let entry = match self
            .ids
            .entry((kind.to_owned(), target.to_owned(), external))
        {
            Entry::Occupied(known) => return known.get().clone(),
            Entry::Vacant(entry) => entry,
        };
        let id = format!("rId{}", self.entries.len() + 1);
        self.entries
            .push((id.clone(), kind.to_owned(), target.to_owned(), external));
        entry.insert(id).clone()
    }

    fn xml(&self) -> String {
        let mut x = Xml::new();
        x.open("Relationships", &[("xmlns", RELATIONSHIPS)]);
        for (id, kind, target, external) in &self.entries {
            let kind = if kind.starts_with("http") {
                kind.clone()
            } else {
                format!("{REL}{kind}")
            };
            let mut attrs = vec![
                ("Id", id.as_str()),
                ("Type", kind.as_str()),
                ("Target", target),
            ];
            if *external {
                attrs.push(("TargetMode", "External"));
            }
            x.empty("Relationship", &attrs);
        }
        x.close("Relationships");
        x.finish()
    }
}

/// Which kind of note a part holds, for the number at the start of its
/// text.
#[derive(Clone, Copy, PartialEq, Eq)]
enum NoteKind {
    Footnote,
    Endnote,
}

/// What writing the content of one part needs: its relationships, and
/// what is unique across the document.
struct Part<'a> {
    rels: Rels,
    document: &'a WordDocument,
    /// The identifiers of drawings, unique in the document.
    drawings: &'a mut u32,
    note: Option<NoteKind>,
    /// The paragraph that ends a comment, by its identifier, which
    /// replies name in `commentsExtended.xml`.
    para_id: Option<String>,
}

impl Part<'_> {
    fn media(&mut self, index: usize) -> Option<String> {
        let path = media_path(self.document, index)?;
        Some(self.rels.add("image", &path, false))
    }
}

/// The path of a picture from the folder of the document.
fn media_path(document: &WordDocument, index: usize) -> Option<String> {
    let media = document.media.get(index)?;
    Some(format!("media/image{}.{}", index + 1, media.extension))
}

/// The root of a part of WordprocessingML, with the namespaces its
/// content may use.
fn root(x: &mut Xml, name: &str) {
    x.open(
        name,
        &[
            ("xmlns:w", W),
            ("xmlns:r", R),
            ("xmlns:wp", WP),
            ("xmlns:a", A),
            ("xmlns:pic", PIC),
            ("xmlns:wps", WPS),
            ("xmlns:mc", MC),
            ("xmlns:w14", W14),
            ("mc:Ignorable", "w14"),
        ],
    );
}

/// The root of a part that has properties of text and no content.
fn text_root(x: &mut Xml, name: &str) {
    let names = [
        ("xmlns:w", W),
        ("xmlns:mc", MC),
        ("xmlns:w14", W14),
        ("mc:Ignorable", "w14"),
    ];
    x.open(name, &names);
}

fn on(x: &mut Xml, name: &str, value: Option<bool>) {
    match value {
        Some(true) => x.empty(name, &[]),
        Some(false) => x.val(name, "0"),
        None => {}
    }
}

/// Whether a date is one that `xsd:dateTime` takes, which Word needs:
/// `2026-11-28T21:06:00`, with seconds, perhaps a fraction and a zone.
fn date_time(date: &str) -> bool {
    let b = date.as_bytes();
    let digits = |r: std::ops::Range<usize>| {
        b.get(r)
            .is_some_and(|s| !s.is_empty() && s.iter().all(u8::is_ascii_digit))
    };
    digits(0..4)
        && b.get(4) == Some(&b'-')
        && digits(5..7)
        && b.get(7) == Some(&b'-')
        && digits(8..10)
        && b.get(10) == Some(&b'T')
        && digits(11..13)
        && b.get(13) == Some(&b':')
        && digits(14..16)
        && b.get(16) == Some(&b':')
        && digits(17..19)
        && date.get(19..).is_some_and(|rest| {
            rest.chars()
                .all(|c| c.is_ascii_digit() || ".:+-Z".contains(c))
        })
}

fn revision_attrs(change: &Revision) -> Vec<(&'static str, String)> {
    let mut attrs = vec![
        ("w:id", change.id.to_string()),
        ("w:author", change.author.clone()),
    ];
    if let Some(date) = change.date.as_deref().filter(|d| date_time(d)) {
        attrs.push(("w:date", date.to_owned()));
    }
    attrs
}

fn borrowed<'a>(attrs: &'a [(&'a str, String)]) -> Vec<(&'a str, &'a str)> {
    attrs.iter().map(|(k, v)| (*k, v.as_str())).collect()
}

/// The line around the letters and the fill inside them, after the other
/// properties, as Word writes them.
fn text_effects(x: &mut Xml, p: &RunProps) {
    let fill = |x: &mut Xml, color: Option<Rgb>| match color {
        Some(color) => {
            x.open("w14:solidFill", &[]);
            x.empty("w14:srgbClr", &[("w14:val", &color.hex())]);
            x.close("w14:solidFill");
        }
        None => x.empty("w14:noFill", &[]),
    };
    if let Some(line) = p.text_line {
        let (cap, dash) = match line.map_or(TextDash::Solid, |line| line.dash) {
            TextDash::Solid => ("flat", "solid"),
            TextDash::Dash => ("flat", "sysDash"),
            TextDash::LongDash => ("flat", "dash"),
            TextDash::Dot => ("flat", "sysDot"),
            TextDash::RoundDot => ("rnd", "sysDot"),
        };
        let width = line.map_or(0, |line| line.width).to_string();
        x.open(
            "w14:textOutline",
            &[
                ("w14:w", &width),
                ("w14:cap", cap),
                ("w14:cmpd", "sng"),
                ("w14:algn", "ctr"),
            ],
        );
        fill(x, line.map(|line| line.color));
        x.empty("w14:prstDash", &[("w14:val", dash)]);
        x.empty("w14:round", &[]);
        x.close("w14:textOutline");
    }
    if let Some(color) = p.text_fill {
        x.open("w14:textFill", &[]);
        fill(x, color);
        x.close("w14:textFill");
    }
}

fn run_props(
    x: &mut Xml,
    p: &RunProps,
    former: Option<&(Revision, RunProps)>,
    mark_change: Option<&(Revision, bool)>,
) {
    let mut body = Xml::fragment();
    // The change that inserted or deleted the mark of a paragraph.
    if let Some((change, inserted)) = mark_change {
        body.empty(
            if *inserted { "w:ins" } else { "w:del" },
            &borrowed(&revision_attrs(change)),
        );
    }
    if let Some(style) = &p.style {
        body.val("w:rStyle", style);
    }
    if let Some(font) = &p.font {
        body.empty(
            "w:rFonts",
            &[
                ("w:ascii", font),
                ("w:hAnsi", font),
                ("w:eastAsia", font),
                ("w:cs", font),
            ],
        );
    }
    on(&mut body, "w:b", p.bold);
    on(&mut body, "w:bCs", p.bold);
    on(&mut body, "w:i", p.italic);
    on(&mut body, "w:iCs", p.italic);
    on(&mut body, "w:caps", p.caps);
    on(&mut body, "w:smallCaps", p.small_caps);
    on(&mut body, "w:strike", p.strike);
    on(&mut body, "w:dstrike", p.double_strike);
    on(&mut body, "w:outline", p.outline);
    on(&mut body, "w:shadow", p.shadow);
    if let Some(color) = p.color {
        body.val("w:color", &color.hex());
    }
    if let Some(spacing) = p.spacing {
        body.val("w:spacing", &spacing.to_string());
    }
    if let Some(position) = p.position {
        body.val("w:position", &position.to_string());
    }
    if let Some(size) = p.size {
        body.val("w:sz", &size.to_string());
        body.val("w:szCs", &size.to_string());
    }
    if p.highlight {
        body.val("w:highlight", "yellow");
    }
    if let Some(underline) = p.underline {
        let kind = match underline {
            Underline::None => "none",
            Underline::Single => "single",
            Underline::Double => "double",
            Underline::Thick => "thick",
            Underline::Dotted => "dotted",
            Underline::Dash => "dash",
            Underline::Wave => "wave",
        };
        match p.underline_color {
            Some(color) => body.empty("w:u", &[("w:val", kind), ("w:color", &color.hex())]),
            None => body.val("w:u", kind),
        }
    }
    if let Some(shading) = p.shading {
        body.empty(
            "w:shd",
            &[
                ("w:val", "clear"),
                ("w:color", "auto"),
                ("w:fill", &shading.hex()),
            ],
        );
    }
    if let Some(vertical) = p.vertical {
        body.val(
            "w:vertAlign",
            match vertical {
                VerticalAlign::Baseline => "baseline",
                VerticalAlign::Superscript => "superscript",
                VerticalAlign::Subscript => "subscript",
            },
        );
    }
    if let Some(emphasis) = &p.emphasis {
        body.val("w:em", emphasis);
    }
    if let Some(language) = &p.language {
        body.val("w:lang", language);
    }
    text_effects(&mut body, p);
    if let Some((change, props)) = former {
        // What the text was before a tracked change of its formatting.
        body.open("w:rPrChange", &borrowed(&revision_attrs(change)));
        let mut was = Xml::fragment();
        run_props(&mut was, props, None, None);
        let was = was.finish();
        if was.is_empty() {
            body.empty("w:rPr", &[]);
        } else {
            body.raw(&was);
        }
        body.close("w:rPrChange");
    }
    let body = body.finish();
    if !body.is_empty() {
        x.open("w:rPr", &[]);
        x.raw(&body);
        x.close("w:rPr");
    }
}

fn border(x: &mut Xml, name: &str, border: Option<Border>) {
    let Some(b) = border else { return };
    let style = match b.style {
        BorderStyle::Single => "single",
        BorderStyle::Dashed => "dashed",
        BorderStyle::Dotted => "dotted",
        BorderStyle::Nil => "nil",
    };
    x.empty(
        name,
        &[
            ("w:val", style),
            ("w:sz", &b.size.to_string()),
            ("w:space", &b.space.to_string()),
            ("w:color", &b.color.hex()),
        ],
    );
}

fn para_props(x: &mut Xml, p: &ParaProps, mark: Option<&Paragraph>, part: &mut Part) {
    let mut body = Xml::fragment();
    if let Some(style) = &p.style {
        body.val("w:pStyle", style);
    }
    on(&mut body, "w:keepNext", p.keep_next);
    on(&mut body, "w:keepLines", p.keep_lines);
    on(&mut body, "w:pageBreakBefore", p.page_break_before);
    on(&mut body, "w:widowControl", p.widow_control);
    if let Some((num, level)) = p.numbering {
        body.open("w:numPr", &[]);
        body.val("w:ilvl", &level.to_string());
        body.val("w:numId", &num.to_string());
        body.close("w:numPr");
    }
    if let Some(b) = &p.borders {
        body.open("w:pBdr", &[]);
        border(&mut body, "w:top", b.top);
        border(&mut body, "w:left", b.left);
        border(&mut body, "w:bottom", b.bottom);
        border(&mut body, "w:right", b.right);
        body.close("w:pBdr");
    }
    if let Some(shading) = p.shading {
        body.empty(
            "w:shd",
            &[
                ("w:val", "clear"),
                ("w:color", "auto"),
                ("w:fill", &shading.hex()),
            ],
        );
    }
    if !p.tabs.is_empty() {
        body.open("w:tabs", &[]);
        for tab in &p.tabs {
            let kind = match tab.kind {
                TabKind::Left => "left",
                TabKind::Center => "center",
                TabKind::Right => "right",
                TabKind::Decimal => "decimal",
            };
            let leader = match tab.leader {
                TabLeader::None => "none",
                TabLeader::Dot => "dot",
                TabLeader::Hyphen => "hyphen",
                TabLeader::Underscore => "underscore",
            };
            body.empty(
                "w:tab",
                &[
                    ("w:val", kind),
                    ("w:leader", leader),
                    ("w:pos", &tab.position.to_string()),
                ],
            );
        }
        body.close("w:tabs");
    }
    on(&mut body, "w:suppressAutoHyphens", p.suppress_hyphens);
    on(&mut body, "w:bidi", p.bidi);
    let mut spacing: Vec<(&str, String)> = Vec::new();
    if let Some(before) = p.space_before {
        spacing.push(("w:before", before.to_string()));
    }
    if let Some(after) = p.space_after {
        spacing.push(("w:after", after.to_string()));
    }
    if let Some(line) = p.line {
        let (value, rule) = match line {
            LineSpacing::Auto(v) => (v, "auto"),
            LineSpacing::AtLeast(v) => (v, "atLeast"),
            LineSpacing::Exact(v) => (v, "exact"),
        };
        spacing.push(("w:line", value.to_string()));
        spacing.push(("w:lineRule", rule.to_owned()));
    }
    if !spacing.is_empty() {
        body.empty("w:spacing", &borrowed(&spacing));
    }
    let mut indent: Vec<(&str, String)> = Vec::new();
    if let Some(left) = p.left {
        indent.push(("w:left", left.to_string()));
    }
    if let Some(right) = p.right {
        indent.push(("w:right", right.to_string()));
    }
    match p.first_line {
        Some(first) if first < 0 => indent.push(("w:hanging", (-first).to_string())),
        Some(first) => indent.push(("w:firstLine", first.to_string())),
        None => {}
    }
    if !indent.is_empty() {
        body.empty("w:ind", &borrowed(&indent));
    }
    if let Some(alignment) = p.alignment {
        body.val(
            "w:jc",
            match alignment {
                Justification::Left => "left",
                Justification::Center => "center",
                Justification::Right => "right",
                Justification::Both => "both",
            },
        );
    }
    if let Some(paragraph) = mark {
        run_props(
            &mut body,
            &paragraph.mark,
            None,
            paragraph.mark_change.as_ref(),
        );
        if let Some(section) = &paragraph.section {
            section_props(&mut body, section, part);
        }
    }
    let body = body.finish();
    if !body.is_empty() {
        x.open("w:pPr", &[]);
        x.raw(&body);
        x.close("w:pPr");
    }
}

fn section_props(x: &mut Xml, s: &Section, part: &mut Part) {
    x.open("w:sectPr", &[]);
    let kind = |k: HeaderKind| match k {
        HeaderKind::Default => "default",
        HeaderKind::First => "first",
        HeaderKind::Even => "even",
    };
    for (k, index) in &s.headers {
        let id = part
            .rels
            .add("header", &format!("header{}.xml", index + 1), false);
        x.empty("w:headerReference", &[("w:type", kind(*k)), ("r:id", &id)]);
    }
    for (k, index) in &s.footers {
        let id = part
            .rels
            .add("footer", &format!("footer{}.xml", index + 1), false);
        x.empty("w:footerReference", &[("w:type", kind(*k)), ("r:id", &id)]);
    }
    x.val(
        "w:type",
        match s.start {
            SectionStart::NextPage => "nextPage",
            SectionStart::Continuous => "continuous",
            SectionStart::EvenPage => "evenPage",
            SectionStart::OddPage => "oddPage",
        },
    );
    let (w, h) = (s.page.0.to_string(), s.page.1.to_string());
    if s.landscape {
        x.empty(
            "w:pgSz",
            &[("w:w", &w), ("w:h", &h), ("w:orient", "landscape")],
        );
    } else {
        x.empty("w:pgSz", &[("w:w", &w), ("w:h", &h)]);
    }
    let (top, right, bottom, left) = s.margins;
    x.empty(
        "w:pgMar",
        &[
            ("w:top", &top.to_string()),
            ("w:right", &right.to_string()),
            ("w:bottom", &bottom.to_string()),
            ("w:left", &left.to_string()),
            ("w:header", &s.header_footer.0.to_string()),
            ("w:footer", &s.header_footer.1.to_string()),
            ("w:gutter", "0"),
        ],
    );
    let mut numbers = vec![("w:fmt", s.number_format.name().to_owned())];
    if let Some(start) = s.first_number {
        numbers.push(("w:start", start.to_string()));
    }
    x.empty("w:pgNumType", &borrowed(&numbers));
    x.empty(
        "w:cols",
        &[
            ("w:num", &s.columns.0.max(1).to_string()),
            ("w:space", &s.columns.1.to_string()),
        ],
    );
    if s.title_page {
        x.empty("w:titlePg", &[]);
    }
    if s.vertical {
        x.val("w:textDirection", "tbRl");
    }
    if s.bidi {
        x.empty("w:bidi", &[]);
    }
    x.close("w:sectPr");
}

fn blocks(x: &mut Xml, content: &[Block], part: &mut Part) {
    for block in content {
        match block {
            Block::Paragraph(p) => paragraph(x, p, part),
            Block::Table(t) => table(x, t, part),
        }
    }
}

fn paragraph(x: &mut Xml, p: &Paragraph, part: &mut Part) {
    match part.para_id.take() {
        Some(id) => x.open("w:p", &[("w14:paraId", &id)]),
        None => x.open("w:p", &[]),
    }
    para_props(x, &p.props, Some(p), part);
    inlines(x, &p.content, false, part);
    x.close("w:p");
}

fn inlines(x: &mut Xml, content: &[Inline], deleted: bool, part: &mut Part) {
    let mut i = 0;
    while let Some(inline) = content.get(i) {
        i += 1;
        match inline {
            // The runs next to it with the same reading go in one
            // w:ruby (W071).
            Inline::Run(r) if r.ruby.is_some() => {
                let mut base = vec![r];
                while let Some(Inline::Run(next)) = content.get(i)
                    && next.ruby == r.ruby
                {
                    base.push(next);
                    i += 1;
                }
                ruby(x, &base, deleted, part);
            }
            Inline::Run(r) => run(x, r, deleted, part),
            Inline::Hyperlink { target, content } => {
                match target {
                    LinkTarget::External(url) => {
                        let id = part.rels.add("hyperlink", url, true);
                        x.open("w:hyperlink", &[("r:id", &id)]);
                    }
                    LinkTarget::Bookmark(name) => x.open("w:hyperlink", &[("w:anchor", name)]),
                }
                inlines(x, content, deleted, part);
                x.close("w:hyperlink");
            }
            Inline::Inserted { change, content } => {
                x.open("w:ins", &borrowed(&revision_attrs(change)));
                inlines(x, content, deleted, part);
                x.close("w:ins");
            }
            Inline::Deleted { change, content } => {
                x.open("w:del", &borrowed(&revision_attrs(change)));
                inlines(x, content, true, part);
                x.close("w:del");
            }
            Inline::BookmarkStart { id, name } => {
                x.empty(
                    "w:bookmarkStart",
                    &[("w:id", &id.to_string()), ("w:name", name)],
                );
            }
            Inline::BookmarkEnd { id } => x.empty("w:bookmarkEnd", &[("w:id", &id.to_string())]),
            Inline::CommentStart(id) => {
                x.empty("w:commentRangeStart", &[("w:id", &id.to_string())]);
            }
            Inline::CommentEnd(id) => {
                x.empty("w:commentRangeEnd", &[("w:id", &id.to_string())]);
            }
            Inline::Field { instruction, shown } => {
                // Written as a complex field, runs of w:fldChar and
                // w:instrText, which unlike w:fldSimple may stand inside
                // a tracked insertion or deletion.
                let props = shown.first().map(|r| &r.props);
                let mark = |x: &mut Xml, kind: &str| {
                    x.open("w:r", &[]);
                    if let Some(p) = props {
                        run_props(x, p, None, None);
                    }
                    x.empty("w:fldChar", &[("w:fldCharType", kind)]);
                    x.close("w:r");
                };
                mark(x, "begin");
                x.open("w:r", &[]);
                if let Some(p) = props {
                    run_props(x, p, None, None);
                }
                let name = if deleted {
                    "w:delInstrText"
                } else {
                    "w:instrText"
                };
                x.element(
                    name,
                    &[("xml:space", "preserve")],
                    &format!(" {instruction} "),
                );
                x.close("w:r");
                mark(x, "separate");
                for r in shown {
                    run(x, r, deleted, part);
                }
                mark(x, "end");
            }
        }
    }
}

/// Runs under one reading: a `w:ruby` in a run of its own, the reading in
/// half the size of the text, raised over it.
fn ruby(x: &mut Xml, base: &[&Run], deleted: bool, part: &mut Part) {
    let Some(first) = base.first() else {
        return;
    };
    let size = first.props.size.unwrap_or(24);
    let reading = first.ruby.as_deref().unwrap_or_default();
    x.open("w:r", &[]);
    x.open("w:ruby", &[]);
    x.open("w:rubyPr", &[]);
    x.val("w:rubyAlign", "center");
    x.val("w:hps", &(size / 2).max(1).to_string());
    x.val("w:hpsRaise", &size.to_string());
    x.val("w:hpsBaseText", &size.to_string());
    x.val("w:lid", first.props.language.as_deref().unwrap_or("ja-JP"));
    x.close("w:rubyPr");
    x.open("w:rt", &[]);
    run(
        x,
        &Run {
            props: RunProps {
                size: Some((size / 2).max(1)),
                emphasis: None,
                ..first.props.clone()
            },
            content: vec![RunContent::Text(reading.to_owned())],
            ..Run::default()
        },
        deleted,
        part,
    );
    x.close("w:rt");
    x.open("w:rubyBase", &[]);
    for r in base {
        run(x, r, deleted, part);
    }
    x.close("w:rubyBase");
    x.close("w:ruby");
    x.close("w:r");
}

fn run(x: &mut Xml, r: &Run, deleted: bool, part: &mut Part) {
    x.open("w:r", &[]);
    run_props(x, &r.props, r.former.as_ref(), None);
    for content in &r.content {
        match content {
            RunContent::Text(text) => {
                // A deleted text is kept in w:delText, which Word shows
                // struck out until the deletion is accepted.
                let name = if deleted { "w:delText" } else { "w:t" };
                x.element(name, &[("xml:space", "preserve")], text);
            }
            RunContent::Tab => x.empty("w:tab", &[]),
            RunContent::Break(BreakKind::Line) => x.empty("w:br", &[]),
            RunContent::Break(BreakKind::Column) => x.empty("w:br", &[("w:type", "column")]),
            RunContent::Break(BreakKind::Page) => x.empty("w:br", &[("w:type", "page")]),
            RunContent::FootnoteReference(id) => {
                x.empty("w:footnoteReference", &[("w:id", &id.to_string())]);
            }
            RunContent::EndnoteReference(id) => {
                x.empty("w:endnoteReference", &[("w:id", &id.to_string())]);
            }
            RunContent::NoteNumber => match part.note {
                Some(NoteKind::Endnote) => x.empty("w:endnoteRef", &[]),
                _ => x.empty("w:footnoteRef", &[]),
            },
            RunContent::CommentReference(id) => {
                x.empty("w:commentReference", &[("w:id", &id.to_string())]);
            }
            RunContent::Drawing(d) => drawing(x, d, part),
        }
    }
    x.close("w:r");
}

fn drawing(x: &mut Xml, d: &Drawing, part: &mut Part) {
    let embed = match &d.content {
        DrawingContent::Picture { media, .. } => match part.media(*media) {
            Some(embed) => Some(embed),
            None => return,
        },
        DrawingContent::Chart(chart) if *chart < part.document.charts.len() => {
            let target = format!("charts/chart{}.xml", chart + 1);
            Some(part.rels.add("chart", &target, false))
        }
        DrawingContent::Chart(_) => return,
        DrawingContent::Shape(_) => None,
    };
    *part.drawings += 1;
    let id = part.drawings.to_string();
    let (cx, cy) = (d.size.0.max(1).to_string(), d.size.1.max(1).to_string());
    x.open("w:drawing", &[]);
    let frame = |x: &mut Xml| {
        x.empty("wp:extent", &[("cx", &cx), ("cy", &cy)]);
        x.empty(
            "wp:effectExtent",
            &[("l", "0"), ("t", "0"), ("r", "0"), ("b", "0")],
        );
    };
    let wrap: String;
    match &d.placement {
        Placement::Inline => {
            x.open(
                "wp:inline",
                &[
                    ("distT", "0"),
                    ("distB", "0"),
                    ("distL", "0"),
                    ("distR", "0"),
                ],
            );
            frame(x);
        }
        Placement::Anchored {
            from,
            offset,
            wrap: kind,
            behind,
            order,
            distance,
        } => {
            wrap = distance.max(&0).to_string();
            let order = order.to_string();
            let chart = matches!(d.content, DrawingContent::Chart(_));
            x.open(
                "wp:anchor",
                &[
                    ("distT", &wrap),
                    ("distB", &wrap),
                    ("distL", &wrap),
                    ("distR", &wrap),
                    ("simplePos", "0"),
                    ("relativeHeight", &order),
                    ("behindDoc", if *behind { "1" } else { "0" }),
                    ("locked", "0"),
                    // LibreOffice counts the place of a chart from the margins when
                    // this is on. It says something only of those in a table.
                    ("layoutInCell", if chart { "0" } else { "1" }),
                    ("allowOverlap", "1"),
                ],
            );
            x.empty("wp:simplePos", &[("x", "0"), ("y", "0")]);
            x.open("wp:positionH", &[("relativeFrom", "page")]);
            x.element("wp:posOffset", &[], &offset.0.to_string());
            x.close("wp:positionH");
            let vertical = match from {
                AnchorFrom::Page => "page",
                AnchorFrom::Paragraph => "paragraph",
                AnchorFrom::Line => "line",
            };
            x.open("wp:positionV", &[("relativeFrom", vertical)]);
            x.element("wp:posOffset", &[], &offset.1.to_string());
            x.close("wp:positionV");
            frame(x);
            match kind {
                WrapKind::None => x.empty("wp:wrapNone", &[]),
                WrapKind::TopAndBottom => x.empty("wp:wrapTopAndBottom", &[]),
                side => x.empty(
                    "wp:wrapSquare",
                    &[(
                        "wrapText",
                        match side {
                            WrapKind::Largest => "largest",
                            WrapKind::Left => "left",
                            WrapKind::Right => "right",
                            _ => "bothSides",
                        },
                    )],
                ),
            }
        }
    }
    x.empty(
        "wp:docPr",
        &[("id", &id), ("name", &d.name), ("descr", &d.description)],
    );
    match (&d.content, embed) {
        (DrawingContent::Picture { name, .. }, Some(embed)) => {
            let name = name.as_ref().unwrap_or(&d.name);
            picture(x, &id, name, &embed, &cx, &cy);
        }
        (DrawingContent::Shape(shape), _) => {
            x.empty("wp:cNvGraphicFramePr", &[]);
            x.open("a:graphic", &[]);
            x.open("a:graphicData", &[("uri", WPS)]);
            wps_shape(x, shape, &cx, &cy, part);
            x.close("a:graphicData");
            x.close("a:graphic");
        }
        (DrawingContent::Chart(_), Some(id)) => {
            x.empty("wp:cNvGraphicFramePr", &[]);
            x.open("a:graphic", &[]);
            x.open("a:graphicData", &[("uri", chart::CHART)]);
            x.empty("c:chart", &[("xmlns:c", chart::CHART), ("r:id", &id)]);
            x.close("a:graphicData");
            x.close("a:graphic");
        }
        _ => {}
    }
    match &d.placement {
        Placement::Inline => x.close("wp:inline"),
        Placement::Anchored { .. } => x.close("wp:anchor"),
    }
    x.close("w:drawing");
}

/// The graphic of a picture.
fn picture(x: &mut Xml, id: &str, name: &str, embed: &str, cx: &str, cy: &str) {
    x.open("wp:cNvGraphicFramePr", &[]);
    x.empty("a:graphicFrameLocks", &[("noChangeAspect", "1")]);
    x.close("wp:cNvGraphicFramePr");
    x.open("a:graphic", &[]);
    x.open("a:graphicData", &[("uri", PIC)]);
    x.open("pic:pic", &[]);
    x.open("pic:nvPicPr", &[]);
    x.empty("pic:cNvPr", &[("id", id), ("name", name)]);
    x.empty("pic:cNvPicPr", &[]);
    x.close("pic:nvPicPr");
    x.open("pic:blipFill", &[]);
    x.empty("a:blip", &[("r:embed", embed)]);
    x.open("a:stretch", &[]);
    x.empty("a:fillRect", &[]);
    x.close("a:stretch");
    x.close("pic:blipFill");
    x.open("pic:spPr", &[]);
    x.open("a:xfrm", &[]);
    x.empty("a:off", &[("x", "0"), ("y", "0")]);
    x.empty("a:ext", &[("cx", cx), ("cy", cy)]);
    x.close("a:xfrm");
    x.open("a:prstGeom", &[("prst", "rect")]);
    x.empty("a:avLst", &[]);
    x.close("a:prstGeom");
    x.close("pic:spPr");
    x.close("pic:pic");
    x.close("a:graphicData");
    x.close("a:graphic");
}

/// A shape or a text box of Word, `wps:wsp` (W172).
fn wps_shape(x: &mut Xml, shape: &Shape, cx: &str, cy: &str, part: &mut Part) {
    x.open("wps:wsp", &[]);
    if shape.text_box {
        x.empty("wps:cNvSpPr", &[("txBox", "1")]);
    } else {
        x.empty("wps:cNvSpPr", &[]);
    }
    x.open("wps:spPr", &[]);
    let rotation = shape.rotation.rem_euclid(21_600_000).to_string();
    let mut xfrm = Vec::new();
    if shape.rotation.rem_euclid(21_600_000) != 0 {
        xfrm.push(("rot", rotation.as_str()));
    }
    if shape.flip_horizontal {
        xfrm.push(("flipH", "1"));
    }
    if shape.flip_vertical {
        xfrm.push(("flipV", "1"));
    }
    x.open("a:xfrm", &xfrm);
    x.empty("a:off", &[("x", "0"), ("y", "0")]);
    x.empty("a:ext", &[("cx", cx), ("cy", cy)]);
    x.close("a:xfrm");
    let geometry = if shape.geometry.is_empty() {
        "rect"
    } else {
        &shape.geometry
    };
    x.open("a:prstGeom", &[("prst", geometry)]);
    if shape.adjust.is_empty() {
        x.empty("a:avLst", &[]);
    } else {
        x.open("a:avLst", &[]);
        for (name, value) in &shape.adjust {
            x.empty("a:gd", &[("name", name), ("fmla", &format!("val {value}"))]);
        }
        x.close("a:avLst");
    }
    x.close("a:prstGeom");
    let solid = |x: &mut Xml, color: Rgb| {
        x.open("a:solidFill", &[]);
        x.empty("a:srgbClr", &[("val", &color.hex())]);
        x.close("a:solidFill");
    };
    match shape.fill {
        Some(color) => solid(x, color),
        None => x.empty("a:noFill", &[]),
    }
    match shape.line {
        Some((color, width)) => {
            x.open("a:ln", &[("w", &width.clamp(0, 20_116_800).to_string())]);
            solid(x, color);
            x.close("a:ln");
        }
        None => {
            x.open("a:ln", &[]);
            x.empty("a:noFill", &[]);
            x.close("a:ln");
        }
    }
    x.close("wps:spPr");
    if shape.text_box || !shape.text.is_empty() {
        x.open("wps:txbx", &[]);
        x.open("w:txbxContent", &[]);
        if shape.text.is_empty() {
            x.empty("w:p", &[]);
        } else {
            blocks(x, &shape.text, part);
        }
        x.close("w:txbxContent");
        x.close("wps:txbx");
    }
    let (l, t, r, b) = shape.insets;
    let [l, t, r, b] = [l, t, r, b].map(|v| v.clamp(0, 1 << 30).to_string());
    x.open(
        "wps:bodyPr",
        &[
            ("rot", "0"),
            ("vert", if shape.vertical { "eaVert" } else { "horz" }),
            ("wrap", "square"),
            ("lIns", &l),
            ("tIns", &t),
            ("rIns", &r),
            ("bIns", &b),
            (
                "anchor",
                match shape.anchor {
                    TextAnchor::Top => "t",
                    TextAnchor::Middle => "ctr",
                    TextAnchor::Bottom => "b",
                },
            ),
            ("anchorCtr", "0"),
        ],
    );
    x.empty("a:noAutofit", &[]);
    x.close("wps:bodyPr");
    x.close("wps:wsp");
}

fn cell_borders(x: &mut Xml, b: &ParaBorders) {
    if b.top.is_none() && b.bottom.is_none() && b.left.is_none() && b.right.is_none() {
        return;
    }
    x.open("w:tcBorders", &[]);
    border(x, "w:top", b.top);
    border(x, "w:left", b.left);
    border(x, "w:bottom", b.bottom);
    border(x, "w:right", b.right);
    x.close("w:tcBorders");
}

fn table(x: &mut Xml, t: &Table, part: &mut Part) {
    x.open("w:tbl", &[]);
    x.open("w:tblPr", &[]);
    if t.bidi_visual {
        x.empty("w:bidiVisual", &[]);
    }
    x.empty("w:tblW", &[("w:w", "0"), ("w:type", "auto")]);
    if let Some(alignment) = t.alignment {
        x.val(
            "w:jc",
            match alignment {
                Justification::Center => "center",
                Justification::Right => "right",
                _ => "left",
            },
        );
    }
    x.empty(
        "w:tblInd",
        &[("w:w", &t.indent.to_string()), ("w:type", "dxa")],
    );
    x.empty("w:tblLayout", &[("w:type", "fixed")]);
    x.close("w:tblPr");
    x.open("w:tblGrid", &[]);
    for width in &t.grid {
        x.empty("w:gridCol", &[("w:w", &width.to_string())]);
    }
    x.close("w:tblGrid");
    for row in &t.rows {
        x.open("w:tr", &[]);
        if row.header || row.height.is_some() {
            x.open("w:trPr", &[]);
            if let Some(height) = row.height {
                let rule = if row.exact { "exact" } else { "atLeast" };
                x.empty(
                    "w:trHeight",
                    &[("w:val", &height.to_string()), ("w:hRule", rule)],
                );
            }
            if row.header {
                x.empty("w:tblHeader", &[]);
            }
            x.close("w:trPr");
        }
        for cell in &row.cells {
            x.open("w:tc", &[]);
            x.open("w:tcPr", &[]);
            x.empty(
                "w:tcW",
                &[("w:w", &cell.width.to_string()), ("w:type", "dxa")],
            );
            if cell.span > 1 {
                x.val("w:gridSpan", &cell.span.to_string());
            }
            match cell.vertical_merge {
                Some(true) => x.val("w:vMerge", "restart"),
                Some(false) => x.empty("w:vMerge", &[]),
                None => {}
            }
            cell_borders(x, &cell.borders);
            if let Some(shading) = cell.shading {
                x.empty(
                    "w:shd",
                    &[
                        ("w:val", "clear"),
                        ("w:color", "auto"),
                        ("w:fill", &shading.hex()),
                    ],
                );
            }
            if let Some(margin) = cell.margin {
                let margin = margin.to_string();
                x.open("w:tcMar", &[]);
                for side in ["w:top", "w:left", "w:bottom", "w:right"] {
                    x.empty(side, &[("w:w", &margin), ("w:type", "dxa")]);
                }
                x.close("w:tcMar");
            }
            if let Some(align) = cell.vertical_align {
                x.val(
                    "w:vAlign",
                    match align {
                        CellAlign::Top => "top",
                        CellAlign::Center => "center",
                        CellAlign::Bottom => "bottom",
                    },
                );
            }
            x.close("w:tcPr");
            // A cell holds at least one paragraph, and ends with one.
            blocks(x, &cell.content, part);
            if !matches!(cell.content.last(), Some(Block::Paragraph(_))) {
                x.empty("w:p", &[]);
            }
            x.close("w:tc");
        }
        x.close("w:tr");
    }
    x.close("w:tbl");
}

fn styles_xml(d: &WordDocument) -> String {
    let mut x = Xml::new();
    text_root(&mut x, "w:styles");
    x.open("w:docDefaults", &[]);
    x.open("w:rPrDefault", &[]);
    let mut run = Xml::fragment();
    run_props(&mut run, &d.defaults.0, None, None);
    let run = run.finish();
    if run.is_empty() {
        x.empty("w:rPr", &[]);
    } else {
        x.raw(&run);
    }
    x.close("w:rPrDefault");
    x.open("w:pPrDefault", &[]);
    let mut para = Xml::fragment();
    let mut drawings = 0;
    let mut part = Part {
        rels: Rels::default(),
        document: d,
        drawings: &mut drawings,
        note: None,
        para_id: None,
    };
    para_props(&mut para, &d.defaults.1, None, &mut part);
    let para = para.finish();
    if para.is_empty() {
        x.empty("w:pPr", &[]);
    } else {
        x.raw(&para);
    }
    x.close("w:pPrDefault");
    x.close("w:docDefaults");
    for style in &d.styles {
        let kind = match style.kind {
            StyleKind::Paragraph => "paragraph",
            StyleKind::Character => "character",
        };
        let mut attrs = vec![("w:type", kind), ("w:styleId", style.id.as_str())];
        if style.default {
            attrs.push(("w:default", "1"));
        }
        x.open("w:style", &attrs);
        x.val("w:name", &style.name);
        if let Some(based) = &style.based_on {
            x.val("w:basedOn", based);
        }
        if let Some(next) = &style.next {
            x.val("w:next", next);
        }
        x.empty("w:qFormat", &[]);
        if style.kind == StyleKind::Paragraph {
            para_props(&mut x, &style.paragraph, None, &mut part);
        }
        run_props(&mut x, &style.run, None, None);
        x.close("w:style");
    }
    x.close("w:styles");
    x.finish()
}

/// A level of a list.
fn level(x: &mut Xml, index: usize, l: &Level) {
    x.open("w:lvl", &[("w:ilvl", &index.to_string())]);
    x.val("w:start", &l.start.to_string());
    x.val("w:numFmt", l.format.name());
    x.val(
        "w:suff",
        match l.suffix {
            LevelSuffix::Tab => "tab",
            LevelSuffix::Space => "space",
            LevelSuffix::Nothing => "nothing",
        },
    );
    x.val("w:lvlText", &l.text);
    x.val("w:lvlJc", "left");
    x.open("w:pPr", &[]);
    x.empty(
        "w:ind",
        &[
            ("w:left", &l.left.to_string()),
            ("w:hanging", &l.hanging.to_string()),
        ],
    );
    x.close("w:pPr");
    run_props(x, &l.run, None, None);
    x.close("w:lvl");
}

fn numbering_xml(d: &WordDocument) -> String {
    let mut x = Xml::new();
    text_root(&mut x, "w:numbering");
    for (index, list) in d.abstract_nums.iter().enumerate() {
        x.open("w:abstractNum", &[("w:abstractNumId", &index.to_string())]);
        x.val("w:multiLevelType", "multilevel");
        if let Some(name) = &list.name {
            x.val("w:name", name);
        }
        for (index, l) in list.levels.iter().enumerate() {
            level(&mut x, index, l);
        }
        x.close("w:abstractNum");
    }
    for (index, num) in d.nums.iter().enumerate() {
        x.open("w:num", &[("w:numId", &(index + 1).to_string())]);
        x.val("w:abstractNumId", &num.abstract_num.to_string());
        // One element for each level, with both when it has both.
        for index in 0..9 {
            let start = num.restarts.iter().find(|(at, _)| *at == index);
            let own = num.levels.iter().find(|(at, _)| *at == index);
            if start.is_none() && own.is_none() {
                continue;
            }
            x.open("w:lvlOverride", &[("w:ilvl", &index.to_string())]);
            if let Some((_, start)) = start {
                x.val("w:startOverride", &start.to_string());
            }
            if let Some((_, own)) = own {
                level(&mut x, usize::from(index), own);
            }
            x.close("w:lvlOverride");
        }
        x.close("w:num");
    }
    x.close("w:numbering");
    x.finish()
}

fn note_props(x: &mut Xml, name: &str, p: NoteProps, endnotes_per_section: Option<bool>) {
    x.open(name, &[]);
    if let Some(per_section) = endnotes_per_section {
        x.val("w:pos", if per_section { "sectEnd" } else { "docEnd" });
    }
    x.val("w:numFmt", p.format.name());
    x.val(
        "w:numRestart",
        match p.restart {
            NoteRestart::Continuous => "continuous",
            NoteRestart::EachSection => "eachSect",
            NoteRestart::EachPage => "eachPage",
        },
    );
    let note = if name == "w:footnotePr" {
        "w:footnote"
    } else {
        "w:endnote"
    };
    x.empty(note, &[("w:id", "-1")]);
    x.empty(note, &[("w:id", "0")]);
    x.close(name);
}

fn settings_xml(d: &WordDocument) -> String {
    let s = &d.settings;
    let mut x = Xml::new();
    x.open("w:settings", &[("xmlns:w", W)]);
    if s.mirror_margins {
        x.empty("w:mirrorMargins", &[]);
    }
    if s.track_revisions {
        x.empty("w:trackRevisions", &[]);
    }
    x.val("w:defaultTabStop", &s.default_tab_stop.to_string());
    if s.auto_hyphenation {
        x.empty("w:autoHyphenation", &[]);
    }
    if s.even_and_odd_headers {
        x.empty("w:evenAndOddHeaders", &[]);
    }
    x.val("w:characterSpacingControl", "doNotCompress");
    note_props(&mut x, "w:footnotePr", s.footnotes, None);
    note_props(
        &mut x,
        "w:endnotePr",
        s.endnotes,
        Some(s.endnotes_per_section),
    );
    x.open("w:compat", &[]);
    x.empty(
        "w:compatSetting",
        &[
            ("w:name", "compatibilityMode"),
            ("w:uri", "http://schemas.microsoft.com/office/word"),
            ("w:val", "15"),
        ],
    );
    x.close("w:compat");
    x.close("w:settings");
    x.finish()
}

fn notes_xml(d: &WordDocument, kind: NoteKind, drawings: &mut u32) -> (String, Rels) {
    let (root_name, name, notes) = match kind {
        NoteKind::Footnote => ("w:footnotes", "w:footnote", &d.footnotes),
        NoteKind::Endnote => ("w:endnotes", "w:endnote", &d.endnotes),
    };
    let mut x = Xml::new();
    root(&mut x, root_name);
    for (id, kind_name, mark) in [
        ("-1", "separator", "w:separator"),
        ("0", "continuationSeparator", "w:continuationSeparator"),
    ] {
        x.open(name, &[("w:type", kind_name), ("w:id", id)]);
        x.open("w:p", &[]);
        x.open("w:pPr", &[]);
        x.empty(
            "w:spacing",
            &[("w:after", "0"), ("w:line", "240"), ("w:lineRule", "auto")],
        );
        x.close("w:pPr");
        x.open("w:r", &[]);
        x.empty(mark, &[]);
        x.close("w:r");
        x.close("w:p");
        x.close(name);
    }
    let mut part = Part {
        rels: Rels::default(),
        document: d,
        drawings,
        note: Some(kind),
        para_id: None,
    };
    for note in notes {
        x.open(name, &[("w:id", &note.id.to_string())]);
        blocks(&mut x, &note.content, &mut part);
        if note.content.is_empty() {
            x.empty("w:p", &[]);
        }
        x.close(name);
    }
    x.close(root_name);
    (x.finish(), part.rels)
}

/// The identifier of the last paragraph of a comment, for
/// `commentsExtended.xml`.
fn para_id(comment: u32) -> String {
    format!("{:08X}", (comment & 0x7FFF_FFFF).max(1))
}

fn comments_xml(d: &WordDocument, drawings: &mut u32) -> (String, Rels) {
    let mut x = Xml::new();
    root(&mut x, "w:comments");
    let mut part = Part {
        rels: Rels::default(),
        document: d,
        drawings,
        note: None,
        para_id: None,
    };
    for comment in &d.comments {
        let id = comment.id.to_string();
        let mut attrs = vec![
            ("w:id", id.as_str()),
            ("w:author", comment.author.as_str()),
            ("w:initials", comment.initials.as_str()),
        ];
        if let Some(date) = comment.date.as_deref().filter(|d| date_time(d)) {
            attrs.push(("w:date", date));
        }
        x.open("w:comment", &attrs);
        let last = comment.content.len().saturating_sub(1);
        for (i, p) in comment.content.iter().enumerate() {
            if i == last {
                part.para_id = Some(para_id(comment.id));
            }
            paragraph(&mut x, p, &mut part);
        }
        if comment.content.is_empty() {
            x.empty("w:p", &[("w14:paraId", &para_id(comment.id))]);
        }
        x.close("w:comment");
    }
    x.close("w:comments");
    (x.finish(), part.rels)
}

fn comments_extended_xml(d: &WordDocument) -> String {
    let mut x = Xml::new();
    x.open(
        "w15:commentsEx",
        &[
            ("xmlns:mc", MC),
            ("xmlns:w15", W15),
            ("mc:Ignorable", "w15"),
        ],
    );
    for comment in &d.comments {
        let id = para_id(comment.id);
        match comment.parent {
            Some(parent) => x.empty(
                "w15:commentEx",
                &[
                    ("w15:paraId", &id),
                    ("w15:paraIdParent", &para_id(parent)),
                    ("w15:done", "0"),
                ],
            ),
            None => x.empty("w15:commentEx", &[("w15:paraId", &id), ("w15:done", "0")]),
        }
    }
    x.close("w15:commentsEx");
    x.finish()
}

fn margin_xml(
    d: &WordDocument,
    name: &str,
    content: &[Block],
    drawings: &mut u32,
) -> (String, Rels) {
    let mut x = Xml::new();
    root(&mut x, name);
    let mut part = Part {
        rels: Rels::default(),
        document: d,
        drawings,
        note: None,
        para_id: None,
    };
    blocks(&mut x, content, &mut part);
    if !matches!(content.last(), Some(Block::Paragraph(_))) {
        x.empty("w:p", &[]);
    }
    x.close(name);
    (x.finish(), part.rels)
}

fn core_xml(p: &CoreProperties) -> String {
    let mut x = Xml::new();
    x.open(
        "cp:coreProperties",
        &[
            (
                "xmlns:cp",
                "http://schemas.openxmlformats.org/package/2006/metadata/core-properties",
            ),
            ("xmlns:dc", "http://purl.org/dc/elements/1.1/"),
            ("xmlns:dcterms", "http://purl.org/dc/terms/"),
            ("xmlns:xsi", "http://www.w3.org/2001/XMLSchema-instance"),
        ],
    );
    if !p.title.is_empty() {
        x.element("dc:title", &[], &p.title);
    }
    if !p.creator.is_empty() {
        x.element("dc:creator", &[], &p.creator);
    }
    if !p.description.is_empty() {
        x.element("dc:description", &[], &p.description);
    }
    if !p.keywords.is_empty() {
        x.element("cp:keywords", &[], &p.keywords.join(", "));
    }
    x.close("cp:coreProperties");
    x.finish()
}

fn app_xml() -> String {
    let mut x = Xml::new();
    x.open(
        "Properties",
        &[(
            "xmlns",
            "http://schemas.openxmlformats.org/officeDocument/2006/extended-properties",
        )],
    );
    x.element("Application", &[], "Desk");
    x.close("Properties");
    x.finish()
}

/// Writes a document as the bytes of a `.docx` file.
pub fn write_docx(d: &WordDocument) -> Result<Vec<u8>, OoxmlError> {
    let mut parts: Vec<(String, Cow<'_, [u8]>)> = Vec::new();
    let mut overrides: Vec<(String, String)> = Vec::new();
    let mut drawings = 0u32;
    let add = |parts: &mut Vec<(String, Cow<'_, [u8]>)>,
               overrides: &mut Vec<(String, String)>,
               name: String,
               kind: Option<&str>,
               data: Vec<u8>| {
        if let Some(kind) = kind {
            overrides.push((format!("/{name}"), kind.to_owned()));
        }
        parts.push((name, data.into()));
    };
    let rels_of = |name: &str| {
        let (folder, file) = name.rsplit_once('/').unwrap_or(("", name));
        format!("{folder}/_rels/{file}.rels")
    };

    // The body, whose relationships also name the other parts.
    let mut x = Xml::new();
    root(&mut x, "w:document");
    x.open("w:body", &[]);
    let mut part = Part {
        rels: Rels::default(),
        document: d,
        drawings: &mut drawings,
        note: None,
        para_id: None,
    };
    blocks(&mut x, &d.body, &mut part);
    section_props(&mut x, &d.section, &mut part);
    x.close("w:body");
    x.close("w:document");
    let mut rels = part.rels;
    add(
        &mut parts,
        &mut overrides,
        "word/document.xml".into(),
        Some(&format!("{WML}document.main+xml")),
        x.finish().into_bytes(),
    );
    rels.add("styles", "styles.xml", false);
    add(
        &mut parts,
        &mut overrides,
        "word/styles.xml".into(),
        Some(&format!("{WML}styles+xml")),
        styles_xml(d).into_bytes(),
    );
    rels.add("settings", "settings.xml", false);
    add(
        &mut parts,
        &mut overrides,
        "word/settings.xml".into(),
        Some(&format!("{WML}settings+xml")),
        settings_xml(d).into_bytes(),
    );
    if !d.nums.is_empty() {
        rels.add("numbering", "numbering.xml", false);
        add(
            &mut parts,
            &mut overrides,
            "word/numbering.xml".into(),
            Some(&format!("{WML}numbering+xml")),
            numbering_xml(d).into_bytes(),
        );
    }
    // Footnotes and endnotes are always there, as the settings name their
    // separators.
    for (kind, file, content_type) in [
        (NoteKind::Footnote, "footnotes", "footnotes"),
        (NoteKind::Endnote, "endnotes", "endnotes"),
    ] {
        let (xml, part_rels) = notes_xml(d, kind, &mut drawings);
        rels.add(content_type, &format!("{file}.xml"), false);
        let name = format!("word/{file}.xml");
        if !part_rels.entries.is_empty() {
            add(
                &mut parts,
                &mut overrides,
                rels_of(&name),
                None,
                part_rels.xml().into_bytes(),
            );
        }
        add(
            &mut parts,
            &mut overrides,
            name,
            Some(&format!("{WML}{content_type}+xml")),
            xml.into_bytes(),
        );
    }
    if !d.comments.is_empty() {
        let (xml, part_rels) = comments_xml(d, &mut drawings);
        rels.add("comments", "comments.xml", false);
        if !part_rels.entries.is_empty() {
            add(
                &mut parts,
                &mut overrides,
                "word/_rels/comments.xml.rels".into(),
                None,
                part_rels.xml().into_bytes(),
            );
        }
        add(
            &mut parts,
            &mut overrides,
            "word/comments.xml".into(),
            Some(&format!("{WML}comments+xml")),
            xml.into_bytes(),
        );
        rels.add(
            "http://schemas.microsoft.com/office/2011/relationships/commentsExtended",
            "commentsExtended.xml",
            false,
        );
        add(
            &mut parts,
            &mut overrides,
            "word/commentsExtended.xml".into(),
            Some(&format!("{WML}commentsExtended+xml")),
            comments_extended_xml(d).into_bytes(),
        );
    }
    for (kind, root_name, list) in [
        ("header", "w:hdr", &d.headers),
        ("footer", "w:ftr", &d.footers),
    ] {
        for (index, content) in list.iter().enumerate() {
            let (xml, part_rels) = margin_xml(d, root_name, content, &mut drawings);
            let name = format!("word/{kind}{}.xml", index + 1);
            if !part_rels.entries.is_empty() {
                add(
                    &mut parts,
                    &mut overrides,
                    rels_of(&name),
                    None,
                    part_rels.xml().into_bytes(),
                );
            }
            add(
                &mut parts,
                &mut overrides,
                name,
                Some(&format!("{WML}{kind}+xml")),
                xml.into_bytes(),
            );
        }
    }
    add(
        &mut parts,
        &mut overrides,
        "word/_rels/document.xml.rels".into(),
        None,
        rels.xml().into_bytes(),
    );
    let mut extensions: Vec<(&str, &str)> = Vec::new();
    for (index, media) in d.media.iter().enumerate() {
        if !extensions.iter().any(|(e, _)| *e == media.extension) {
            extensions.push((media.extension, media.content_type));
        }
        parts.push((
            format!("word/media/image{}.{}", index + 1, media.extension),
            Cow::Borrowed(&*media.data),
        ));
    }
    for (index, chart) in d.charts.iter().enumerate() {
        let (number, mut rels) = (index + 1, Rels::default());
        let book = format!("Microsoft_Excel_Worksheet{number}.xlsx");
        let id = rels.add("package", &format!("../embeddings/{book}"), false);
        let mut media = |at| {
            let path = format!("../{}", media_path(d, at)?);
            Some(rels.add("image", &path, false))
        };
        let written = chart::write::write(chart, &id, &mut media)?;
        let name = format!("word/charts/chart{number}.xml");
        let rels = (rels_of(&name), None, rels.xml().into_bytes());
        let own = (name, Some(chart::CHART_TYPE), written.xml.into_bytes());
        let book = (format!("word/embeddings/{book}"), None, written.book);
        for (name, kind, data) in [rels, own, book] {
            add(&mut parts, &mut overrides, name, kind, data);
        }
    }
    if !d.charts.is_empty() {
        extensions.push(("xlsx", chart::BOOK_TYPE));
    }
    add(
        &mut parts,
        &mut overrides,
        "docProps/core.xml".into(),
        Some("application/vnd.openxmlformats-package.core-properties+xml"),
        core_xml(&d.properties).into_bytes(),
    );
    add(
        &mut parts,
        &mut overrides,
        "docProps/app.xml".into(),
        Some("application/vnd.openxmlformats-officedocument.extended-properties+xml"),
        app_xml().into_bytes(),
    );
    let mut package = Rels::default();
    package.add("officeDocument", "word/document.xml", false);
    package.add(
        "http://schemas.openxmlformats.org/package/2006/relationships/metadata/core-properties",
        "docProps/core.xml",
        false,
    );
    package.add("extended-properties", "docProps/app.xml", false);

    let mut types = Xml::new();
    types.open(
        "Types",
        &[(
            "xmlns",
            "http://schemas.openxmlformats.org/package/2006/content-types",
        )],
    );
    types.empty(
        "Default",
        &[
            ("Extension", "rels"),
            (
                "ContentType",
                "application/vnd.openxmlformats-package.relationships+xml",
            ),
        ],
    );
    types.empty(
        "Default",
        &[("Extension", "xml"), ("ContentType", "application/xml")],
    );
    for (extension, content_type) in extensions {
        types.empty(
            "Default",
            &[("Extension", extension), ("ContentType", content_type)],
        );
    }
    for (name, kind) in &overrides {
        types.empty("Override", &[("PartName", name), ("ContentType", kind)]);
    }
    types.close("Types");

    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    zip.start_file("[Content_Types].xml", options)?;
    zip.write_all(types.finish().as_bytes())?;
    zip.start_file("_rels/.rels", options)?;
    zip.write_all(package.xml().as_bytes())?;
    for (name, data) in parts {
        zip.start_file(name, options)?;
        zip.write_all(&data)?;
    }
    Ok(zip.finish()?.into_inner())
}

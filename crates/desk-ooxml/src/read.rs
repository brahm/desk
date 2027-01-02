// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: MPL-2.0

//! The reader of a `.docx` package: the parts that its relationships
//! name, read into the model of [`crate::wml`].
//!
//! Word keeps a field as runs (`w:fldChar` and `w:instrText`) that may
//! hold other fields; those that begin and end in one paragraph, or in
//! one link or tracked change of it, become [`Inline::Field`], a link
//! field becomes a link, and the text of a field that runs over several
//! paragraphs, as a table of contents does, is kept as text. Shapes and
//! text boxes (`wps:wsp`) are read with their text; a shape in the text
//! of another is not, and its text follows the paragraph it is in.

use std::collections::{HashMap, HashSet};
use std::io::{Cursor, Read};

use zip::ZipArchive;

use crate::chart::{Chart, read as chart};
use crate::dml::Theme;
use crate::error::OoxmlError;
use crate::tree::{Element, parse};
use crate::wml::*;

/// The most bytes read from one part of the package, so that a small
/// file cannot unpack into an endless one.
pub const MAX_PART: u64 = 64 << 20;

/// The most pictures read from one document.
const MAX_MEDIA: usize = 4096;

/// The most bytes of pictures read from one document.
const MAX_MEDIA_BYTES: usize = 512 << 20;

/// The most charts read from one document.
const MAX_CHARTS: usize = 4096;

/// The main document of a package, by the type of its relationship.
const OFFICE_DOCUMENT: &str = "officeDocument";

/// Reads a `.docx` package.
pub fn read_docx(bytes: &[u8]) -> Result<WordDocument, OoxmlError> {
    let mut package = Package {
        zip: ZipArchive::new(Cursor::new(bytes))?,
        media_bytes: 0,
        unread: HashSet::new(),
    };
    let main = package
        .rels("")
        .into_iter()
        .find(|r| r.kind == OFFICE_DOCUMENT && !r.external)
        .map(|r| r.target)
        .unwrap_or_else(|| "word/document.xml".to_owned());
    let root = package.xml(&main)?.ok_or(OoxmlError::NotWord)?;
    if !root.is("w:document") {
        return Err(OoxmlError::NotWord);
    }
    let rels = package.rels(&main);
    let mut reader = Reader {
        package,
        doc: WordDocument::default(),
        rels: by_id(rels.clone()),
        media: HashMap::new(),
        headers: HashMap::new(),
        footers: HashMap::new(),
        // The pages of the last section, which every part is read
        // against, headers and notes too.
        page: root
            .child("w:body")
            .and_then(|b| b.child("w:sectPr"))
            .map(PageBox::of)
            .unwrap_or_default(),
        para_ids: HashMap::new(),
        note: false,
        num_ids: HashMap::new(),
        theme: Theme::default(),
        in_shape: false,
        charts: HashMap::new(),
        chart_values: chart::MAX_VALUES,
    };
    reader.read_theme(&rels)?;
    reader.read_numbering(&rels)?;
    reader.read_styles(&rels)?;
    reader.read_settings(&rels)?;
    reader.read_notes(&rels)?;
    reader.read_comments(&rels)?;
    let body = root.child("w:body");
    if let Some(body) = body {
        if let Some(sect) = body.child("w:sectPr") {
            reader.doc.section = reader.section(sect);
        }
        reader.doc.body = reader.blocks(body);
    }
    reader.read_core();
    Ok(reader.doc)
}

/// The size of a page and its margins, in twips: what a picture placed
/// from the page or the margins, by an offset or an alignment, is placed
/// against. Word places it against the section it is in; this is the last
/// section, which most documents have alone.
#[derive(Clone, Copy, Debug)]
struct PageBox {
    size: (i64, i64),
    /// Top, right, bottom and left.
    margins: (i64, i64, i64, i64),
}

impl Default for PageBox {
    fn default() -> Self {
        Self {
            size: (12_240, 15_840),
            margins: (1440, 1440, 1440, 1440),
        }
    }
}

impl PageBox {
    fn of(e: &Element) -> Self {
        let mut page = Self::default();
        let get = |e: &Element, name: &str, d: i64| {
            twips(e.attr(name))
                .map_or(d, i64::from)
                .clamp(-(1 << 24), 1 << 24)
        };
        if let Some(size) = e.child("w:pgSz") {
            page.size = (get(size, "w:w", 12_240), get(size, "w:h", 15_840));
        }
        if let Some(m) = e.child("w:pgMar") {
            page.margins = (
                get(m, "w:top", 1440),
                get(m, "w:right", 1440),
                get(m, "w:bottom", 1440),
                get(m, "w:left", 1440).saturating_add(get(m, "w:gutter", 0).max(0)),
            );
        }
        page
    }
}

/// A relationship of a part.
#[derive(Clone, Debug)]
struct Rel {
    id: String,
    /// The last segment of its type, as `image` or `header`.
    kind: String,
    /// The part it names, as a path in the package, or the address of an
    /// external one.
    target: String,
    external: bool,
}

struct Package<'a> {
    zip: ZipArchive<Cursor<&'a [u8]>>,
    media_bytes: usize,
    /// The parts that could not be read, which are not unpacked again
    /// each time the document names them (S-029).
    unread: HashSet<String>,
}

impl Package<'_> {
    /// The bytes of a part, none when it is missing or too large.
    fn bytes(&mut self, name: &str) -> Result<Option<Vec<u8>>, OoxmlError> {
        if self.unread.contains(name) {
            return Ok(None);
        }
        let read = self.unpack(name);
        if !matches!(read, Ok(Some(_))) {
            self.unread.insert(name.to_owned());
        }
        read
    }

    fn unpack(&mut self, name: &str) -> Result<Option<Vec<u8>>, OoxmlError> {
        let Ok(file) = self.zip.by_name(name) else {
            return Ok(None);
        };
        let mut bytes = Vec::new();
        file.take(MAX_PART + 1).read_to_end(&mut bytes)?;
        if bytes.len() as u64 > MAX_PART {
            return Err(OoxmlError::Malformed(format!("{name} is too large")));
        }
        Ok(Some(bytes))
    }

    /// The XML of a part, parsed.
    fn xml(&mut self, name: &str) -> Result<Option<Element>, OoxmlError> {
        let Some(bytes) = self.bytes(name)? else {
            return Ok(None);
        };
        let read = decode(&bytes)
            .ok_or_else(|| OoxmlError::Malformed(format!("{name} is neither UTF-8 nor UTF-16")))
            .and_then(|text| parse(&text));
        if read.is_err() {
            self.unread.insert(name.to_owned());
        }
        read.map(Some)
    }

    /// The relationships of a part, or of the package for an empty name.
    fn rels(&mut self, part: &str) -> Vec<Rel> {
        let (dir, file) = match part.rsplit_once('/') {
            Some((dir, file)) => (dir, file),
            None => ("", part),
        };
        let name = if part.is_empty() {
            "_rels/.rels".to_owned()
        } else if dir.is_empty() {
            format!("_rels/{file}.rels")
        } else {
            format!("{dir}/_rels/{file}.rels")
        };
        let Ok(Some(root)) = self.xml(&name) else {
            return Vec::new();
        };
        root.children_named("rel:Relationship")
            .filter_map(|r| {
                let id = r.attr("Id")?.to_owned();
                let kind = r.attr("Type")?.rsplit('/').next()?.to_owned();
                let target = r.attr("Target")?;
                let external = r.attr("TargetMode") == Some("External");
                let target = if external {
                    target.to_owned()
                } else {
                    resolve(dir, target)?
                };
                Some(Rel {
                    id,
                    kind,
                    target,
                    external,
                })
            })
            .collect()
    }
}

/// The text of a part: UTF-8, or UTF-16 with its byte order mark.
fn decode(bytes: &[u8]) -> Option<String> {
    if let Some(rest) = bytes.strip_prefix(b"\xEF\xBB\xBF") {
        return String::from_utf8(rest.to_vec()).ok();
    }
    let units = |little: bool, rest: &[u8]| -> Option<String> {
        let words: Vec<u16> = rest
            .as_chunks::<2>()
            .0
            .iter()
            .map(|&c| {
                if little {
                    u16::from_le_bytes(c)
                } else {
                    u16::from_be_bytes(c)
                }
            })
            .collect();
        String::from_utf16(&words).ok()
    };
    if let Some(rest) = bytes.strip_prefix(b"\xFF\xFE") {
        return units(true, rest);
    }
    if let Some(rest) = bytes.strip_prefix(b"\xFE\xFF") {
        return units(false, rest);
    }
    String::from_utf8(bytes.to_vec()).ok()
}

/// A target relative to the folder of its part, as a path in the
/// package; none for one that leaves the package.
fn resolve(dir: &str, target: &str) -> Option<String> {
    let mut parts: Vec<&str> = Vec::new();
    let (start, target) = match target.strip_prefix('/') {
        Some(rest) => ("", rest),
        None => (dir, target),
    };
    for segment in start.split('/').chain(target.split('/')) {
        match segment {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            s => parts.push(s),
        }
    }
    let path = parts.join("/");
    // A target may be written with escapes, as `media/image%201.png`.
    Some(unescape(&path))
}

fn unescape(path: &str) -> String {
    let bytes = path.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while let Some(&b) = bytes.get(i) {
        if b == b'%'
            && let Some(hex) = path.get(i + 1..i + 3)
            && let Ok(v) = u8::from_str_radix(hex, 16)
        {
            out.push(v);
            i += 3;
        } else {
            out.push(b);
            i += 1;
        }
    }
    String::from_utf8(out).unwrap_or_else(|_| path.to_owned())
}

/// Relationships by their identifiers, the first of each.
fn by_id(rels: Vec<Rel>) -> HashMap<String, Rel> {
    rels.into_iter().rev().map(|r| (r.id.clone(), r)).collect()
}

struct Reader<'a> {
    package: Package<'a>,
    doc: WordDocument,
    /// The relationships of the part being read, by their identifiers.
    rels: HashMap<String, Rel>,
    /// The pictures read, by their part.
    media: HashMap<String, usize>,
    /// The headers and footers read, by their part.
    headers: HashMap<String, usize>,
    footers: HashMap<String, usize>,
    /// The size and the margins of the pages, which objects placed from
    /// the page or the margins are placed against.
    page: PageBox,
    /// The comments by the `w14:paraId` of their last paragraph, which
    /// `commentsExtended.xml` names them by.
    para_ids: HashMap<String, u32>,
    /// Whether a note is being read, where `w:footnoteRef` stands.
    note: bool,
    /// The places of the lists from 1, by their `w:numId`.
    num_ids: HashMap<u32, u32>,
    /// The colors of the theme, which shapes name.
    theme: Theme,
    /// Whether the text of a shape is being read: a shape in it is not
    /// read as one, and its text goes after the paragraph.
    in_shape: bool,
    /// The place of each chart by its part; none for one that does not read.
    charts: HashMap<String, Option<usize>>,
    /// How many more values the charts can have.
    chart_values: usize,
}

/// What the runs of a paragraph hold before the fields are put together.
#[expect(
    clippy::large_enum_variant,
    reason = "nearly every piece is an inline, which a box would only add an allocation to"
)]
enum Piece {
    Inline(Inline),
    Begin,
    Instruction(String),
    Separate,
    End,
}

fn on(e: &Element, name: &str) -> Option<bool> {
    e.child(name)
        .map(|c| !matches!(c.attr("w:val"), Some("0" | "false" | "off")))
}

fn number<T: std::str::FromStr>(value: Option<&str>) -> Option<T> {
    value?.trim().parse().ok()
}

/// A length that Word may write as a number or, rarely, with a unit.
fn twips(value: Option<&str>) -> Option<i32> {
    let value = value?.trim();
    if let Ok(v) = value.parse::<i32>() {
        return Some(v);
    }
    let (n, factor) = if let Some(n) = value.strip_suffix("pt") {
        (n, 20.0)
    } else if let Some(n) = value.strip_suffix("in") {
        (n, 1440.0)
    } else if let Some(n) = value.strip_suffix("cm") {
        (n, 1440.0 / 2.54)
    } else if let Some(n) = value.strip_suffix("mm") {
        (n, 144.0 / 2.54)
    } else {
        (value, 1.0)
    };
    let v = n.parse::<f64>().ok()? * factor;
    v.is_finite().then(|| v.round().clamp(-1e9, 1e9) as i32)
}

fn rgb(value: Option<&str>) -> Option<Rgb> {
    let value = value?;
    if value.len() != 6 {
        return None;
    }
    let n = u32::from_str_radix(value, 16).ok()?;
    Some(Rgb((n >> 16) as u8, (n >> 8) as u8, n as u8))
}

fn num_format(value: Option<&str>) -> NumFormat {
    value.map_or(NumFormat::Decimal, NumFormat::from_name)
}

fn revision(e: &Element) -> Revision {
    Revision {
        id: number(e.attr("w:id")).unwrap_or(0),
        author: e.attr("w:author").unwrap_or_default().to_owned(),
        date: e.attr("w:date").map(str::to_owned),
    }
}

/// The line around the letters. Those of `w14` have the names and the values
/// of DrawingML.
fn text_line(e: &Element, theme: &Theme) -> Option<Option<TextLine>> {
    let line = e.child("w14:textOutline")?.as_drawing();
    let color = theme.fill_in(&line)?;
    let round = line.attr("cap") == Some("rnd");
    let dash = line.child("a:prstDash").and_then(|d| d.attr("val"));
    Some(color.map(|color| TextLine {
        color,
        // As wide as DrawingML lets a line be.
        width: number(line.attr("w")).unwrap_or(9_525).min(20_116_800),
        dash: match dash {
            None | Some("solid") => TextDash::Solid,
            Some("dot" | "sysDot") if round => TextDash::RoundDot,
            Some("dot" | "sysDot") => TextDash::Dot,
            Some("sysDash") => TextDash::Dash,
            Some(_) => TextDash::LongDash,
        },
    }))
}

fn run_props(e: &Element, theme: &Theme) -> RunProps {
    let fonts = e.child("w:rFonts");
    let font = fonts
        .and_then(|f| f.attr("w:ascii").or(f.attr("w:hAnsi")).or(f.attr("w:cs")))
        .filter(|f| !f.is_empty())
        .map(str::to_owned);
    let underline = e.child("w:u").map(|u| match u.attr("w:val") {
        Some("none") => Underline::None,
        Some("double") => Underline::Double,
        Some("thick") => Underline::Thick,
        Some(v) if v.starts_with("dotted") => Underline::Dotted,
        Some(v) if v.starts_with("dash") || v.contains("Dash") => Underline::Dash,
        Some(v) if v.starts_with("wav") => Underline::Wave,
        _ => Underline::Single,
    });
    RunProps {
        style: e.val("w:rStyle").map(str::to_owned),
        font,
        size: number(e.val("w:sz")),
        bold: on(e, "w:b"),
        italic: on(e, "w:i"),
        underline,
        underline_color: rgb(e.child("w:u").and_then(|u| u.attr("w:color"))),
        strike: on(e, "w:strike"),
        double_strike: on(e, "w:dstrike"),
        color: rgb(e.val("w:color")),
        shading: rgb(e.child("w:shd").and_then(|s| s.attr("w:fill"))),
        highlight: e.val("w:highlight").is_some_and(|v| v != "none"),
        vertical: e.val("w:vertAlign").map(|v| match v {
            "superscript" => VerticalAlign::Superscript,
            "subscript" => VerticalAlign::Subscript,
            _ => VerticalAlign::Baseline,
        }),
        position: number(e.val("w:position")),
        caps: on(e, "w:caps"),
        small_caps: on(e, "w:smallCaps"),
        spacing: twips(e.val("w:spacing")),
        outline: on(e, "w:outline"),
        text_line: text_line(e, theme),
        text_fill: (e.child("w14:textFill")).and_then(|fill| theme.paint_in(&fill.as_drawing())),
        shadow: on(e, "w:shadow"),
        language: e.val("w:lang").map(str::to_owned),
        emphasis: e.val("w:em").map(str::to_owned),
    }
}

fn border(e: Option<&Element>) -> Option<Border> {
    let e = e?;
    let style = match e.attr("w:val") {
        Some("nil" | "none") => BorderStyle::Nil,
        Some("dashed" | "dashSmallGap" | "dotDash" | "dotDotDash") => BorderStyle::Dashed,
        Some("dotted") => BorderStyle::Dotted,
        _ => BorderStyle::Single,
    };
    Some(Border {
        style,
        size: number(e.attr("w:sz")).unwrap_or(4),
        color: rgb(e.attr("w:color")).unwrap_or(Rgb(0, 0, 0)),
        space: number(e.attr("w:space")).unwrap_or(0),
    })
}

fn borders(e: Option<&Element>) -> Option<ParaBorders> {
    let e = e?;
    Some(ParaBorders {
        top: border(e.child("w:top")),
        bottom: border(e.child("w:bottom")),
        left: border(e.child("w:left").or(e.child("w:start"))),
        right: border(e.child("w:right").or(e.child("w:end"))),
    })
}

fn para_props(e: &Element) -> ParaProps {
    let numbering = e.child("w:numPr").and_then(|n| {
        let num = number(n.val("w:numId"))?;
        Some((num, number(n.val("w:ilvl")).unwrap_or(0u8).min(8)))
    });
    let spacing = e.child("w:spacing");
    let line = spacing.and_then(|s| {
        let value = number::<i64>(s.attr("w:line"))?.clamp(0, i64::from(u32::MAX)) as u32;
        Some(match s.attr("w:lineRule") {
            Some("exact") => LineSpacing::Exact(value),
            Some("atLeast") => LineSpacing::AtLeast(value),
            _ => LineSpacing::Auto(value),
        })
    });
    let ind = e.child("w:ind");
    let first_line = ind.and_then(|i| {
        twips(i.attr("w:hanging"))
            .map(|h| -h)
            .or(twips(i.attr("w:firstLine")))
    });
    let tabs = e
        .child("w:tabs")
        .map(|t| {
            t.children_named("w:tab")
                .filter_map(|tab| {
                    let kind = match tab.attr("w:val")? {
                        "clear" | "bar" => return None,
                        "center" => TabKind::Center,
                        "right" | "end" => TabKind::Right,
                        "decimal" => TabKind::Decimal,
                        _ => TabKind::Left,
                    };
                    let leader = match tab.attr("w:leader") {
                        Some("dot" | "middleDot") => TabLeader::Dot,
                        Some("hyphen") => TabLeader::Hyphen,
                        Some("underscore" | "heavy") => TabLeader::Underscore,
                        _ => TabLeader::None,
                    };
                    Some(TabStop {
                        position: twips(tab.attr("w:pos"))?,
                        kind,
                        leader,
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    let unsigned = |v: Option<&str>| twips(v).map(|v| v.max(0) as u32);
    ParaProps {
        style: e.val("w:pStyle").map(str::to_owned),
        numbering,
        alignment: e.val("w:jc").and_then(|v| match v {
            "left" | "start" => Some(Justification::Left),
            "center" => Some(Justification::Center),
            "right" | "end" => Some(Justification::Right),
            "both" | "distribute" | "justify" | "lowKashida" | "mediumKashida" | "highKashida"
            | "thaiDistribute" => Some(Justification::Both),
            _ => None,
        }),
        bidi: on(e, "w:bidi"),
        space_before: spacing.and_then(|s| unsigned(s.attr("w:before"))),
        space_after: spacing.and_then(|s| unsigned(s.attr("w:after"))),
        line,
        left: ind.and_then(|i| twips(i.attr("w:left")).or(twips(i.attr("w:start")))),
        right: ind.and_then(|i| twips(i.attr("w:right")).or(twips(i.attr("w:end")))),
        first_line,
        keep_next: on(e, "w:keepNext"),
        keep_lines: on(e, "w:keepLines"),
        page_break_before: on(e, "w:pageBreakBefore"),
        widow_control: on(e, "w:widowControl"),
        suppress_hyphens: on(e, "w:suppressAutoHyphens"),
        tabs,
        shading: rgb(e.child("w:shd").and_then(|s| s.attr("w:fill"))),
        borders: borders(e.child("w:pBdr")),
    }
}

/// The level of a list.
fn level(e: &Element, theme: &Theme) -> Level {
    let ind = e.child("w:pPr").and_then(|p| p.child("w:ind"));
    Level {
        start: number(e.val("w:start")).unwrap_or(1),
        format: num_format(e.val("w:numFmt")),
        text: e.val("w:lvlText").unwrap_or_default().to_owned(),
        suffix: match e.val("w:suff") {
            Some("space") => LevelSuffix::Space,
            Some("nothing") => LevelSuffix::Nothing,
            _ => LevelSuffix::Tab,
        },
        left: ind
            .and_then(|i| twips(i.attr("w:left")).or(twips(i.attr("w:start"))))
            .unwrap_or(0),
        hanging: ind
            .and_then(|i| twips(i.attr("w:hanging")).or(twips(i.attr("w:firstLine")).map(|f| -f)))
            .unwrap_or(0),
        run: (e.child("w:rPr"))
            .map(|props| run_props(props, theme))
            .unwrap_or_default(),
    }
}

/// A list's levels by their `w:ilvl`, in order and at most nine.
fn levels(e: &Element, theme: &Theme) -> Vec<(u8, Level)> {
    let mut out: Vec<(u8, Level)> = e
        .children_named("w:lvl")
        .filter_map(|l| {
            let index: u8 = number(l.attr("w:ilvl"))?;
            (index < 9).then(|| (index, level(l, theme)))
        })
        .collect();
    out.sort_by_key(|(i, _)| *i);
    out.dedup_by_key(|(i, _)| *i);
    out
}

impl Reader<'_> {
    fn rel(&self, id: &str) -> Option<&Rel> {
        self.rels.get(id)
    }

    /// The parts that the main document names by the type of their
    /// relationship.
    fn part_of(rels: &[Rel], kind: &str) -> Option<String> {
        rels.iter()
            .find(|r| r.kind == kind && !r.external)
            .map(|r| r.target.clone())
    }

    fn read_styles(&mut self, rels: &[Rel]) -> Result<(), OoxmlError> {
        let Some(name) = Self::part_of(rels, "styles") else {
            return Ok(());
        };
        let Some(root) = self.package.xml(&name)? else {
            return Ok(());
        };
        if let Some(defaults) = root.child("w:docDefaults") {
            let run = defaults
                .child("w:rPrDefault")
                .and_then(|d| d.child("w:rPr"))
                .map(|props| run_props(props, &self.theme))
                .unwrap_or_default();
            let para = defaults
                .child("w:pPrDefault")
                .and_then(|d| d.child("w:pPr"))
                .map(para_props)
                .unwrap_or_default();
            self.doc.defaults = (run, para);
        }
        // Word keeps the first style of an id; a file that repeats one id
        // thousands of times must not make thousands of styles to name.
        let mut ids = std::collections::HashSet::new();
        for style in root.children_named("w:style") {
            let kind = match style.attr("w:type") {
                Some("paragraph") => StyleKind::Paragraph,
                Some("character") => StyleKind::Character,
                _ => continue,
            };
            let Some(id) = style.attr("w:styleId") else {
                continue;
            };
            if !ids.insert(id) {
                continue;
            }
            self.doc.styles.push(Style {
                id: id.to_owned(),
                name: style.val("w:name").unwrap_or(id).to_owned(),
                kind,
                based_on: style.val("w:basedOn").map(str::to_owned),
                next: style.val("w:next").map(str::to_owned),
                default: matches!(style.attr("w:default"), Some("1" | "true" | "on")),
                paragraph: style
                    .child("w:pPr")
                    .map(|p| self.para_props(p))
                    .unwrap_or_default(),
                run: (style.child("w:rPr"))
                    .map(|props| run_props(props, &self.theme))
                    .unwrap_or_default(),
            });
        }
        Ok(())
    }

    fn read_numbering(&mut self, rels: &[Rel]) -> Result<(), OoxmlError> {
        let Some(name) = Self::part_of(rels, "numbering") else {
            return Ok(());
        };
        let Some(root) = self.package.xml(&name)? else {
            return Ok(());
        };
        let mut abstracts: HashMap<String, usize> = HashMap::new();
        for list in root.children_named("w:abstractNum") {
            let Some(id) = list.attr("w:abstractNumId") else {
                continue;
            };
            // The levels from the first, up to the first that is missing.
            let out: Vec<Level> = levels(list, &self.theme)
                .into_iter()
                .enumerate()
                .take_while(|(n, (i, _))| usize::from(*i) == *n)
                .map(|(_, (_, l))| l)
                .collect();
            abstracts.insert(id.to_owned(), self.doc.abstract_nums.len());
            self.doc.abstract_nums.push(AbstractNum {
                name: list.val("w:name").map(str::to_owned),
                levels: out,
            });
        }
        // Lists by their own identifiers, which paragraphs name: Desk
        // keeps them by their place, from 1, as it writes them.
        let mut ids: HashMap<u32, u32> = HashMap::new();
        for num in root.children_named("w:num") {
            let Some(id) = number::<u32>(num.attr("w:numId")) else {
                continue;
            };
            let Some(&abstract_num) = num.val("w:abstractNumId").and_then(|a| abstracts.get(a))
            else {
                continue;
            };
            let mut restarts = Vec::new();
            let mut changed = Vec::new();
            for over in num.children_named("w:lvlOverride") {
                let Some(index) = number::<u8>(over.attr("w:ilvl")).filter(|i| *i < 9) else {
                    continue;
                };
                if let Some(start) = number(over.val("w:startOverride")) {
                    restarts.push((index, start));
                }
                if let Some(l) = over.child("w:lvl") {
                    changed.push((index, level(l, &self.theme)));
                }
            }
            self.doc.nums.push(Num {
                abstract_num,
                restarts,
                levels: changed,
            });
            ids.insert(id, self.doc.nums.len() as u32);
        }
        self.num_ids = ids;
        Ok(())
    }
}

impl Reader<'_> {
    /// The properties of a paragraph, with its list as Desk numbers them.
    fn para_props(&self, e: &Element) -> ParaProps {
        let mut props = para_props(e);
        props.numbering = props.numbering.and_then(|(num, level)| {
            if num == 0 {
                // Out of the list that its style puts it in.
                Some((0, level))
            } else {
                self.num_ids.get(&num).map(|n| (*n, level))
            }
        });
        props
    }

    /// The colors of the theme, or those of Office without one.
    fn read_theme(&mut self, rels: &[Rel]) -> Result<(), OoxmlError> {
        // A theme that does not read is that of Office: it gives only
        // the colors of shapes.
        let root = match Self::part_of(rels, "theme") {
            Some(name) => self.package.xml(&name).ok().flatten(),
            None => None,
        };
        self.theme = Theme::of(root.as_ref());
        Ok(())
    }

    fn read_settings(&mut self, rels: &[Rel]) -> Result<(), OoxmlError> {
        let Some(name) = Self::part_of(rels, "settings") else {
            return Ok(());
        };
        let Some(root) = self.package.xml(&name)? else {
            return Ok(());
        };
        let s = &mut self.doc.settings;
        if let Some(tab) = twips(root.val("w:defaultTabStop")).filter(|t| *t > 0) {
            s.default_tab_stop = tab as u32;
        }
        s.even_and_odd_headers = on(&root, "w:evenAndOddHeaders").unwrap_or(false);
        s.mirror_margins = on(&root, "w:mirrorMargins").unwrap_or(false);
        s.track_revisions = on(&root, "w:trackRevisions").unwrap_or(false);
        s.auto_hyphenation = on(&root, "w:autoHyphenation").unwrap_or(false);
        let note = |e: Option<&Element>, props: &mut NoteProps| {
            let Some(e) = e else { return };
            if let Some(format) = e.val("w:numFmt") {
                props.format = num_format(Some(format));
            }
            props.restart = match e.val("w:numRestart") {
                Some("eachSect") => NoteRestart::EachSection,
                Some("eachPage") => NoteRestart::EachPage,
                _ => NoteRestart::Continuous,
            };
        };
        note(root.child("w:footnotePr"), &mut s.footnotes);
        note(root.child("w:endnotePr"), &mut s.endnotes);
        s.endnotes_per_section =
            root.child("w:endnotePr").and_then(|e| e.val("w:pos")) == Some("sectEnd");
        Ok(())
    }

    fn read_notes(&mut self, rels: &[Rel]) -> Result<(), OoxmlError> {
        for (kind, element, endnotes) in [
            ("footnotes", "w:footnote", false),
            ("endnotes", "w:endnote", true),
        ] {
            let Some(name) = Self::part_of(rels, kind) else {
                continue;
            };
            let Some(root) = self.package.xml(&name)? else {
                continue;
            };
            let saved = std::mem::replace(&mut self.rels, by_id(self.package.rels(&name)));
            self.note = true;
            for note in root.children_named(element) {
                if note.attr("w:type").is_some_and(|t| t != "normal") {
                    continue;
                }
                let Some(id) = number(note.attr("w:id")) else {
                    continue;
                };
                let content = self.blocks(note);
                let note = Note { id, content };
                if endnotes {
                    self.doc.endnotes.push(note);
                } else {
                    self.doc.footnotes.push(note);
                }
            }
            self.note = false;
            self.rels = saved;
        }
        Ok(())
    }

    fn read_comments(&mut self, rels: &[Rel]) -> Result<(), OoxmlError> {
        let Some(name) = Self::part_of(rels, "comments") else {
            return Ok(());
        };
        let Some(root) = self.package.xml(&name)? else {
            return Ok(());
        };
        let saved = std::mem::replace(&mut self.rels, by_id(self.package.rels(&name)));
        for comment in root.children_named("w:comment") {
            let Some(id) = number(comment.attr("w:id")) else {
                continue;
            };
            let content: Vec<Paragraph> = self
                .blocks(comment)
                .into_iter()
                .filter_map(|b| match b {
                    Block::Paragraph(p) => Some(p),
                    Block::Table(_) => None,
                })
                .collect();
            if let Some(last) = comment
                .children_named("w:p")
                .last()
                .and_then(|p| p.attr("w14:paraId"))
            {
                self.para_ids.insert(last.to_owned(), id);
            }
            self.doc.comments.push(Comment {
                id,
                author: comment.attr("w:author").unwrap_or_default().to_owned(),
                initials: comment.attr("w:initials").unwrap_or_default().to_owned(),
                date: comment.attr("w:date").map(str::to_owned),
                content,
                parent: None,
            });
        }
        self.rels = saved;
        // The replies, which commentsExtended.xml links to the comment
        // they answer by the last paragraph of each.
        if let Some(name) = Self::part_of(rels, "commentsExtended")
            && let Some(root) = self.package.xml(&name)?
        {
            let comments = self.doc.comments.iter().enumerate().rev();
            let places: HashMap<u32, usize> = comments.map(|(at, c)| (c.id, at)).collect();
            for ex in root.children_named("w15:commentEx") {
                let (Some(para), Some(parent)) =
                    (ex.attr("w15:paraId"), ex.attr("w15:paraIdParent"))
                else {
                    continue;
                };
                let (Some(&id), Some(&parent)) =
                    (self.para_ids.get(para), self.para_ids.get(parent))
                else {
                    continue;
                };
                if id != parent
                    && let Some(c) = places
                        .get(&id)
                        .and_then(|&at| self.doc.comments.get_mut(at))
                {
                    c.parent = Some(parent);
                }
            }
        }
        Ok(())
    }

    fn read_core(&mut self) {
        let rels = self.package.rels("");
        let Some(name) = Self::part_of(&rels, "core-properties") else {
            return;
        };
        let Ok(Some(root)) = self.package.xml(&name) else {
            return;
        };
        let text = |name: &str| root.child(name).map(|e| e.text().trim().to_owned());
        let p = &mut self.doc.properties;
        p.title = text("dc:title").unwrap_or_default();
        p.creator = text("dc:creator").unwrap_or_default();
        p.description = text("dc:description").unwrap_or_default();
        p.keywords = text("cp:keywords")
            .map(|k| {
                k.split([',', ';'])
                    .map(str::trim)
                    .filter(|k| !k.is_empty())
                    .map(str::to_owned)
                    .collect()
            })
            .unwrap_or_default();
    }

    fn section(&mut self, e: &Element) -> Section {
        let mut s = Section::default();
        if let Some(size) = e.child("w:pgSz") {
            let w = twips(size.attr("w:w")).unwrap_or(12_240).max(1) as u32;
            let h = twips(size.attr("w:h")).unwrap_or(15_840).max(1) as u32;
            s.page = (w, h);
            s.landscape = size.attr("w:orient") == Some("landscape");
        }
        if let Some(m) = e.child("w:pgMar") {
            let signed = |name: &str, d: i32| twips(m.attr(name)).unwrap_or(d);
            let unsigned = |name: &str, d: i32| twips(m.attr(name)).unwrap_or(d).max(0) as u32;
            let gutter = twips(m.attr("w:gutter")).unwrap_or(0).max(0) as u32;
            s.margins = (
                signed("w:top", 1440),
                unsigned("w:right", 1440),
                signed("w:bottom", 1440),
                unsigned("w:left", 1440).saturating_add(gutter),
            );
            s.header_footer = (unsigned("w:header", 720), unsigned("w:footer", 720));
        }
        if let Some(cols) = e.child("w:cols") {
            s.columns = (
                number::<u32>(cols.attr("w:num")).unwrap_or(1).clamp(1, 45),
                twips(cols.attr("w:space")).unwrap_or(720).max(0) as u32,
            );
        }
        s.start = match e.val("w:type") {
            Some("continuous") => SectionStart::Continuous,
            Some("evenPage") => SectionStart::EvenPage,
            Some("oddPage") => SectionStart::OddPage,
            _ => SectionStart::NextPage,
        };
        s.title_page = on(e, "w:titlePg").unwrap_or(false);
        // Lines from top to bottom, as transitional and strict name them
        // (W071).
        s.vertical = matches!(
            e.val("w:textDirection"),
            Some("tbRl" | "tbRlV" | "rl" | "rlV")
        );
        s.bidi = on(e, "w:bidi").unwrap_or(false);
        if let Some(n) = e.child("w:pgNumType") {
            s.first_number = number(n.attr("w:start"));
            s.number_format = num_format(n.attr("w:fmt"));
        }
        for (name, footer) in [("w:headerReference", false), ("w:footerReference", true)] {
            for reference in e.children_named(name) {
                let kind = match reference.attr("w:type") {
                    Some("first") => HeaderKind::First,
                    Some("even") => HeaderKind::Even,
                    _ => HeaderKind::Default,
                };
                let Some(target) = reference
                    .attr("r:id")
                    .and_then(|id| self.rel(id))
                    .filter(|r| !r.external)
                    .map(|r| r.target.clone())
                else {
                    continue;
                };
                let Some(index) = self.margin_part(&target, footer) else {
                    continue;
                };
                if footer {
                    s.footers.push((kind, index));
                } else {
                    s.headers.push((kind, index));
                }
            }
        }
        s
    }

    /// A header or footer, read once however many sections name it.
    fn margin_part(&mut self, target: &str, footer: bool) -> Option<usize> {
        let seen = if footer { &self.footers } else { &self.headers };
        if let Some(index) = seen.get(target) {
            return Some(*index);
        }
        let root = self.package.xml(target).ok().flatten()?;
        // The part is taken as read before its content is: a section inside
        // it may name the part itself, or a part that names it back, and
        // following that would read without end.
        let list = if footer {
            &mut self.doc.footers
        } else {
            &mut self.doc.headers
        };
        list.push(Vec::new());
        let index = list.len() - 1;
        if footer {
            self.footers.insert(target.to_owned(), index);
        } else {
            self.headers.insert(target.to_owned(), index);
        }
        let saved = std::mem::replace(&mut self.rels, by_id(self.package.rels(target)));
        let content = self.blocks(&root);
        self.rels = saved;
        let list = if footer {
            &mut self.doc.footers
        } else {
            &mut self.doc.headers
        };
        if let Some(slot) = list.get_mut(index) {
            *slot = content;
        }
        Some(index)
    }

    /// The paragraphs and tables of a body, a cell, a note or a header.
    fn blocks(&mut self, e: &Element) -> Vec<Block> {
        let mut out = Vec::new();
        self.blocks_into(e, &mut out);
        out
    }

    fn blocks_into(&mut self, e: &Element, out: &mut Vec<Block>) {
        for child in e.elements() {
            match child.name.as_str() {
                "w:p" => {
                    let mut extra = Vec::new();
                    let p = self.paragraph(child, &mut extra);
                    out.push(Block::Paragraph(p));
                    out.extend(extra);
                }
                "w:tbl" => out.push(Block::Table(self.table(child))),
                // Content controls and custom XML hold blocks.
                "w:sdt" => {
                    if let Some(content) = child.child("w:sdtContent") {
                        self.blocks_into(content, out);
                    }
                }
                "w:customXml" | "w:ins" | "w:moveTo" => self.blocks_into(child, out),
                "mc:AlternateContent" => {
                    if let Some(chosen) = alternate(child) {
                        self.blocks_into(chosen, out);
                    }
                }
                _ => {}
            }
        }
    }

    fn paragraph(&mut self, e: &Element, extra: &mut Vec<Block>) -> Paragraph {
        let mut p = Paragraph::default();
        if let Some(props) = e.child("w:pPr") {
            p.props = self.para_props(props);
            if let Some(mark) = props.child("w:rPr") {
                p.mark = run_props(mark, &self.theme);
                p.mark_change = mark
                    .child("w:ins")
                    .map(|c| (revision(c), true))
                    .or_else(|| mark.child("w:del").map(|c| (revision(c), false)));
            }
            if let Some(sect) = props.child("w:sectPr") {
                p.section = Some(self.section(sect));
            }
        }
        let pieces = self.pieces(e, false, extra);
        p.content = fold(pieces);
        p
    }

    /// The content of a paragraph, of a link or of a tracked change, with
    /// the runs of its fields as they come.
    fn pieces(&mut self, e: &Element, deleted: bool, extra: &mut Vec<Block>) -> Vec<Piece> {
        let mut out = Vec::new();
        for child in e.elements() {
            match child.name.as_str() {
                "w:r" => self.run(child, deleted, &mut out, extra),
                "w:hyperlink" => {
                    let target = child
                        .attr("r:id")
                        .and_then(|id| self.rel(id))
                        .map(|r| r.target.clone())
                        .map(LinkTarget::External)
                        .or_else(|| {
                            child
                                .attr("w:anchor")
                                .map(|a| LinkTarget::Bookmark(a.to_owned()))
                        });
                    let content = fold(self.pieces(child, deleted, extra));
                    match target {
                        Some(target) => {
                            out.push(Piece::Inline(Inline::Hyperlink { target, content }))
                        }
                        None => out.extend(content.into_iter().map(Piece::Inline)),
                    }
                }
                "w:ins" | "w:moveTo" => {
                    let content = fold(self.pieces(child, deleted, extra));
                    out.push(Piece::Inline(Inline::Inserted {
                        change: revision(child),
                        content,
                    }));
                }
                "w:del" | "w:moveFrom" => {
                    let content = fold(self.pieces(child, true, extra));
                    out.push(Piece::Inline(Inline::Deleted {
                        change: revision(child),
                        content,
                    }));
                }
                "w:bookmarkStart" => {
                    if let (Some(id), Some(name)) =
                        (number(child.attr("w:id")), child.attr("w:name"))
                    {
                        out.push(Piece::Inline(Inline::BookmarkStart {
                            id,
                            name: name.to_owned(),
                        }));
                    }
                }
                "w:bookmarkEnd" => {
                    if let Some(id) = number(child.attr("w:id")) {
                        out.push(Piece::Inline(Inline::BookmarkEnd { id }));
                    }
                }
                "w:commentRangeStart" => {
                    if let Some(id) = number(child.attr("w:id")) {
                        out.push(Piece::Inline(Inline::CommentStart(id)));
                    }
                }
                "w:commentRangeEnd" => {
                    if let Some(id) = number(child.attr("w:id")) {
                        out.push(Piece::Inline(Inline::CommentEnd(id)));
                    }
                }
                "w:fldSimple" => {
                    out.push(Piece::Begin);
                    out.push(Piece::Instruction(
                        child.attr("w:instr").unwrap_or_default().to_owned(),
                    ));
                    out.push(Piece::Separate);
                    out.extend(self.pieces(child, deleted, extra));
                    out.push(Piece::End);
                }
                "w:smartTag" | "w:customXml" | "w:dir" | "w:bdo" => {
                    out.extend(self.pieces(child, deleted, extra));
                }
                "w:sdt" => {
                    if let Some(content) = child.child("w:sdtContent") {
                        out.extend(self.pieces(content, deleted, extra));
                    }
                }
                "mc:AlternateContent" => {
                    if let Some(chosen) = alternate(child) {
                        out.extend(self.pieces(chosen, deleted, extra));
                    }
                }
                _ => {}
            }
        }
        out
    }

    fn run(&mut self, e: &Element, deleted: bool, out: &mut Vec<Piece>, extra: &mut Vec<Block>) {
        let props = (e.child("w:rPr"))
            .map(|props| run_props(props, &self.theme))
            .unwrap_or_default();
        let former = e
            .child("w:rPr")
            .and_then(|p| p.child("w:rPrChange"))
            .map(|c| {
                (
                    revision(c),
                    (c.child("w:rPr"))
                        .map(|props| run_props(props, &self.theme))
                        .unwrap_or_default(),
                )
            });
        let mut content: Vec<RunContent> = Vec::new();
        let flush = |content: &mut Vec<RunContent>, out: &mut Vec<Piece>| {
            if !content.is_empty() {
                out.push(Piece::Inline(Inline::Run(Run {
                    props: props.clone(),
                    content: std::mem::take(content),
                    former: former.clone(),
                    ruby: None,
                })));
            }
        };
        let text = |content: &mut Vec<RunContent>, t: &str| match content.last_mut() {
            Some(RunContent::Text(last)) => last.push_str(t),
            _ => content.push(RunContent::Text(t.to_owned())),
        };
        for child in e.elements() {
            match child.name.as_str() {
                "w:t" | "w:delText" => text(&mut content, &child.text()),
                "w:ruby" => {
                    // The runs of its base, with its reading.
                    flush(&mut content, out);
                    let reading: String = child
                        .child("w:rt")
                        .map(|rt| {
                            rt.children_named("w:r")
                                .flat_map(|r| r.children_named("w:t"))
                                .map(Element::text)
                                .collect()
                        })
                        .unwrap_or_default();
                    let Some(base) = child.child("w:rubyBase") else {
                        continue;
                    };
                    for r in base.children_named("w:r") {
                        let mut pieces = Vec::new();
                        self.run(r, deleted, &mut pieces, extra);
                        for mut piece in pieces {
                            if let Piece::Inline(Inline::Run(run)) = &mut piece
                                && !reading.is_empty()
                            {
                                run.ruby = Some(reading.clone());
                            }
                            out.push(piece);
                        }
                    }
                }
                "w:tab" | "w:ptab" => content.push(RunContent::Tab),
                "w:br" => content.push(RunContent::Break(match child.attr("w:type") {
                    Some("page") => BreakKind::Page,
                    Some("column") => BreakKind::Column,
                    _ => BreakKind::Line,
                })),
                "w:cr" => content.push(RunContent::Break(BreakKind::Line)),
                "w:noBreakHyphen" => text(&mut content, "\u{2011}"),
                "w:softHyphen" => text(&mut content, "\u{ad}"),
                "w:sym" => {
                    if let Some(c) = child
                        .attr("w:char")
                        .and_then(|c| u32::from_str_radix(c, 16).ok())
                        // Symbol fonts put their characters at F000.
                        .map(|c| {
                            if (0xF020..=0xF0FF).contains(&c) {
                                c - 0xF000
                            } else {
                                c
                            }
                        })
                        .and_then(char::from_u32)
                    {
                        text(&mut content, c.encode_utf8(&mut [0; 4]));
                    }
                }
                "w:footnoteReference" => {
                    if let Some(id) = number(child.attr("w:id")) {
                        content.push(RunContent::FootnoteReference(id));
                    }
                }
                "w:endnoteReference" => {
                    if let Some(id) = number(child.attr("w:id")) {
                        content.push(RunContent::EndnoteReference(id));
                    }
                }
                "w:footnoteRef" | "w:endnoteRef" => {
                    if self.note {
                        content.push(RunContent::NoteNumber);
                    }
                }
                "w:commentReference" => {
                    if let Some(id) = number(child.attr("w:id")) {
                        content.push(RunContent::CommentReference(id));
                    }
                }
                "w:drawing" => {
                    if let Some(d) = self.drawing(child, extra) {
                        content.push(RunContent::Drawing(d));
                    }
                }
                "mc:AlternateContent" => {
                    if let Some(drawing) = alternate(child).and_then(|c| c.child("w:drawing"))
                        && let Some(d) = self.drawing(drawing, extra)
                    {
                        content.push(RunContent::Drawing(d));
                    }
                }
                "w:fldChar" => {
                    flush(&mut content, out);
                    match child.attr("w:fldCharType") {
                        Some("begin") => out.push(Piece::Begin),
                        Some("separate") => out.push(Piece::Separate),
                        Some("end") => out.push(Piece::End),
                        _ => {}
                    }
                }
                "w:instrText" | "w:delInstrText" => {
                    flush(&mut content, out);
                    out.push(Piece::Instruction(child.text()));
                }
                _ => {}
            }
        }
        let _ = deleted;
        flush(&mut content, out);
    }

    /// A picture, a shape or a text box in the line or anchored, from
    /// `w:drawing`. The text of a shape in the text of another goes after
    /// the paragraph.
    fn drawing(&mut self, e: &Element, extra: &mut Vec<Block>) -> Option<Drawing> {
        let (inline, anchor) = (e.child("wp:inline"), e.child("wp:anchor"));
        let frame = inline.or(anchor)?;
        let graphic = frame
            .child("a:graphic")
            .and_then(|g| g.child("a:graphicData"));
        let content = if let Some(shape) = graphic.and_then(|g| g.child("wps:wsp")) {
            if self.in_shape {
                if let Some(text) = shape
                    .child("wps:txbx")
                    .and_then(|t| t.child("w:txbxContent"))
                {
                    let blocks = self.blocks(text);
                    extra.extend(blocks);
                }
                return None;
            }
            self.in_shape = true;
            let shape = self.shape(shape);
            self.in_shape = false;
            DrawingContent::Shape(Box::new(shape))
        } else if let Some(chart) = graphic.and_then(|g| g.child("c:chart")) {
            let part = chart.attr("r:id").and_then(|id| self.rel(id));
            let target = part.filter(|r| !r.external)?.target.clone();
            DrawingContent::Chart(self.chart(&target)?)
        } else {
            let picture = graphic.and_then(|g| g.child("pic:pic"));
            let blip = picture
                .and_then(|p| p.child("pic:blipFill"))
                .and_then(|b| b.child("a:blip"))?;
            let target = blip
                .attr("r:embed")
                .and_then(|id| self.rel(id))
                .filter(|r| !r.external)?
                .target
                .clone();
            let name = picture
                .and_then(|p| p.child("pic:nvPicPr"))
                .and_then(|p| p.child("pic:cNvPr"))
                .and_then(|p| p.attr("name"));
            DrawingContent::Picture {
                media: self.media(&target)?,
                name: name.map(str::to_owned),
            }
        };
        let extent = frame.child("wp:extent");
        let emu = |name: &str| {
            number::<i64>(extent.and_then(|x| x.attr(name)))
                .unwrap_or(0)
                .clamp(0, 1 << 40)
        };
        let doc_pr = frame.child("wp:docPr");
        let placement = match anchor {
            None => Placement::Inline,
            Some(a) => {
                let emu_of = |twips: i64| twips * 635;
                let PageBox {
                    size: (width, height),
                    margins: (top, right, bottom, left),
                } = self.page;
                // Where each origin starts on the page and how long it is,
                // in EMU: the page, a margin, or the text between them.
                let span = |from: Option<&str>, horizontal: bool| -> Option<(i64, i64)> {
                    let (before, after, whole) = if horizontal {
                        (left, right, width)
                    } else {
                        (top, bottom, height)
                    };
                    let (start, length) = match from {
                        Some("page") => (0, whole),
                        Some("margin" | "column") => (before, whole - before - after),
                        Some("leftMargin" | "insideMargin" | "topMargin") => (0, before),
                        Some("rightMargin" | "outsideMargin" | "bottomMargin") => {
                            (whole - after, after)
                        }
                        _ => return None,
                    };
                    Some((emu_of(start), emu_of(length)))
                };
                let offset = |name: &str, horizontal: bool| -> (bool, i64) {
                    let p = a.child(name);
                    let from = p.and_then(|p| p.attr("relativeFrom"));
                    let size = emu(if horizontal { "cx" } else { "cy" });
                    let at = number::<i64>(
                        p.and_then(|p| p.child("wp:posOffset"))
                            .map(|o| o.text())
                            .as_deref(),
                    )
                    .unwrap_or(0)
                    .clamp(-(1 << 40), 1 << 40);
                    let align = p.and_then(|p| p.child("wp:align")).map(|e| e.text());
                    match span(from, horizontal) {
                        // From the page or its margins: as from the page.
                        Some((start, length)) => {
                            let at = match align.as_deref() {
                                Some("left" | "top" | "inside") => start,
                                Some("center") => start + (length - size) / 2,
                                Some("right" | "bottom" | "outside") => start + length - size,
                                _ => start + at,
                            };
                            (true, at)
                        }
                        // From the paragraph, the line or the character.
                        None => (false, at),
                    }
                };
                let (_, x) = offset("wp:positionH", true);
                let (page, y) = offset("wp:positionV", false);
                let line = a
                    .child("wp:positionV")
                    .is_some_and(|p| p.attr("relativeFrom") == Some("line"));
                let wrap = if a.child("wp:wrapNone").is_some() {
                    WrapKind::None
                } else if a.child("wp:wrapTopAndBottom").is_some() {
                    WrapKind::TopAndBottom
                } else {
                    let w = a
                        .child("wp:wrapSquare")
                        .or(a.child("wp:wrapTight"))
                        .or(a.child("wp:wrapThrough"));
                    match w.and_then(|w| w.attr("wrapText")) {
                        Some("left") => WrapKind::Left,
                        Some("right") => WrapKind::Right,
                        Some("largest") => WrapKind::Largest,
                        _ if w.is_some() => WrapKind::Square,
                        _ => WrapKind::None,
                    }
                };
                Placement::Anchored {
                    from: if page {
                        AnchorFrom::Page
                    } else if line {
                        AnchorFrom::Line
                    } else {
                        AnchorFrom::Paragraph
                    },
                    offset: (x, y),
                    wrap,
                    behind: matches!(a.attr("behindDoc"), Some("1" | "true")),
                    order: number(a.attr("relativeHeight")).unwrap_or(0),
                    distance: number::<i64>(a.attr("distT"))
                        .unwrap_or(0)
                        .clamp(0, 1 << 40),
                }
            }
        };
        Some(Drawing {
            content,
            size: (emu("cx"), emu("cy")),
            name: doc_pr
                .and_then(|d| d.attr("name"))
                .unwrap_or_default()
                .to_owned(),
            description: doc_pr
                .and_then(|d| d.attr("descr"))
                .unwrap_or_default()
                .to_owned(),
            placement,
        })
    }

    /// A shape or a text box of Word, `wps:wsp`: its geometry, fill,
    /// outline and text. A fill or an outline that the shape does not
    /// give is that of its style, as Word draws it.
    fn shape(&mut self, e: &Element) -> Shape {
        let props = e.child("wps:spPr");
        let style = e.child("wps:style");
        let xfrm = props.and_then(|p| p.child("a:xfrm"));
        let on = |name: &str| matches!(xfrm.and_then(|x| x.attr(name)), Some("1" | "true"));
        // The fill and outline of the style: their color, and for the
        // outline the width of its place in the theme.
        let from_style = |name: &str| {
            style
                .and_then(|s| s.child(name))
                .filter(|r| r.attr("idx").is_some_and(|i| i != "0"))
        };
        // A fill the shape gives, or that of its style: a solid color,
        // the first color of a gradient, as Desk fills shapes of Word
        // with one, and none for a picture or a pattern, which Desk does
        // not read in shapes.
        let theme = &self.theme;
        let fill = props
            .and_then(|p| theme.fill_in(p))
            .unwrap_or_else(|| from_style("a:fillRef").and_then(|r| theme.color_in(r)));
        let ln = props.and_then(|p| p.child("a:ln"));
        let width = number::<i64>(ln.and_then(|l| l.attr("w")));
        let line = ln
            .and_then(|line| theme.fill_in(line))
            .unwrap_or_else(|| from_style("a:lnRef").and_then(|r| theme.color_in(r)))
            .map(|color| {
                let index = from_style("a:lnRef").and_then(|r| number::<usize>(r.attr("idx")));
                let width = width.unwrap_or_else(|| theme.line_width(index.unwrap_or(1)));
                (color, width.clamp(0, 1 << 30))
            });
        let preset = props.and_then(|p| p.child("a:prstGeom"));
        let body = e.child("wps:bodyPr");
        let inset = |name: &str, default: i64| {
            number::<i64>(body.and_then(|b| b.attr(name)))
                .unwrap_or(default)
                .clamp(0, 1 << 30)
        };
        let text = e
            .child("wps:txbx")
            .and_then(|t| t.child("w:txbxContent"))
            .map(|t| self.blocks(t))
            .unwrap_or_default();
        Shape {
            geometry: match preset {
                Some(g) => g.attr("prst").unwrap_or("rect").to_owned(),
                None if props.and_then(|p| p.child("a:custGeom")).is_some() => String::new(),
                None => "rect".to_owned(),
            },
            adjust: preset
                .and_then(|g| g.child("a:avLst"))
                .into_iter()
                .flat_map(|l| l.children_named("a:gd"))
                .filter_map(|gd| {
                    let name = gd.attr("name")?;
                    let value = gd.attr("fmla")?.trim().strip_prefix("val ")?;
                    let value = value.trim().parse::<i64>().ok()?.clamp(-(1 << 30), 1 << 30);
                    Some((name.to_owned(), value))
                })
                .take(8)
                .collect(),
            text_box: matches!(
                e.child("wps:cNvSpPr").and_then(|c| c.attr("txBox")),
                Some("1" | "true")
            ),
            fill,
            line,
            rotation: number::<i64>(xfrm.and_then(|x| x.attr("rot")))
                .unwrap_or(0)
                .rem_euclid(21_600_000),
            flip_horizontal: on("flipH"),
            flip_vertical: on("flipV"),
            insets: (
                inset("lIns", DEFAULT_INSETS.0),
                inset("tIns", DEFAULT_INSETS.1),
                inset("rIns", DEFAULT_INSETS.2),
                inset("bIns", DEFAULT_INSETS.3),
            ),
            anchor: match body.and_then(|b| b.attr("anchor")) {
                Some("ctr") => TextAnchor::Middle,
                Some("b") => TextAnchor::Bottom,
                _ => TextAnchor::Top,
            },
            // Those with the letters of Chinese on their side too.
            vertical: matches!(body.and_then(|b| b.attr("vert")), Some("eaVert" | "vert")),
            text,
        }
    }

    /// A chart of the package, read once.
    fn chart(&mut self, target: &str) -> Option<usize> {
        if let Some(index) = self.charts.get(target) {
            return *index;
        }
        let chart = self.read_chart(target);
        let index = chart.map(|chart| {
            self.doc.charts.push(chart);
            self.doc.charts.len() - 1
        });
        self.charts.insert(target.to_owned(), index);
        index
    }

    fn read_chart(&mut self, target: &str) -> Option<Chart> {
        if self.charts.len() >= MAX_CHARTS || self.package.media_bytes > MAX_MEDIA_BYTES {
            return None;
        }
        let bytes = self.package.bytes(target).ok().flatten()?;
        self.package.media_bytes += bytes.len();
        // The names and the titles are kept too, so the text of a chart takes room.
        let mut left = self.chart_values.checked_sub(bytes.len() / 16)?;
        let root = parse(&decode(&bytes)?).ok()?;
        let rels = by_id(self.package.rels(target));
        let theme = std::mem::take(&mut self.theme);
        let around = chart::Around {
            theme: &theme,
            media: &mut |id| {
                let picture = rels.get(id).filter(|r| !r.external)?;
                self.media(&picture.target)
            },
            left: &mut left,
        };
        let chart = chart::read(&root, around);
        (self.theme, self.chart_values) = (theme, left);
        chart
    }

    /// A picture of the package, read once.
    fn media(&mut self, target: &str) -> Option<usize> {
        if let Some(index) = self.media.get(target) {
            return Some(*index);
        }
        if self.doc.media.len() >= MAX_MEDIA || self.package.media_bytes > MAX_MEDIA_BYTES {
            return None;
        }
        let data = self.package.bytes(target).ok().flatten()?;
        self.package.media_bytes += data.len();
        if self.package.media_bytes > MAX_MEDIA_BYTES {
            return None;
        }
        let extension = target
            .rsplit('.')
            .next()
            .unwrap_or_default()
            .to_ascii_lowercase();
        let (extension, content_type) = match extension.as_str() {
            "png" => ("png", "image/png"),
            "jpg" | "jpeg" => ("jpeg", "image/jpeg"),
            "gif" => ("gif", "image/gif"),
            "bmp" => ("bmp", "image/bmp"),
            "tif" | "tiff" => ("tiff", "image/tiff"),
            "svg" => ("svg", "image/svg+xml"),
            "emf" => ("emf", "image/x-emf"),
            "wmf" => ("wmf", "image/x-wmf"),
            "webp" => ("webp", "image/webp"),
            _ => ("bin", "application/octet-stream"),
        };
        self.doc.media.push(Media {
            extension,
            content_type,
            data: data.into(),
        });
        let index = self.doc.media.len() - 1;
        self.media.insert(target.to_owned(), index);
        Some(index)
    }

    fn table(&mut self, e: &Element) -> Table {
        let props = e.child("w:tblPr");
        let grid = e
            .child("w:tblGrid")
            .map(|g| {
                g.children_named("w:gridCol")
                    .map(|c| twips(c.attr("w:w")).unwrap_or(0).max(0) as u32)
                    .collect()
            })
            .unwrap_or_default();
        let mut rows = Vec::new();
        for row in table_rows(e) {
            let trp = row.child("w:trPr");
            let mut cells = Vec::new();
            for cell in table_cells(row) {
                let tcp = cell.child("w:tcPr");
                let merge = tcp.and_then(|p| p.child("w:vMerge"));
                cells.push(Cell {
                    width: tcp
                        .and_then(|p| p.child("w:tcW"))
                        .filter(|w| w.attr("w:type").is_none_or(|t| t == "dxa"))
                        .and_then(|w| twips(w.attr("w:w")))
                        .unwrap_or(0)
                        .max(0) as u32,
                    span: tcp
                        .and_then(|p| number::<u32>(p.val("w:gridSpan")))
                        .unwrap_or(1)
                        .clamp(1, 64),
                    vertical_merge: merge.map(|m| m.attr("w:val") == Some("restart")),
                    shading: rgb(tcp
                        .and_then(|p| p.child("w:shd"))
                        .and_then(|s| s.attr("w:fill"))),
                    borders: borders(tcp.and_then(|p| p.child("w:tcBorders"))).unwrap_or_default(),
                    vertical_align: tcp.and_then(|p| p.val("w:vAlign")).map(|v| match v {
                        "center" => CellAlign::Center,
                        "bottom" => CellAlign::Bottom,
                        _ => CellAlign::Top,
                    }),
                    margin: tcp.and_then(|p| p.child("w:tcMar")).and_then(cell_margin),
                    content: self.blocks(cell),
                });
            }
            rows.push(Row {
                height: trp
                    .and_then(|p| p.child("w:trHeight"))
                    .and_then(|h| twips(h.attr("w:val")))
                    .map(|h| h.max(0) as u32),
                exact: trp
                    .and_then(|p| p.child("w:trHeight"))
                    .is_some_and(|h| h.attr("w:hRule") == Some("exact")),
                header: trp.and_then(|p| on(p, "w:tblHeader")).unwrap_or(false),
                cells,
            });
        }
        Table {
            grid,
            rows,
            indent: props
                .and_then(|p| p.child("w:tblInd"))
                .and_then(|i| twips(i.attr("w:w")))
                .unwrap_or(0),
            alignment: props.and_then(|p| p.val("w:jc")).and_then(|v| match v {
                "center" => Some(Justification::Center),
                "right" | "end" => Some(Justification::Right),
                "left" | "start" => Some(Justification::Left),
                _ => None,
            }),
            bidi_visual: props.and_then(|p| on(p, "w:bidiVisual")).unwrap_or(false),
        }
    }
}

/// The rows of a table, in content controls and custom XML too.
fn table_rows(e: &Element) -> Vec<&Element> {
    let mut out = Vec::new();
    for child in e.elements() {
        match child.name.as_str() {
            "w:tr" => out.push(child),
            "w:sdt" => {
                if let Some(c) = child.child("w:sdtContent") {
                    out.extend(table_rows(c));
                }
            }
            "w:customXml" => out.extend(table_rows(child)),
            _ => {}
        }
    }
    out
}

/// The room between the lines of a cell and its text, that of the sides that
/// `w:tcMar` names on average.
fn cell_margin(e: &Element) -> Option<u32> {
    let sides = ["w:top", "w:left", "w:start", "w:bottom", "w:right", "w:end"];
    let sides = sides.iter().filter_map(|side| e.child(side));
    let sides = sides.filter_map(|side| twips(side.attr("w:w")));
    let (sum, count) = sides.fold((0u32, 0u32), |(sum, count), side| {
        (sum.saturating_add(side.max(0) as u32), count + 1)
    });
    sum.checked_div(count)
}

fn table_cells(e: &Element) -> Vec<&Element> {
    let mut out = Vec::new();
    for child in e.elements() {
        match child.name.as_str() {
            "w:tc" => out.push(child),
            "w:sdt" => {
                if let Some(c) = child.child("w:sdtContent") {
                    out.extend(table_cells(c));
                }
            }
            "w:customXml" => out.extend(table_cells(child)),
            _ => {}
        }
    }
    out
}

/// The branch of `mc:AlternateContent` to read: the choice that holds a
/// drawing of WordprocessingML, else the fallback.
fn alternate(e: &Element) -> Option<&Element> {
    e.children_named("mc:Choice")
        .find(|c| contains(c, "w:drawing") || contains(c, "w:p"))
        .or(e.child("mc:Fallback"))
}

fn contains(e: &Element, name: &str) -> bool {
    e.elements().any(|c| c.is(name) || contains(c, name))
}

/// A field put together from its pieces.
struct Open {
    instruction: String,
    result: bool,
    shown: Vec<Inline>,
}

/// The inlines of a paragraph, with each field whose pieces it holds
/// put together.
fn fold(pieces: Vec<Piece>) -> Vec<Inline> {
    let mut out: Vec<Inline> = Vec::new();
    let mut stack: Vec<Open> = Vec::new();
    let push = |stack: &mut Vec<Open>, out: &mut Vec<Inline>, inline: Inline| match stack.last_mut()
    {
        Some(open) if open.result => open.shown.push(inline),
        // Text among the instruction is not shown.
        Some(_) => {}
        None => out.push(inline),
    };
    for piece in pieces {
        match piece {
            Piece::Inline(inline) => push(&mut stack, &mut out, inline),
            Piece::Begin => stack.push(Open {
                instruction: String::new(),
                result: false,
                shown: Vec::new(),
            }),
            Piece::Instruction(text) => {
                if let Some(open) = stack.last_mut()
                    && !open.result
                {
                    open.instruction.push_str(&text);
                }
            }
            Piece::Separate => {
                if let Some(open) = stack.last_mut() {
                    open.result = true;
                }
            }
            Piece::End => {
                let Some(open) = stack.pop() else {
                    continue;
                };
                for inline in field(open) {
                    push(&mut stack, &mut out, inline);
                }
            }
        }
    }
    // A field that goes on into the next paragraph keeps its text.
    for open in stack {
        out.extend(open.shown);
    }
    out
}

/// What a field put together stands for.
fn field(open: Open) -> Vec<Inline> {
    let instruction = open.instruction.trim().to_owned();
    let keyword = instruction
        .split_whitespace()
        .next()
        .unwrap_or_default()
        .to_ascii_uppercase();
    if keyword == "HYPERLINK" {
        let target = hyperlink_target(&instruction);
        return match target {
            Some(target) => vec![Inline::Hyperlink {
                target,
                content: open.shown,
            }],
            None => open.shown,
        };
    }
    if instruction.is_empty() || !open.shown.iter().all(|i| matches!(i, Inline::Run(_))) {
        return open.shown;
    }
    let shown = open
        .shown
        .into_iter()
        .filter_map(|i| match i {
            Inline::Run(r) => Some(r),
            _ => None,
        })
        .collect();
    vec![Inline::Field { instruction, shown }]
}

/// The target of a `HYPERLINK` field: its address, or with `\l` the
/// bookmark it goes to.
fn hyperlink_target(instruction: &str) -> Option<LinkTarget> {
    let args = arguments(instruction);
    let mut address = None;
    let mut bookmark = None;
    let mut iter = args.iter().skip(1);
    while let Some(arg) = iter.next() {
        if arg == "\\l" {
            bookmark = iter.next().cloned();
        } else if arg.starts_with('\\') {
            // `\m` and `\n` stand alone; `\o` and `\t` take a word.
            if matches!(arg.as_str(), "\\o" | "\\t") {
                iter.next();
            }
        } else if address.is_none() {
            address = Some(arg.clone());
        }
    }
    match (address, bookmark) {
        (Some(a), Some(b)) => Some(LinkTarget::External(format!("{a}#{b}"))),
        (Some(a), None) => Some(LinkTarget::External(a)),
        (None, Some(b)) => Some(LinkTarget::Bookmark(b)),
        (None, None) => None,
    }
}

/// The words of a field instruction, those in quotes as one.
pub fn arguments(instruction: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut current = String::new();
    let mut quoted = false;
    let mut any = false;
    let mut chars = instruction.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' => {
                quoted = !quoted;
                any = true;
            }
            // In quotes, Word writes a quote or a backslash with a
            // backslash before it.
            '\\' if quoted && matches!(chars.peek(), Some('"' | '\\')) => {
                current.extend(chars.next());
            }
            c if c.is_whitespace() && !quoted => {
                if any || !current.is_empty() {
                    out.push(std::mem::take(&mut current));
                    any = false;
                }
            }
            c => current.push(c),
        }
    }
    if any || !current.is_empty() {
        out.push(current);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn links_of_fields_keep_their_address() {
        assert_eq!(
            hyperlink_target(r#"HYPERLINK \m "https://example.org" \n"#),
            Some(LinkTarget::External("https://example.org".to_owned()))
        );
        assert_eq!(
            hyperlink_target(r#"HYPERLINK "C:\\Docs\\a.docx" \o "Tip""#),
            Some(LinkTarget::External(r"C:\Docs\a.docx".to_owned()))
        );
        assert_eq!(arguments(r#"X "a \"b\"""#), ["X", r#"a "b""#]);
    }

    #[test]
    fn targets_resolve_inside_the_package() {
        assert_eq!(
            resolve("word", "media/a.png").as_deref(),
            Some("word/media/a.png")
        );
        assert_eq!(
            resolve("word", "../docProps/core.xml").as_deref(),
            Some("docProps/core.xml")
        );
        assert_eq!(
            resolve("word", "/word/x%20y.xml").as_deref(),
            Some("word/x y.xml")
        );
        assert_eq!(resolve("", "../../etc/passwd"), None);
    }

    #[test]
    fn fields_are_put_together() {
        let run = |t: &str| Piece::Inline(Inline::Run(Run::text(RunProps::default(), t)));
        let inlines = fold(vec![
            run("a"),
            Piece::Begin,
            Piece::Instruction(" PAGE ".into()),
            Piece::Separate,
            run("3"),
            Piece::End,
            Piece::Begin,
            Piece::Instruction("HYPERLINK \"https://example.org\"".into()),
            Piece::Separate,
            run("site"),
            Piece::End,
            Piece::Begin,
            Piece::Instruction("TOC \\o".into()),
            Piece::Separate,
            run("left open"),
        ]);
        assert!(matches!(&inlines[1], Inline::Field { instruction, .. } if instruction == "PAGE"));
        assert!(matches!(
            &inlines[2],
            Inline::Hyperlink { target: LinkTarget::External(url), .. } if url == "https://example.org"
        ));
        assert!(
            matches!(&inlines[3], Inline::Run(r) if r.content == vec![RunContent::Text("left open".into())])
        );
        assert_eq!(
            arguments(r#"MERGEFIELD "First Name" \* MERGEFORMAT"#),
            vec!["MERGEFIELD", "First Name", "\\*", "MERGEFORMAT"]
        );
    }
}

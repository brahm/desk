// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Word documents (`.docx`) from the model, through `desk-ooxml` (W172,
//! EXP-06): the text with its styles and formatting, lists, sections with
//! their headers and footers, notes, comments with their replies,
//! tracked insertions, deletions and changes of formatting, bookmarks,
//! links, fields, tables and pictures, and shapes and text boxes as
//! shapes of Word with their text, when Word has the shape and its fill
//! and outline are plain (W172).
//!
//! What Word cannot hold as Desk has it (other shapes and those with
//! gradients, pictures or effects, charts, equations, 3D objects,
//! galleries, drawings and pictures masked or adjusted) goes as a picture
//! of how it looks, which the caller draws: `desk-filters` has no
//! renderer.

use std::borrow::Cow;
use std::collections::{HashMap, HashSet};

use desk_model::{
    Alignment, Anchor, Baseline, BorderStyle, Capitalization, ChangeKind, CharAttrs, CharFormat,
    Direction, Document, Field, FontWeight, LabelFollow, Length, LineColor, LineSpacing, LineStyle,
    ListLabel, ListLevel, MarginField, MarginKind, MarginPages, MarginPlace, NodeId, NoteFormat,
    NoteKind, NoteNumbering, NumberFormat, ObjectKind, ParaAttrs, ParaFormat, Paragraph,
    PictureFormat, Rgba, Run, SectionStart, Start, Style, StyleId, TabAlignment, TabLeader, Wrap,
};
use desk_ooxml as w;

use crate::numbers;
use crate::odt::FilterError;

/// What the caller gives that the model alone does not: pictures of
/// objects as they look, and where the pages start.
pub struct DocxExtras<'a> {
    /// A PNG of an object as it shows, by its identifier, for those that
    /// Word cannot hold as they are; none leaves the object out.
    pub picture: &'a dyn Fn(NodeId) -> Option<Vec<u8>>,
    /// The paragraph of the body at the top of each page, which the
    /// objects fixed on that page are anchored to.
    pub page_starts: &'a [NodeId],
    /// The number of the page each paragraph of the body starts on, as
    /// it is written there, which the page references of a table of
    /// contents show, since Word does not update fields as it opens.
    pub page_numbers: &'a HashMap<NodeId, String>,
}

impl Default for DocxExtras<'_> {
    fn default() -> Self {
        Self {
            picture: &|_| None,
            page_starts: &[],
            page_numbers: &EMPTY_NUMBERS,
        }
    }
}

static EMPTY_NUMBERS: std::sync::LazyLock<HashMap<NodeId, String>> =
    std::sync::LazyLock::new(HashMap::new);

/// Writes a document as a `.docx` file.
pub fn write_docx(document: &Document, extras: &DocxExtras) -> Result<Vec<u8>, FilterError> {
    let word = export(document, extras);
    Ok(w::write_docx(&word)?)
}

/// Points as twips, a twentieth of a point.
fn twips(length: Length) -> i32 {
    (length.to_pt() * 20.0)
        .round()
        .clamp(f64::from(i32::MIN), f64::from(i32::MAX)) as i32
}

fn utwips(length: Length) -> u32 {
    twips(length).max(0) as u32
}

/// Points as EMU, of which a point has 12 700.
fn emu(length: Length) -> i64 {
    (length.to_pt() * 12_700.0).round() as i64
}

fn rgb(color: Rgba) -> w::Rgb {
    w::Rgb(color.r, color.g, color.b)
}

/// The switch of a field that writes its number as `format` does.
fn number_switch(format: NumberFormat) -> &'static str {
    match format {
        NumberFormat::UpperRoman => " \\* ROMAN",
        NumberFormat::LowerRoman => " \\* roman",
        NumberFormat::UpperAlpha => " \\* ALPHABETIC",
        NumberFormat::LowerAlpha => " \\* alphabetic",
        // The pages have no other formats.
        _ => "",
    }
}

/// A pattern of a date of Unicode (LDML), as `EEEE, d MMMM y`, as the
/// picture of a date field of Word, as `dddd, d MMMM yyyy`.
fn date_picture(pattern: &str) -> String {
    let mut out = String::new();
    let mut chars = pattern.chars().peekable();
    while let Some(c) = chars.next() {
        let mut n = 1;
        while chars.peek() == Some(&c) {
            chars.next();
            n += 1;
        }
        let same = |s: &str| s.repeat(n);
        let piece = match c {
            'y' | 'u' => {
                if n == 2 {
                    "yy".to_owned()
                } else {
                    "yyyy".to_owned()
                }
            }
            'M' | 'L' => "M".repeat(n.min(4)),
            'd' => "d".repeat(n.min(2)),
            'E' | 'c' => {
                if n >= 4 {
                    "dddd".to_owned()
                } else {
                    "ddd".to_owned()
                }
            }
            'H' | 'k' => "H".repeat(n.min(2)),
            'h' | 'K' => "h".repeat(n.min(2)),
            'm' => "m".repeat(n.min(2)),
            's' => "s".repeat(n.min(2)),
            'a' => "AM/PM".to_owned(),
            '\'' => {
                // Quoted text stays as it is, in the quotes of Word.
                let mut quoted = String::new();
                for q in chars.by_ref() {
                    if q == '\'' {
                        break;
                    }
                    quoted.push(q);
                }
                format!("'{quoted}'")
            }
            '"' => String::new(),
            c if c.is_ascii_alphabetic() => String::new(),
            c => same(&c.to_string()),
        };
        out.push_str(&piece);
    }
    out
}

/// The identifier of a style in Word, from its name: letters and digits.
fn style_id(name: &str) -> String {
    let id: String = name.chars().filter(|c| c.is_alphanumeric()).collect();
    if id.is_empty() {
        "Style".to_owned()
    } else {
        id
    }
}

/// The name of a style in Word: the names of headings as Word's own, which
/// its outline and table of contents know.
fn style_name(name: &str) -> String {
    let lower = name.to_lowercase();
    if let Some(n) = lower.strip_prefix("heading ")
        && n.len() == 1
        && n.chars().all(|c| ('1'..='9').contains(&c))
    {
        return lower;
    }
    name.to_owned()
}

/// The text properties that `attrs` sets, as Word writes them, with
/// `resolved` for what depends on the size of the text.
fn run_props(attrs: &CharAttrs, resolved: &CharFormat) -> w::RunProps {
    let size = resolved.font_size.to_pt();
    w::RunProps {
        style: None,
        font: attrs.font_family.as_ref().map(|f| f.to_string()),
        size: attrs
            .font_size
            .map(|s| (s.to_pt() * 2.0).round().clamp(2.0, 3276.0) as u32),
        bold: attrs.weight.map(|w| w >= FontWeight::new(600)),
        italic: attrs.italic,
        underline: attrs.underline.map(|u| match u {
            LineStyle::None => w::Underline::None,
            LineStyle::Single => w::Underline::Single,
            LineStyle::Double => w::Underline::Double,
        }),
        underline_color: match attrs.underline_color {
            Some(LineColor::Custom(color)) => Some(rgb(color)),
            _ => None,
        },
        strike: attrs.strikethrough.map(|s| s == LineStyle::Single),
        double_strike: attrs.strikethrough.map(|s| s == LineStyle::Double),
        color: attrs.color.map(rgb),
        shading: attrs.background.map(|b| b.map(rgb)).and_then(|b| b),
        highlight: false,
        vertical: attrs.baseline.map(|b| match b {
            Baseline::Normal => w::VerticalAlign::Baseline,
            Baseline::Superscript => w::VerticalAlign::Superscript,
            Baseline::Subscript => w::VerticalAlign::Subscript,
        }),
        position: attrs
            .baseline_shift
            .map(|s| (s.to_pt() * 2.0).round() as i32),
        caps: attrs.capitalization.map(|c| c == Capitalization::AllCaps),
        small_caps: attrs.capitalization.map(|c| c == Capitalization::SmallCaps),
        spacing: attrs
            .tracking
            .map(|t| (f64::from(t) / 1000.0 * size * 20.0).round() as i32),
        // A filled outline is not that of Word, which is hollow
        // (B-321).
        outline: attrs
            .outline
            .map(|outline| outline.is_some_and(|line| !line.filled)),
        shadow: attrs.shadow.as_ref().map(Option::is_some),
        language: attrs
            .language
            .as_ref()
            .map(|l| l.tag().to_owned())
            .filter(|t| t != "und" && !t.is_empty()),
        // Word has dots over or under, circles and commas (W071).
        emphasis: attrs.emphasis.map(|e| {
            use desk_model::EmphasisMark;
            match (e.mark, e.below) {
                (EmphasisMark::None, _) => "none",
                (_, true) => "underDot",
                (EmphasisMark::Circle, _) => "circle",
                (EmphasisMark::Accent, _) => "comma",
                (EmphasisMark::Dot | EmphasisMark::Disc, _) => "dot",
            }
            .to_owned()
        }),
    }
}

fn border(width: Length, color: Rgba, style: BorderStyle, offset: Length) -> w::Border {
    w::Border {
        style: match style {
            BorderStyle::Dashed | BorderStyle::LongDashed => w::BorderStyle::Dashed,
            BorderStyle::Dotted | BorderStyle::RoundDots => w::BorderStyle::Dotted,
            _ => w::BorderStyle::Single,
        },
        size: (width.to_pt() * 8.0).round().clamp(2.0, 96.0) as u32,
        color: rgb(color),
        space: offset.to_pt().round().clamp(0.0, 31.0) as u32,
    }
}

/// The paragraph properties that `attrs` sets, as Word writes them, with
/// `resolved` for the size of the text.
/// `rtl` is whether the paragraph or the style runs from right to left,
/// with what it inherits (W071).
fn para_props(attrs: &ParaAttrs, size: f64, rtl: bool) -> w::ParaProps {
    let borders = attrs.border.as_ref().map(|b| {
        let line = |on: bool| on.then(|| border(b.width, b.color, b.style, b.offset));
        w::ParaBorders {
            top: line(b.sides.above),
            bottom: line(b.sides.below),
            left: line(b.sides.left),
            right: line(b.sides.right),
        }
    });
    // Word reads left and right as the start and the end of a paragraph
    // from right to left, its indents as its alignment (W071).
    let (start, end) = if rtl {
        (attrs.right_indent, attrs.left_indent)
    } else {
        (attrs.left_indent, attrs.right_indent)
    };
    w::ParaProps {
        style: None,
        numbering: None,
        // Auto is on the left, as Desk lays it out, before mirroring.
        alignment: attrs
            .alignment
            .map(|a| {
                match a {
                    Alignment::Auto => Alignment::Left,
                    a => a,
                }
                .mirrored_if(rtl)
            })
            .map(|a| match a {
                Alignment::Left | Alignment::Auto => w::Justification::Left,
                Alignment::Center => w::Justification::Center,
                Alignment::Right => w::Justification::Right,
                Alignment::Justify => w::Justification::Both,
            }),
        bidi: attrs.direction.map(Direction::is_rtl),
        space_before: attrs.space_before.map(utwips),
        space_after: attrs.space_after.map(utwips),
        line: attrs.line_spacing.map(|l| match l {
            LineSpacing::Multiple { percent } => w::LineSpacing::Auto(240 * percent / 100),
            LineSpacing::AtLeast(l) => w::LineSpacing::AtLeast(utwips(l)),
            LineSpacing::Exactly(l) => w::LineSpacing::Exact(utwips(l)),
            // Word has no space between the lines that leaves them as tall
            // as they are: at least the line of the text and the space.
            LineSpacing::Between(l) => {
                w::LineSpacing::AtLeast(utwips(Length::from_pt(size * 1.2) + l))
            }
        }),
        left: start.map(twips),
        right: end.map(twips),
        first_line: attrs.first_line_indent.map(twips),
        keep_next: attrs.keep_with_next,
        keep_lines: attrs.keep_lines_together,
        page_break_before: attrs.page_break_before,
        widow_control: attrs.widow_control,
        suppress_hyphens: attrs.hyphenate.map(|h| !h),
        tabs: attrs
            .tab_stops
            .as_ref()
            .map(|stops| {
                stops
                    .stops()
                    .iter()
                    .map(|s| w::TabStop {
                        position: twips(s.position),
                        kind: match s.alignment {
                            TabAlignment::Left => w::TabKind::Left,
                            TabAlignment::Center => w::TabKind::Center,
                            TabAlignment::Right => w::TabKind::Right,
                            TabAlignment::Decimal => w::TabKind::Decimal,
                        },
                        leader: match s.leader {
                            TabLeader::None | TabLeader::Arrows => w::TabLeader::None,
                            TabLeader::Dots => w::TabLeader::Dot,
                            TabLeader::Dashes => w::TabLeader::Hyphen,
                            TabLeader::Line => w::TabLeader::Underscore,
                        },
                    })
                    .collect()
            })
            .unwrap_or_default(),
        shading: attrs.background.and_then(|b| b.map(rgb)),
        borders,
    }
}

/// Which text a paragraph is in, for what its fields and marks become.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Story {
    Body,
    Margin,
    Note,
    Comment,
    /// The text of a shape or a text box.
    Shape,
}

/// A wrapper of runs that is open while the runs go on: a link, and in
/// it a tracked change.
struct Line {
    top: Vec<w::Inline>,
    link: Option<(Option<std::sync::Arc<str>>, Vec<w::Inline>)>,
    change: Option<(NodeId, Vec<w::Inline>)>,
}

impl Line {
    fn new() -> Self {
        Self {
            top: Vec::new(),
            link: None,
            change: None,
        }
    }

    fn push(&mut self, inline: w::Inline) {
        if let Some((_, content)) = &mut self.change {
            content.push(inline);
        } else if let Some((_, content)) = &mut self.link {
            content.push(inline);
        } else {
            self.top.push(inline);
        }
    }

    fn close_change(&mut self, exporter: &mut Exporter) {
        let Some((id, content)) = self.change.take() else {
            return;
        };
        let wrapped = match exporter.document.changes().get(id) {
            Some(change) => {
                let revision = exporter.revision(id);
                match change.kind {
                    ChangeKind::Deletion => w::Inline::Deleted {
                        change: revision,
                        content,
                    },
                    _ => w::Inline::Inserted {
                        change: revision,
                        content,
                    },
                }
            }
            None => {
                for inline in content {
                    self.push(inline);
                }
                return;
            }
        };
        self.push(wrapped);
    }

    fn close_link(&mut self, exporter: &mut Exporter) {
        self.close_change(exporter);
        let Some((link, content)) = self.link.take() else {
            return;
        };
        match link.and_then(|link| exporter.link_target(&link)) {
            Some(target) => self.top.push(w::Inline::Hyperlink { target, content }),
            None => self.top.extend(content),
        }
    }
}

/// What is open across the paragraphs of one text: comments and a
/// bookmark.
#[derive(Default)]
struct Open {
    comments: Vec<NodeId>,
    bookmark: Option<(std::sync::Arc<str>, Option<u32>)>,
}

struct Exporter<'a> {
    document: &'a Document,
    extras: &'a DocxExtras<'a>,
    out: w::WordDocument,
    style_ids: HashMap<StyleId, String>,
    /// The list that each list style goes on in, by `num_id`.
    list_nums: HashMap<StyleId, u32>,
    /// The definition of each list style.
    list_abstract: HashMap<StyleId, usize>,
    /// The lists of the items with levels of their own, by list style,
    /// level and the level they have.
    overrides: HashMap<(StyleId, usize, ListLevel), u32>,
    next_revision: u32,
    /// The comments, by their identifiers in the model: their own
    /// identifier and those of their replies.
    comment_ids: HashMap<NodeId, Vec<u32>>,
    highlights: HashSet<NodeId>,
    note_ids: HashMap<NodeId, u32>,
    next_bookmark: u32,
    /// The bookmarks of the paragraphs that the page numbers of a table of
    /// contents refer to.
    page_marks: HashMap<NodeId, String>,
    /// The names of bookmarks in Word, by their names in Desk.
    bookmark_names: HashMap<String, String>,
    /// The Word names of the bookmarks given so far.
    bookmark_words: HashSet<String>,
    /// The last number added to a name already given, for the whole
    /// document.
    bookmark_next: usize,
    /// The names of bookmarks in Word that have started.
    bookmarks_started: HashSet<String>,
    /// The objects anchored to each paragraph, by its identifier.
    anchored: HashMap<NodeId, Vec<NodeId>>,
    /// The comments on each object.
    object_comments: HashMap<NodeId, Vec<NodeId>>,
    /// The comments on cells of tables, by table, row and column.
    cell_comments: HashMap<(NodeId, u32, u32), Vec<NodeId>>,
    order: u32,
}

impl<'a> Exporter<'a> {
    fn revision(&mut self, change: NodeId) -> w::Revision {
        self.next_revision += 1;
        let change = self.document.changes().get(change);
        w::Revision {
            id: self.next_revision,
            author: change.map(|c| c.author.to_string()).unwrap_or_default(),
            date: change.and_then(|c| c.date.as_deref().map(str::to_owned)),
        }
    }

    /// The text format of a run, resolved.
    fn resolved(&self, paragraph: StyleId, run: &Run) -> CharFormat {
        self.document
            .styles()
            .resolve_character(paragraph, run.style, &run.attrs)
    }

    fn run_props_of(&self, paragraph: StyleId, run: &Run) -> w::RunProps {
        let resolved = self.resolved(paragraph, run);
        let mut props = run_props(&run.attrs.without_field(), &resolved);
        props.style = run.style.and_then(|id| self.style_ids.get(&id).cloned());
        props
    }

    fn media(&mut self, data: Vec<u8>, jpeg: bool) -> usize {
        let (extension, content_type) = if jpeg {
            ("jpeg", "image/jpeg")
        } else {
            ("png", "image/png")
        };
        if let Some(at) = self
            .out
            .media
            .iter()
            .position(|m| m.data == data && m.extension == extension)
        {
            return at;
        }
        self.out.media.push(w::Media {
            extension,
            content_type,
            data,
        });
        self.out.media.len() - 1
    }

    /// The picture of an object, as it is when Word can show it so, or
    /// as the caller draws it.
    fn object_media(&mut self, object: &desk_model::Object) -> Option<usize> {
        let plain = object.picture.is_plain()
            && object.style.stroke.is_none()
            && object.style.shadow.is_none()
            && object.style.frame.is_none()
            && object.style.opacity == 100
            && object.rotation == 0
            && !object.flip_horizontal
            && !object.flip_vertical;
        let own = match &object.kind {
            ObjectKind::Image(picture) => match picture.format() {
                PictureFormat::Png => Some((picture.data().to_vec(), false)),
                PictureFormat::Jpeg => Some((picture.data().to_vec(), true)),
                _ => None,
            },
            _ => None,
        };
        if plain && let Some((data, jpeg)) = own {
            return Some(self.media(data, jpeg));
        }
        if let Some(png) = (self.extras.picture)(object.id) {
            return Some(self.media(png, false));
        }
        own.map(|(data, jpeg)| self.media(data, jpeg))
    }

    /// An object as a shape or a text box of Word, when Word can show it
    /// so: a shape it has, filled with a color or not, with a solid
    /// outline or none, no effects, and text in one column with no
    /// objects in it (W172). Others go as pictures, which show them as
    /// they are: arrows and callouts too, whose heads and tails Word draws
    /// otherwise.
    fn word_shape(&mut self, object: &desk_model::Object) -> Option<w::Shape> {
        use desk_model::{Fill, LineEnd, Shape, VerticalAlignment};
        let style = &object.style;
        if style.shadow.is_some()
            || style.reflection.is_some()
            || style.frame.is_some()
            || style.opacity != 100
        {
            return None;
        }
        let fill = match &style.fill {
            None => None,
            Some(Fill::Color(c)) if c.a == 255 => Some(rgb(*c)),
            Some(_) => return None,
        };
        let line = match &style.stroke {
            None => None,
            Some(s)
                if s.style == BorderStyle::Solid
                    && s.start == LineEnd::None
                    && s.end == LineEnd::None
                    && s.color.a == 255 =>
            {
                Some((rgb(s.color), emu(s.width)))
            }
            Some(_) => return None,
        };
        let mut flip_vertical = object.flip_vertical;
        let mut adjust = Vec::new();
        let size = object.frame.width.to_pt().min(object.frame.height.to_pt());
        let (geometry, text_box, text) = match &object.kind {
            ObjectKind::TextBox(text) => ("rect", true, Some(text)),
            ObjectKind::Shape(shape) => {
                let geometry = match shape {
                    Shape::Rectangle => "rect",
                    Shape::RoundedRectangle { radius } => {
                        // The corners, in parts of 100 000 of the shorter
                        // side.
                        let part = if size > 0.0 {
                            (radius.to_pt() / size * 100_000.0).round() as i64
                        } else {
                            0
                        };
                        adjust.push(("adj".to_owned(), part.clamp(0, 50_000)));
                        "roundRect"
                    }
                    Shape::Ellipse => "ellipse",
                    Shape::Line { rising } => {
                        flip_vertical ^= *rising;
                        "line"
                    }
                    Shape::Star { points, inner } => {
                        // The inner radius, in parts of 50 000 of the
                        // outer.
                        adjust.push(("adj".to_owned(), i64::from(*inner).clamp(0, 10_000) * 5));
                        match points {
                            4 => "star4",
                            5 => "star5",
                            6 => "star6",
                            8 => "star8",
                            12 => "star12",
                            24 => "star24",
                            _ => return None,
                        }
                    }
                    Shape::RegularPolygon { sides: 5 } => "pentagon",
                    Shape::RegularPolygon { sides: 6 } => "hexagon",
                    Shape::RegularPolygon { sides: 8 } => "octagon",
                    shape if *shape == Shape::triangle() => "triangle",
                    _ => return None,
                };
                if geometry == "line" && object.text.is_some() {
                    return None;
                }
                (geometry, false, object.text.as_ref())
            }
            _ => return None,
        };
        // Text in columns or going on in another box, or with objects in
        // it, which a shape of Word does not hold as Desk has them.
        if let Some(text) = text
            && (text.columns.count > 1
                || text.next.is_some()
                || text.thread
                || text.paragraphs.iter().any(|p| {
                    p.runs()
                        .any(|r| matches!(r.attrs.field, Some(Some(Field::ObjectMark { .. }))))
                }))
        {
            return None;
        }
        let mut blocks = Vec::new();
        if let Some(text) = text {
            let mut open = Open::default();
            for paragraph in text.paragraphs.iter() {
                let (p, _) = self.paragraph(paragraph, Story::Shape, &mut open);
                blocks.push(w::Block::Paragraph(p));
            }
            self.close_open(&mut open, &mut blocks);
        }
        let inset = text.map_or(0, |t| emu(t.inset));
        Some(w::Shape {
            geometry: geometry.to_owned(),
            adjust,
            text_box,
            fill,
            line,
            // Desk turns counterclockwise in hundredths of a degree.
            rotation: (-i64::from(object.rotation) * 600).rem_euclid(21_600_000),
            flip_horizontal: object.flip_horizontal,
            flip_vertical,
            insets: (inset, inset, inset, inset),
            anchor: match text.map(|t| t.vertical) {
                Some(VerticalAlignment::Middle) => w::TextAnchor::Middle,
                Some(VerticalAlignment::Bottom) => w::TextAnchor::Bottom,
                _ => w::TextAnchor::Top,
            },
            vertical: text.is_some_and(|t| t.top_to_bottom),
            text: blocks,
        })
    }

    /// Where in the text of its paragraph an object that is pinned past
    /// the start of it goes: before the last character of the line of its
    /// pin, for Word to take that line (B-313).
    fn pinned_at(&self, object: NodeId, paragraph: &Paragraph) -> Option<usize> {
        let Anchor::Paragraph(_, pin) = self.document.objects().get(object)?.anchor else {
            return None;
        };
        let text = paragraph.text();
        let before = text.char_indices().map(|(i, _)| i);
        before.take_while(|&i| i < pin.at as usize).last()
    }

    /// The drawing of an object, in the line or floating, with the comments
    /// on it around it.
    fn drawing(&mut self, id: NodeId, line: &mut Line, inline: bool) {
        let Some(object) = self.document.objects().get(id) else {
            return;
        };
        let object = object.clone();
        let content = match self.word_shape(&object) {
            Some(shape) => w::DrawingContent::Shape(Box::new(shape)),
            None => match self.object_media(&object) {
                Some(media) => w::DrawingContent::Picture(media),
                None => return,
            },
        };
        let size = (emu(object.frame.width), emu(object.frame.height));
        let placement = if inline {
            w::Placement::Inline
        } else {
            self.order += 1;
            // Word has no wrap that chooses itself: Automatic goes as it
            // is in the columns of the paragraph it moves with, or of the
            // start of the document (B-085).
            let setup = self.document.page_setup();
            let text = (setup.width - setup.margin_left - setup.margin_right).to_pt();
            let index = match object.anchor {
                Anchor::Paragraph(id, _) => self.document.body().index_of(id).unwrap_or(0),
                _ => 0,
            };
            let column = self
                .document
                .layout_at(index)
                .1
                .columns
                .spans(text)
                .first()
                .map_or(text, |&(_, width)| width);
            let (wrap, behind) = match object.wrap.in_column(object.frame.width.to_pt(), column) {
                Wrap::Both | Wrap::Automatic => (w::WrapKind::Square, false),
                Wrap::Largest => (w::WrapKind::Largest, false),
                Wrap::Left => (w::WrapKind::Left, false),
                Wrap::Right => (w::WrapKind::Right, false),
                Wrap::AboveAndBelow => (w::WrapKind::TopAndBottom, false),
                Wrap::Through => (w::WrapKind::None, false),
                Wrap::Behind => (w::WrapKind::None, true),
            };
            let mut y = object.frame.y;
            let (from, wrap, behind) = match object.anchor {
                Anchor::Paragraph(_, pin) => {
                    y = y - pin.down;
                    let from = if pin.at > 0 {
                        w::AnchorFrom::Line
                    } else {
                        w::AnchorFrom::Paragraph
                    };
                    (from, wrap, behind)
                }
                Anchor::Master(..) => (w::AnchorFrom::Page, w::WrapKind::None, true),
                _ => (w::AnchorFrom::Page, wrap, behind),
            };
            w::Placement::Anchored {
                from,
                offset: (emu(object.frame.x), emu(y)),
                wrap,
                behind,
                order: self.order,
                distance: emu(object.wrap_margin),
            }
        };
        let comments: Vec<u32> = self
            .object_comments
            .get(&id)
            .into_iter()
            .flatten()
            .flat_map(|c| self.comment_ids.get(c).cloned().unwrap_or_default())
            .collect();
        for c in &comments {
            line.push(w::Inline::CommentStart(*c));
        }
        line.push(w::Inline::Run(w::Run {
            props: w::RunProps::default(),
            content: vec![w::RunContent::Drawing(w::Drawing {
                content,
                size,
                name: format!("Object {}", self.order.max(1)),
                // The Alt Text of Word (W163).
                description: object
                    .picture
                    .description
                    .as_deref()
                    .unwrap_or_default()
                    .to_owned(),
                placement,
            })],
            former: None,
            ruby: None,
        }));
        for c in &comments {
            line.push(w::Inline::CommentEnd(*c));
        }
        for c in comments {
            line.push(comment_reference(c));
        }
    }

    /// A field as Word writes it, with the text it shows.
    fn field(&mut self, field: &Field, props: w::RunProps, story: Story, line: &mut Line) {
        let shown = |text: String| vec![w::Run::text(props.clone(), &text)];
        let superscript = w::RunProps {
            vertical: Some(w::VerticalAlign::Superscript),
            ..props.clone()
        };
        match field {
            Field::PageNumber { format } => line.push(w::Inline::Field {
                instruction: format!("PAGE{}", number_switch(*format)),
                shown: shown(format.write(1)),
            }),
            Field::PageCount { format } => line.push(w::Inline::Field {
                instruction: format!("NUMPAGES{}", number_switch(*format)),
                shown: shown(format.write(1)),
            }),
            Field::DateTime {
                pattern,
                shown: text,
                update,
            } => {
                if *update {
                    line.push(w::Inline::Field {
                        instruction: format!("DATE \\@ \"{}\"", date_picture(pattern)),
                        shown: shown(text.to_string()),
                    });
                } else {
                    line.push(w::Inline::Run(w::Run::text(props, text)));
                }
            }
            Field::FileName {
                shown: text, path, ..
            } => line.push(w::Inline::Field {
                instruction: if *path { "FILENAME \\p" } else { "FILENAME" }.to_owned(),
                shown: shown(text.to_string()),
            }),
            Field::NoteMark { note } => {
                if story == Story::Note {
                    line.push(w::Inline::Run(w::Run {
                        props: superscript,
                        content: vec![w::RunContent::NoteNumber],
                        former: None,
                        ruby: None,
                    }));
                    return;
                }
                // Word holds note references only in the body.
                if story != Story::Body {
                    return;
                }
                let Some(id) = self.note_id(*note) else {
                    return;
                };
                let endnotes = self.document.text_settings().notes.kind != NoteKind::Footnotes;
                line.push(w::Inline::Run(w::Run {
                    props: superscript,
                    content: vec![if endnotes {
                        w::RunContent::EndnoteReference(id)
                    } else {
                        w::RunContent::FootnoteReference(id)
                    }],
                    former: None,
                    ruby: None,
                }));
            }
            Field::PageOf { paragraph } => {
                if let Some(mark) = self.page_marks.get(paragraph).cloned() {
                    line.push(w::Inline::Field {
                        instruction: format!("PAGEREF {mark} \\h"),
                        shown: shown(
                            self.extras
                                .page_numbers
                                .get(paragraph)
                                .cloned()
                                .unwrap_or_else(|| "1".to_owned()),
                        ),
                    });
                }
            }
            Field::Merge {
                name,
                shown: text,
                single_line,
                ..
            } => {
                let text = match text {
                    Some(t) if *single_line => desk_model::one_line(t),
                    Some(t) => t.to_string(),
                    None => format!("«{name}»"),
                };
                line.push(w::Inline::Field {
                    instruction: format!("MERGEFIELD \"{}\"", name.replace('"', "")),
                    shown: shown(text),
                });
            }
            Field::ObjectMark { object } => {
                if story == Story::Body || story == Story::Margin {
                    let is_table = matches!(
                        self.document.objects().get(*object).map(|o| &o.kind),
                        Some(ObjectKind::Table(_))
                    );
                    if !is_table {
                        self.drawing(*object, line, true);
                    }
                }
            }
        }
    }

    /// Where a link goes in Word; none for a link to a page of a page
    /// layout document, which has no target there: its text is kept without
    /// it (B-079).
    fn link_target(&mut self, url: &str) -> Option<w::LinkTarget> {
        if url.is_empty() || desk_model::linked_page(url).is_some() {
            return None;
        }
        Some(match url.strip_prefix('#') {
            Some(name) => w::LinkTarget::Bookmark(self.bookmark_name(name)),
            None => w::LinkTarget::External(url.to_owned()),
        })
    }

    /// The name of a bookmark in Word, which takes letters, digits and
    /// underscores, starts with a letter, has at most 40 characters and
    /// is unique: the same for the same name in Desk, for the links to it.
    fn bookmark_name(&mut self, name: &str) -> String {
        if let Some(word) = self.bookmark_names.get(name) {
            return word.clone();
        }
        let mut base: String = name
            .chars()
            .map(|c| if c.is_alphanumeric() { c } else { '_' })
            .collect();
        if !base.chars().next().is_some_and(char::is_alphabetic) {
            base.insert(0, 'B');
        }
        let base: String = base.chars().take(40).collect();
        let mut word = base.clone();
        // The names given so far, and one number for the whole document
        // that only grows, so that thousands of names alike in their first
        // 40 characters, or cut to one stem with their number, do not each
        // try every number again (S-018).
        while !self.bookmark_words.insert(word.clone()) {
            self.bookmark_next += 1;
            let suffix = format!("_{}", self.bookmark_next);
            word = base.chars().take(40 - suffix.len()).collect::<String>() + &suffix;
        }
        self.bookmark_names.insert(name.to_owned(), word.clone());
        word
    }

    /// The identifier of a note in Word, from 1 in the order of their
    /// marks, made the first time its mark is met.
    fn note_id(&mut self, note: NodeId) -> Option<u32> {
        if let Some(id) = self.note_ids.get(&note) {
            return Some(*id);
        }
        let paragraphs = self.document.notes().get(note)?.paragraphs.clone();
        let id = self.note_ids.len() as u32 + 1;
        self.note_ids.insert(note, id);
        let mut open = Open::default();
        let mut content: Vec<w::Block> = Vec::new();
        for paragraph in paragraphs.iter() {
            let (p, _) = self.paragraph(paragraph, Story::Note, &mut open);
            content.push(w::Block::Paragraph(p));
        }
        self.close_open(&mut open, &mut content);
        // The number of the note starts its text, in Word as in Desk.
        let numbered = paragraphs.first().is_some_and(|p| {
            p.runs()
                .any(|r| matches!(r.attrs.field, Some(Some(Field::NoteMark { .. }))))
        });
        if !numbered && let Some(w::Block::Paragraph(first)) = content.first_mut() {
            first.content.insert(
                0,
                w::Inline::Run(w::Run {
                    props: w::RunProps {
                        vertical: Some(w::VerticalAlign::Superscript),
                        ..w::RunProps::default()
                    },
                    content: vec![w::RunContent::NoteNumber],
                    former: None,
                    ruby: None,
                }),
            );
        }
        let note = w::Note { id, content };
        if self.document.text_settings().notes.kind == NoteKind::Footnotes {
            self.out.footnotes.push(note);
        } else {
            self.out.endnotes.push(note);
        }
        Some(id)
    }

    /// Ends what is still open at the end of a text, in its last paragraph.
    fn close_open(&mut self, open: &mut Open, blocks: &mut Vec<w::Block>) {
        let mut tail = Vec::new();
        if let Some((_, Some(id))) = open.bookmark.take() {
            tail.push(w::Inline::BookmarkEnd { id });
        }
        for comment in std::mem::take(&mut open.comments) {
            for id in self.comment_ids.get(&comment).cloned().unwrap_or_default() {
                tail.push(w::Inline::CommentEnd(id));
                tail.push(comment_reference(id));
            }
        }
        if tail.is_empty() {
            return;
        }
        if !matches!(blocks.last(), Some(w::Block::Paragraph(_))) {
            blocks.push(w::Block::Paragraph(w::Paragraph::default()));
        }
        if let Some(w::Block::Paragraph(last)) = blocks.last_mut() {
            last.content.extend(tail);
        }
    }

    /// A paragraph in Word, and the tables in its text, which Word puts
    /// after it.
    fn paragraph(
        &mut self,
        paragraph: &Paragraph,
        story: Story,
        open: &mut Open,
    ) -> (w::Paragraph, Vec<NodeId>) {
        let document = self.document;
        let styles = document.styles();
        let style = paragraph.style();
        let format: ParaFormat = styles.resolve_paragraph(style, paragraph.attrs());
        let size = styles.printed_character(style).font_size.to_pt();
        let mut props = para_props(
            &paragraph.attrs().without_structure().with_sides_of(&format),
            size,
            format.direction.is_rtl(),
        );
        props.page_break_before = paragraph.attrs().page_break_before.filter(|b| *b);
        props.style = self.style_ids.get(&style).cloned();
        self.list(paragraph, &format, &mut props);
        let mut line = Line::new();
        let mut tables = Vec::new();
        if story == Story::Body
            && let Some(mark) = self.page_marks.get(&paragraph.id()).cloned()
        {
            self.next_bookmark += 1;
            line.push(w::Inline::BookmarkStart {
                id: self.next_bookmark,
                name: mark,
            });
        }
        let page_mark = self.next_bookmark;
        if format.column_break_before && story == Story::Body {
            line.push(w::Inline::Run(w::Run {
                content: vec![w::RunContent::Break(w::BreakKind::Column)],
                ..w::Run::default()
            }));
        }
        // The objects pinned in the text, with where.
        let mut pinned: Vec<(usize, NodeId)> = Vec::new();
        if story == Story::Body
            && let Some(objects) = self.anchored.get(&paragraph.id()).cloned()
        {
            for object in objects {
                let is_table = matches!(
                    self.document.objects().get(object).map(|o| &o.kind),
                    Some(ObjectKind::Table(_))
                );
                if is_table {
                    tables.push(object);
                } else if let Some(at) = self.pinned_at(object, paragraph) {
                    pinned.push((at, object));
                } else {
                    self.drawing(object, &mut line, false);
                }
            }
        }
        pinned.sort_by_key(|(at, _)| *at);
        for (before, run) in &runs_between(paragraph, &pinned) {
            // The objects pinned here go out of any link and change.
            for &object in before {
                line.close_link(self);
                line.close_change(self);
                self.drawing(object, &mut line, false);
            }
            let resolved = self.resolved(style, run);
            // Comments that end before this run and those that start.
            let comments: Vec<NodeId> = resolved
                .comments
                .ids()
                .iter()
                .copied()
                .filter(|c| !self.highlights.contains(c))
                .collect();
            let ended: Vec<NodeId> = open
                .comments
                .iter()
                .copied()
                .filter(|c| !comments.contains(c))
                .collect();
            // A link or a change ends with its text.
            let link = resolved.link.clone();
            let same_link = line.link.as_ref().is_some_and(|(l, _)| *l == link);
            if !same_link || !ended.is_empty() {
                line.close_link(self);
            }
            for c in &ended {
                for id in self.comment_ids.get(c).cloned().unwrap_or_default() {
                    line.push(w::Inline::CommentEnd(id));
                    line.push(comment_reference(id));
                }
            }
            open.comments.retain(|c| comments.contains(c));
            // The bookmark the text is.
            let bookmark = resolved.bookmark.clone();
            if open.bookmark.as_ref().map(|(n, _)| n) != bookmark.as_ref() {
                line.close_link(self);
                if let Some((_, Some(id))) = open.bookmark.take() {
                    line.push(w::Inline::BookmarkEnd { id });
                }
                if let Some(name) = bookmark {
                    // A bookmark whose text is broken by another ends
                    // there: Word holds one start for each name.
                    let word = self.bookmark_name(&name);
                    if self.bookmarks_started.insert(word.clone()) {
                        self.next_bookmark += 1;
                        line.push(w::Inline::BookmarkStart {
                            id: self.next_bookmark,
                            name: word,
                        });
                        open.bookmark = Some((name, Some(self.next_bookmark)));
                    } else {
                        open.bookmark = Some((name, None));
                    }
                }
            }
            for c in &comments {
                if !open.comments.contains(c) {
                    line.close_link(self);
                    for id in self.comment_ids.get(c).cloned().unwrap_or_default() {
                        line.push(w::Inline::CommentStart(id));
                    }
                    open.comments.push(*c);
                }
            }
            if line.link.is_none() && link.is_some() {
                line.link = Some((link, Vec::new()));
            }
            // A tracked insertion or deletion around its text.
            let change = resolved
                .change
                .filter(|id| {
                    self.document.changes().get(*id).is_some_and(|c| {
                        matches!(c.kind, ChangeKind::Insertion | ChangeKind::Deletion)
                    })
                })
                .filter(|_| story != Story::Comment);
            if line.change.as_ref().map(|(id, _)| *id) != change {
                line.close_change(self);
                if let Some(id) = change {
                    line.change = Some((id, Vec::new()));
                }
            }
            let mut props = self.run_props_of(style, run);
            // A reading is sized from its text, which Word needs to read
            // on the run itself (W071).
            if resolved.ruby.is_some() && props.size.is_none() {
                props.size = Some(
                    (resolved.font_size.to_pt() * 2.0)
                        .round()
                        .clamp(2.0, 3276.0) as u32,
                );
            }
            if resolved
                .comments
                .ids()
                .iter()
                .any(|c| self.highlights.contains(c))
            {
                props.highlight = true;
            }
            // What the text was before a change of its formatting.
            let former = resolved.change.and_then(|id| {
                let change = self.document.changes().get(id)?;
                if change.kind != ChangeKind::Format || story == Story::Comment {
                    return None;
                }
                let was = run.attrs.formatted.clone().flatten();
                let was_style = was.as_ref().and_then(|f| f.style);
                let was_attrs = was.map(|f| f.attrs.clone()).unwrap_or_default();
                let was_run = Run::with_attrs("", was_style, was_attrs.clone());
                let mut was_props = run_props(&was_attrs, &self.resolved(style, &was_run));
                was_props.style = was_style.and_then(|id| self.style_ids.get(&id).cloned());
                Some((self.revision(id), was_props))
            });
            if let Some(Some(field)) = &run.attrs.field {
                for _ in run
                    .text()
                    .chars()
                    .filter(|c| *c == desk_model::FIELD_CHARACTER)
                {
                    if let Field::ObjectMark { object } = field
                        && story == Story::Body
                        && matches!(
                            self.document.objects().get(*object).map(|o| &o.kind),
                            Some(ObjectKind::Table(_))
                        )
                    {
                        tables.push(*object);
                        continue;
                    }
                    self.field(field, props.clone(), story, &mut line);
                }
                continue;
            }
            let mut content = Vec::new();
            let mut text = String::new();
            for c in run.text().chars() {
                let special = match c {
                    '\t' => Some(w::RunContent::Tab),
                    desk_model::LINE_BREAK => Some(w::RunContent::Break(w::BreakKind::Line)),
                    desk_model::FIELD_CHARACTER => continue,
                    _ => None,
                };
                match special {
                    Some(s) => {
                        if !text.is_empty() {
                            content.push(w::RunContent::Text(std::mem::take(&mut text)));
                        }
                        content.push(s);
                    }
                    None => text.push(c),
                }
            }
            if !text.is_empty() {
                content.push(w::RunContent::Text(text));
            }
            if !content.is_empty() {
                line.push(w::Inline::Run(w::Run {
                    props,
                    content,
                    former,
                    // The reading over the text (W071).
                    ruby: run.attrs.ruby.clone().flatten().map(|r| r.to_string()),
                }));
            }
        }
        line.close_link(self);
        let mut content = line.top;
        if self.page_marks.contains_key(&paragraph.id()) && story == Story::Body {
            content.push(w::Inline::BookmarkEnd { id: page_mark });
        }
        let mark_change = paragraph
            .attrs()
            .break_change
            .flatten()
            .and_then(|id| {
                let kind = self.document.changes().get(id)?.kind;
                Some((self.revision(id), kind == ChangeKind::Insertion))
            })
            .filter(|_| story == Story::Body);
        let mark = paragraph
            .runs()
            .last()
            .map(|r| self.run_props_of(style, r))
            .unwrap_or_default();
        (
            w::Paragraph {
                props,
                mark,
                mark_change,
                content,
                section: None,
            },
            tables,
        )
    }

    /// The list of an item of a list, and the indents it takes from it.
    fn list(&mut self, paragraph: &Paragraph, format: &ParaFormat, props: &mut w::ParaProps) {
        let Some(style) = format.list_style else {
            return;
        };
        let document = self.document;
        let Some(list) = document.styles().list(style) else {
            return;
        };
        let level = usize::from(format.list_level).min(list.levels.len().saturating_sub(1));
        let Some(definition) = format
            .list_override
            .as_deref()
            .cloned()
            .or_else(|| list.levels.get(level).cloned())
        else {
            return;
        };
        if definition.is_plain() {
            return;
        }
        // A header of a list, or an item with no label, has no number in
        // Word: it starts where the text of the items does (B-052,
        // LST-02).
        if format.list_header || !definition.label.is_some() {
            props.left = Some(level_indents(format.left_indent, &definition).0);
            props.first_line = Some(0);
            return;
        }
        let abstract_index = match self.list_abstract.get(&style) {
            Some(index) => *index,
            None => {
                self.out
                    .abstract_nums
                    .push(abstract_num(Some(&list.name), &list.levels[..]));
                let index = self.out.abstract_nums.len() - 1;
                self.list_abstract.insert(style, index);
                index
            }
        };
        let num = if let Some(own) = format.list_override.as_deref() {
            // An item with a level of its own keeps the definition of its
            // list, with that level changed, so that it counts with the
            // other items, as Word counts the instances of one list.
            let start = paragraph.attrs().list_start.flatten();
            let key = (style, level, own.clone());
            if let Some(num) = self.overrides.get(&key).filter(|_| start.is_none()) {
                *num
            } else {
                let mut levels: Vec<ListLevel> = list.levels.iter().cloned().collect();
                if let Some(at) = levels.get_mut(level) {
                    *at = own.clone();
                }
                let changed = abstract_num(None, &levels)
                    .levels
                    .into_iter()
                    .nth(level)
                    .map(|l| (level as u8, l));
                self.out.nums.push(w::Num {
                    abstract_num: abstract_index,
                    restarts: start.map(|s| (level as u8, s)).into_iter().collect(),
                    levels: changed.into_iter().collect(),
                });
                let num = self.out.nums.len() as u32;
                self.overrides.insert(key, num);
                num
            }
        } else {
            match (
                self.list_nums.get(&style),
                paragraph.attrs().list_start.flatten(),
            ) {
                (Some(num), None) => *num,
                (_, start) => {
                    // A list starts again at a number in a list of its own.
                    self.out.nums.push(w::Num {
                        abstract_num: abstract_index,
                        restarts: start.map(|s| vec![(level as u8, s)]).unwrap_or_default(),
                        levels: Vec::new(),
                    });
                    let num = self.out.nums.len() as u32;
                    self.list_nums.insert(style, num);
                    num
                }
            }
        };
        props.numbering = Some((num, level as u8));
        let (left, hanging) = level_indents(format.left_indent, &definition);
        props.left = Some(left);
        props.first_line = Some(-hanging);
    }
}

/// The runs of a paragraph, each with the objects that go before it: those
/// pinned at an offset, in the order of the text, cut the run there, but
/// not one with a reading, which they go before.
fn runs_between<'a>(
    paragraph: &'a Paragraph,
    pinned: &[(usize, NodeId)],
) -> Vec<(Vec<NodeId>, Cow<'a, Run>)> {
    let mut out = Vec::new();
    let mut pinned = pinned.iter().copied().peekable();
    let mut start = 0;
    for run in paragraph.runs() {
        let end = start + run.len();
        let mut from = 0;
        let mut before = Vec::new();
        while let Some((at, object)) = pinned.next_if(|&(at, _)| at < end) {
            let cut = if run.attrs.ruby.is_some() {
                0
            } else {
                at.saturating_sub(start)
            };
            if cut > from
                && let Some(text) = run.text().get(from..cut)
            {
                let part = Run::with_attrs(text, run.style, run.attrs.clone());
                out.push((std::mem::take(&mut before), Cow::Owned(part)));
                from = cut;
            }
            before.push(object);
        }
        let rest = if from == 0 {
            Cow::Borrowed(run)
        } else {
            let text = run.text().get(from..).unwrap_or_default();
            Cow::Owned(Run::with_attrs(text, run.style, run.attrs.clone()))
        };
        out.push((before, rest));
        start = end;
    }
    out
}

/// Where the text of an item starts, and how far its label hangs to the
/// left of it, in twips.
fn level_indents(left: Length, level: &ListLevel) -> (i32, i32) {
    let text = twips(left + level.label_indent + level.text_indent);
    (text, twips(level.text_indent).max(0))
}

/// The label of a level, with `%n` for the numbers.
fn level_text(levels: &[ListLevel], level: usize) -> String {
    let Some(l) = levels.get(level) else {
        return String::new();
    };
    match &l.label {
        ListLabel::None => String::new(),
        ListLabel::Bullet(text) => text.to_string(),
        ListLabel::Image(_) => "•".to_owned(),
        ListLabel::Number {
            prefix,
            suffix,
            tiered,
            ..
        } => {
            let above = if *tiered && level > 0 {
                level_text(levels, level - 1)
            } else {
                prefix.to_string()
            };
            format!("{above}%{}{suffix}", level + 1)
        }
    }
}

fn abstract_num(name: Option<&str>, levels: &[ListLevel]) -> w::AbstractNum {
    w::AbstractNum {
        name: name.map(str::to_owned),
        levels: levels
            .iter()
            .enumerate()
            .map(|(i, l)| {
                let (left, hanging) = level_indents(Length::ZERO, l);
                w::Level {
                    start: l.start,
                    format: match &l.label {
                        ListLabel::None => w::NumFormat::None,
                        ListLabel::Bullet(_) | ListLabel::Image(_) => w::NumFormat::Bullet,
                        ListLabel::Number { format, .. } => numbers::word(*format),
                    },
                    text: level_text(levels, i),
                    suffix: match l.followed_by {
                        LabelFollow::Tab => w::LevelSuffix::Tab,
                        LabelFollow::Space => w::LevelSuffix::Space,
                        LabelFollow::Nothing => w::LevelSuffix::Nothing,
                    },
                    left,
                    hanging,
                    run: w::RunProps {
                        color: l.color.map(rgb),
                        size: (!l.scale_with_text)
                            .then(|| (24.0 * f64::from(l.size) / 100.0).round() as u32),
                        position: (l.raise != Length::ZERO)
                            .then(|| (l.raise.to_pt() * 2.0).round() as i32),
                        ..w::RunProps::default()
                    },
                }
            })
            .collect(),
    }
}

fn comment_reference(id: u32) -> w::Inline {
    w::Inline::Run(w::Run {
        content: vec![w::RunContent::CommentReference(id)],
        ..w::Run::default()
    })
}

/// The initials of an author, as Word shows them on its comments.
fn initials(author: &str) -> String {
    author
        .split_whitespace()
        .filter_map(|word| word.chars().next())
        .flat_map(char::to_uppercase)
        .collect()
}

/// The paragraphs of the text of a comment.
fn comment_paragraphs(text: &str) -> Vec<w::Paragraph> {
    text.split('\n')
        .map(|line| w::Paragraph {
            content: vec![w::Inline::Run(w::Run::text(w::RunProps::default(), line))],
            ..w::Paragraph::default()
        })
        .collect()
}

/// The table of an object, as Word writes it: the text each cell shows,
/// with the look of the cell.
fn table(exporter: &mut Exporter, id: NodeId) -> Option<w::Table> {
    let document = exporter.document;
    let object = document.objects().get(id)?;
    let ObjectKind::Table(t) = &object.kind else {
        return None;
    };
    let t = t.clone();
    let locale = document.locale();
    let values = t.values(desk_table::now(), &locale);
    let thousandths = |v: u32| (v / 50).max(1);
    let border = |b: Option<desk_table::Border>| {
        b.map(|b| w::Border {
            style: match b.style {
                desk_table::LineStyle::Solid => w::BorderStyle::Single,
                desk_table::LineStyle::Dashed => w::BorderStyle::Dashed,
                desk_table::LineStyle::Dotted => w::BorderStyle::Dotted,
            },
            size: (b.width * 8 / 1000).clamp(2, 96),
            color: w::Rgb(b.color.r, b.color.g, b.color.b),
            space: 0,
        })
    };
    let mut out = w::Table {
        grid: (0..t.cols()).map(|c| thousandths(t.width(c))).collect(),
        rows: Vec::new(),
        indent: 0,
        alignment: None,
        bidi_visual: t.options.right_to_left,
    };
    for r in 0..t.rows() {
        let mut row = w::Row {
            height: Some(thousandths(t.height(r))),
            header: r < t.header_rows(),
            cells: Vec::new(),
        };
        for c in 0..t.cols() {
            let span = t.span(r, c);
            if span.col != c {
                continue;
            }
            let width: u32 = (span.col..span.col_end())
                .map(|c| thousandths(t.width(c)))
                .sum();
            let cols = span.cols;
            if span.row != r {
                // Below the first row of merged cells: a cell that goes on
                // with the one above.
                row.cells.push(w::Cell {
                    width,
                    span: cols,
                    vertical_merge: Some(false),
                    content: vec![w::Block::Paragraph(w::Paragraph::default())],
                    ..w::Cell::default()
                });
                continue;
            }
            let cell = t.cell(r, c);
            let style = &cell.style;
            let shown = t.shown(&values, r, c, &locale);
            let text = &style.text;
            let props = w::RunProps {
                font: text.font.clone(),
                size: text.size.map(|s| (s / 500).max(2)),
                bold: text.bold.then_some(true),
                italic: text.italic.then_some(true),
                underline: text.underline.then_some(w::Underline::Single),
                strike: text.strike.then_some(true),
                color: text.color.map(|c| w::Rgb(c.r, c.g, c.b)),
                ..w::RunProps::default()
            };
            // From right to left, the cells read from right to left: Word
            // reads left and right as the start and the end of such a
            // paragraph, and Desk's left and right are the sides of the
            // cell (W139).
            let rtl = t.options.right_to_left;
            let alignment = match (style.h_align, rtl) {
                (desk_table::HAlign::Auto, _) => None,
                (desk_table::HAlign::Left, false) | (desk_table::HAlign::Right, true) => {
                    Some(w::Justification::Left)
                }
                (desk_table::HAlign::Center, _) => Some(w::Justification::Center),
                (desk_table::HAlign::Right, false) | (desk_table::HAlign::Left, true) => {
                    Some(w::Justification::Right)
                }
                (desk_table::HAlign::Justify, _) => Some(w::Justification::Both),
            };
            let link = t
                .link(&values, r, c)
                .and_then(|link| exporter.link_target(link));
            let mut content: Vec<w::Block> = shown
                .text
                .split('\n')
                .map(|line| {
                    w::Block::Paragraph(w::Paragraph {
                        props: w::ParaProps {
                            alignment,
                            bidi: rtl.then_some(true),
                            space_before: Some(0),
                            space_after: Some(0),
                            ..w::ParaProps::default()
                        },
                        content: if line.is_empty() {
                            Vec::new()
                        } else {
                            let run = w::Inline::Run(w::Run::text(props.clone(), line));
                            vec![match link.clone() {
                                Some(target) => w::Inline::Hyperlink {
                                    target,
                                    content: vec![run],
                                },
                                None => run,
                            }]
                        },
                        ..w::Paragraph::default()
                    })
                })
                .collect();
            let comments: Vec<u32> = exporter
                .cell_comments
                .get(&(id, r, c))
                .into_iter()
                .flatten()
                .flat_map(|c| exporter.comment_ids.get(c).cloned().unwrap_or_default())
                .collect();
            if let Some(w::Block::Paragraph(first)) = content.first_mut() {
                for id in comments.iter().rev() {
                    first.content.insert(0, w::Inline::CommentStart(*id));
                }
                for id in &comments {
                    first.content.push(w::Inline::CommentEnd(*id));
                    first.content.push(comment_reference(*id));
                }
            }
            let fill = match &style.fill {
                Some(desk_table::CellFill::Color(c)) => Some(w::Rgb(c.r, c.g, c.b)),
                Some(desk_table::CellFill::Gradient { start, .. }) => {
                    Some(w::Rgb(start.r, start.g, start.b))
                }
                _ => None,
            };
            row.cells.push(w::Cell {
                width,
                span: cols,
                vertical_merge: (span.rows > 1).then_some(true),
                shading: fill,
                borders: w::ParaBorders {
                    top: border(t.h_border(r, c)),
                    bottom: border(t.h_border(span.row_end(), c)),
                    left: border(t.v_border(r, c)),
                    right: border(t.v_border(r, span.col_end())),
                },
                vertical_align: Some(match style.v_align {
                    desk_table::VAlign::Top => w::CellAlign::Top,
                    desk_table::VAlign::Middle => w::CellAlign::Center,
                    desk_table::VAlign::Bottom => w::CellAlign::Bottom,
                }),
                content,
            });
        }
        out.rows.push(row);
    }
    Some(out)
}

/// The text of the headers or footers of a section in one place, in
/// Word: the left field alone, or the three fields on one line, apart by
/// tabs at the middle and the right of the text.
fn margin(
    exporter: &mut Exporter,
    fields: &desk_model::HeadersFooters,
    place: MarginPlace,
    width: Length,
) -> Vec<w::Block> {
    let mut open = Open::default();
    let mut blocks = Vec::new();
    if fields.is_split(place) {
        let mut first: Option<w::Paragraph> = None;
        let mut content = Vec::new();
        for (i, field) in MarginField::ALL.iter().enumerate() {
            if i > 0 {
                content.push(w::Inline::Run(w::Run {
                    content: vec![w::RunContent::Tab],
                    ..w::Run::default()
                }));
            }
            for (j, paragraph) in fields.get(place.with_field(*field)).iter().enumerate() {
                let (p, _) = exporter.paragraph(paragraph, Story::Margin, &mut open);
                if j > 0 {
                    content.push(w::Inline::Run(w::Run {
                        content: vec![w::RunContent::Break(w::BreakKind::Line)],
                        ..w::Run::default()
                    }));
                }
                content.extend(p.content.clone());
                first.get_or_insert(p);
            }
        }
        let mut paragraph = first.unwrap_or_default();
        paragraph.content = content;
        paragraph.props.numbering = None;
        paragraph.props.alignment = Some(w::Justification::Left);
        paragraph.props.left = Some(0);
        paragraph.props.first_line = Some(0);
        paragraph.props.tabs = vec![
            w::TabStop {
                position: twips(width) / 2,
                kind: w::TabKind::Center,
                leader: w::TabLeader::None,
            },
            w::TabStop {
                position: twips(width),
                kind: w::TabKind::Right,
                leader: w::TabLeader::None,
            },
        ];
        blocks.push(w::Block::Paragraph(paragraph));
    } else {
        for paragraph in fields.get(place) {
            let (p, _) = exporter.paragraph(paragraph, Story::Margin, &mut open);
            blocks.push(w::Block::Paragraph(p));
        }
    }
    exporter.close_open(&mut open, &mut blocks);
    blocks
}

/// What makes a section of Word from a section and a layout of Desk.
struct SectionStartAt {
    /// The paragraph that starts it, none for the first.
    key: Option<NodeId>,
    section: desk_model::Section,
    layout: desk_model::Layout,
    /// Whether it starts a section of Desk, with headers and footers of
    /// its own, not only a layout.
    new_section: bool,
}

fn section(exporter: &mut Exporter, at: &SectionStartAt, first: bool) -> w::Section {
    let setup = *exporter.document.page_setup();
    let width = setup.width - setup.margin_left - setup.margin_right;
    let columns = at.layout.columns;
    let gap = columns
        .gaps
        .first()
        .map(|g| f64::from(*g) / f64::from(desk_model::PARTS))
        .unwrap_or(0.05);
    let mut out = w::Section {
        page: (utwips(setup.width), utwips(setup.height)),
        landscape: setup.width > setup.height,
        margins: (
            twips(setup.margin_top),
            utwips(setup.margin_right),
            twips(setup.margin_bottom),
            utwips(setup.margin_left),
        ),
        header_footer: (utwips(setup.header_margin), utwips(setup.footer_margin)),
        columns: (
            u32::from(columns.count.max(1)),
            utwips(Length::from_pt(width.to_pt() * gap)),
        ),
        start: if first || at.new_section {
            match at.section.start {
                SectionStart::AnyPage => w::SectionStart::NextPage,
                SectionStart::RightPage => w::SectionStart::OddPage,
                SectionStart::LeftPage => w::SectionStart::EvenPage,
            }
        } else if at.layout.new_page {
            w::SectionStart::NextPage
        } else {
            w::SectionStart::Continuous
        },
        // A layout in the same section goes on with its numbering and
        // its first page, which Word would start again in a section of
        // its own.
        title_page: (first || at.new_section) && at.section.first_page_different,
        headers: Vec::new(),
        footers: Vec::new(),
        first_number: if first || at.new_section {
            at.section.first_number
        } else {
            None
        },
        number_format: numbers::word(at.section.number_format),
        vertical: setup.turns_text(),
        bidi: crate::sections::order(&columns).is_some(),
    };
    // A layout in the same section keeps the headers of the section, as
    // Word keeps those of the section before when it names none.
    if !(first || at.new_section) {
        return out;
    }
    let fields = exporter.document.section_headers_footers(at.key).clone();
    let masters: Vec<(MarginPages, NodeId)> = exporter
        .document
        .objects()
        .iter()
        .filter_map(|o| match o.anchor {
            Anchor::Master(key, pages) if key == at.key => Some((pages, o.id)),
            _ => None,
        })
        .collect();
    let mut kinds = vec![(MarginPages::Default, w::HeaderKind::Default)];
    if at.section.first_page_different {
        kinds.push((MarginPages::First, w::HeaderKind::First));
    }
    // Different left and right pages is a setting of the whole document
    // in Word: when one section has them, the others name their one
    // header for the even pages too.
    if exporter.out.settings.even_and_odd_headers {
        let pages = if at.section.left_right_different {
            MarginPages::Left
        } else {
            MarginPages::Default
        };
        kinds.push((pages, w::HeaderKind::Even));
    }
    for (pages, kind) in kinds {
        let objects: Vec<NodeId> = masters
            .iter()
            .filter(|(p, _)| *p == pages)
            .map(|(_, id)| *id)
            .collect();
        // Every section names all its headers and footers, empty when
        // they are off, since Word shows those of the section before for
        // one it does not name.
        {
            let place = MarginPlace::new(MarginKind::Header, pages);
            let mut blocks = if setup.headers {
                margin(exporter, &fields, place, width)
            } else {
                Vec::new()
            };
            // The objects of the master of the pages go behind the text,
            // from the header, as Word keeps them on every page.
            if !objects.is_empty() {
                let mut line = Line::new();
                for id in objects {
                    exporter.drawing(id, &mut line, false);
                }
                if blocks.is_empty() {
                    blocks.push(w::Block::Paragraph(w::Paragraph::default()));
                }
                if let Some(w::Block::Paragraph(p)) = blocks.first_mut() {
                    let mut content = line.top;
                    content.append(&mut p.content);
                    p.content = content;
                }
            }
            exporter.out.headers.push(blocks);
            out.headers.push((kind, exporter.out.headers.len() - 1));
        }
        {
            let place = MarginPlace::new(MarginKind::Footer, pages);
            let blocks = if setup.footers {
                margin(exporter, &fields, place, width)
            } else {
                Vec::new()
            };
            exporter.out.footers.push(blocks);
            out.footers.push((kind, exporter.out.footers.len() - 1));
        }
    }
    out
}

fn export(document: &Document, extras: &DocxExtras) -> w::WordDocument {
    let styles = document.styles();
    let settings = document.text_settings();
    let mut exporter = Exporter {
        document,
        extras,
        out: w::WordDocument::default(),
        style_ids: HashMap::new(),
        list_nums: HashMap::new(),
        list_abstract: HashMap::new(),
        overrides: HashMap::new(),
        next_revision: 0,
        comment_ids: HashMap::new(),
        highlights: HashSet::new(),
        note_ids: HashMap::new(),
        next_bookmark: 0,
        page_marks: HashMap::new(),
        bookmark_names: HashMap::new(),
        bookmark_words: HashSet::new(),
        bookmark_next: 1,
        bookmarks_started: HashSet::new(),
        anchored: HashMap::new(),
        object_comments: HashMap::new(),
        cell_comments: HashMap::new(),
        order: 0,
    };

    // Styles, named once each.
    let default = styles.default_paragraph();
    let mut taken: HashSet<String> = HashSet::new();
    for style in styles.iter() {
        if matches!(style, Style::List(_)) {
            continue;
        }
        let base = if style.id() == default {
            "Normal".to_owned()
        } else {
            style_id(style.name())
        };
        let mut id = base.clone();
        let mut n = 2;
        while taken.contains(&id) || (style.id() != default && id == "Normal") {
            id = format!("{base}{n}");
            n += 1;
        }
        taken.insert(id.clone());
        exporter.style_ids.insert(style.id(), id);
    }
    let blank = CharFormat::default();
    exporter.out.defaults = (
        run_props(&CharAttrs::from(blank.clone()), &blank),
        para_props(
            &ParaAttrs::from(ParaFormat::default()).without_structure(),
            12.0,
            false,
        ),
    );
    exporter.out.defaults.1.tabs.clear();
    for style in styles.iter() {
        let Some(id) = exporter.style_ids.get(&style.id()).cloned() else {
            continue;
        };
        let parent = |p: Option<StyleId>| p.and_then(|p| exporter.style_ids.get(&p).cloned());
        match style {
            Style::Paragraph(p) => {
                let resolved = styles.printed_character(p.id);
                let format = styles.resolve_paragraph(p.id, &ParaAttrs::default());
                exporter.out.styles.push(w::Style {
                    id,
                    name: style_name(&p.name),
                    kind: w::StyleKind::Paragraph,
                    based_on: parent(p.parent),
                    next: parent(p.next),
                    default: p.id == default,
                    paragraph: para_props(
                        &p.paragraph.without_structure().with_sides_of(&format),
                        resolved.font_size.to_pt(),
                        format.direction.is_rtl(),
                    ),
                    run: run_props(&p.character.without_field(), &resolved),
                });
            }
            Style::Character(c) => {
                let resolved = styles.resolve_character(default, Some(c.id), &CharAttrs::default());
                exporter.out.styles.push(w::Style {
                    id,
                    name: c.name.to_string(),
                    kind: w::StyleKind::Character,
                    based_on: parent(c.parent),
                    next: None,
                    default: false,
                    paragraph: w::ParaProps::default(),
                    run: run_props(&c.character.without_field(), &resolved),
                });
            }
            Style::List(_) => {}
        }
    }

    // Comments and their replies, each with an identifier of Word.
    let mut next_comment = 0u32;
    for comment in document.comments().iter() {
        if comment.is_highlight() {
            exporter.highlights.insert(comment.id);
            continue;
        }
        next_comment += 1;
        let id = next_comment;
        let mut ids = vec![id];
        exporter.out.comments.push(w::Comment {
            id,
            author: comment.author.to_string(),
            initials: initials(&comment.author),
            date: comment.date.as_deref().map(str::to_owned),
            content: comment_paragraphs(&comment.text),
            parent: None,
        });
        for reply in comment.replies.iter() {
            next_comment += 1;
            ids.push(next_comment);
            exporter.out.comments.push(w::Comment {
                id: next_comment,
                author: reply.author.to_string(),
                initials: initials(&reply.author),
                date: reply.date.as_deref().map(str::to_owned),
                content: comment_paragraphs(&reply.text),
                parent: Some(id),
            });
        }
        exporter.comment_ids.insert(comment.id, ids);
    }
    for (comment, object) in document.object_comments() {
        exporter
            .object_comments
            .entry(object)
            .or_default()
            .push(comment);
    }
    for cell in document.cell_comments() {
        exporter
            .cell_comments
            .entry((cell.table, cell.row, cell.col))
            .or_default()
            .push(cell.id);
    }

    // The paragraphs that the entries of a table of contents give the page
    // of, which get bookmarks of their own.
    for paragraph in document.body().iter() {
        for run in paragraph.runs() {
            if let Some(Some(Field::PageOf { paragraph })) = &run.attrs.field {
                let n = exporter.page_marks.len() + 1;
                exporter
                    .page_marks
                    .entry(*paragraph)
                    .or_insert_with(|| format!("_Toc{n:08}"));
            }
        }
    }

    // The objects that float, by the paragraph they are anchored to.
    let first = document.body().iter().next().map(Paragraph::id);
    for object in document.objects().iter() {
        let paragraph = match object.anchor {
            Anchor::Paragraph(p, _) => Some(p),
            Anchor::Page(page) => extras.page_starts.get(page as usize).copied().or(first),
            _ => None,
        };
        if let Some(p) = paragraph {
            exporter.anchored.entry(p).or_default().push(object.id);
        }
    }

    // The body, by sections: Word ends each with its last paragraph.
    let setup = *document.page_setup();
    let mut at = SectionStartAt {
        key: None,
        section: setup.section,
        layout: setup.layout,
        new_section: true,
    };
    exporter.out.settings.even_and_odd_headers = setup.section.left_right_different
        || document.body().iter().any(|p| {
            matches!(
                p.attrs().start.as_ref().and_then(|s| s.as_deref()),
                Some(Start::Section(s, _)) if s.left_right_different
            )
        });
    let mut current = section(&mut exporter, &at, true);
    let mut open = Open::default();
    let mut blocks: Vec<w::Block> = Vec::new();
    for (index, paragraph) in document.body().iter().enumerate() {
        let start = paragraph.attrs().start.clone().flatten();
        if index > 0
            && let Some(start) = start.as_deref()
        {
            if !matches!(blocks.last(), Some(w::Block::Paragraph(_))) {
                blocks.push(w::Block::Paragraph(w::Paragraph::default()));
            }
            at = match start {
                Start::Section(s, l) => SectionStartAt {
                    key: Some(paragraph.id()),
                    section: *s,
                    layout: *l,
                    new_section: true,
                },
                Start::Layout(l) => SectionStartAt {
                    layout: *l,
                    new_section: false,
                    ..at
                },
            };
            let next = section(&mut exporter, &at, false);
            if let Some(w::Block::Paragraph(last)) = blocks.last_mut() {
                last.section = Some(std::mem::replace(&mut current, next));
            }
        }
        let (p, tables) = exporter.paragraph(paragraph, Story::Body, &mut open);
        // A paragraph that holds only its tables is their place: it goes
        // with them, so that the table comes back where it was (W170).
        // Two tables of Word with no paragraph between them are one, so
        // the paragraph stays when a table comes just before it.
        let only_tables = !tables.is_empty()
            && matches!(blocks.last(), None | Some(w::Block::Paragraph(_)))
            && p.content.is_empty()
            && p.mark_change.is_none()
            && p.props.page_break_before != Some(true);
        if !only_tables {
            blocks.push(w::Block::Paragraph(p));
        }
        for id in tables {
            if let Some(t) = table(&mut exporter, id) {
                blocks.push(w::Block::Table(t));
            }
        }
    }
    exporter.close_open(&mut open, &mut blocks);
    // Word ends a text with a paragraph.
    if !matches!(blocks.last(), Some(w::Block::Paragraph(_))) {
        blocks.push(w::Block::Paragraph(w::Paragraph::default()));
    }
    exporter.out.body = blocks;
    exporter.out.section = current;

    exporter.out.settings = w::Settings {
        default_tab_stop: utwips(
            styles
                .resolve_paragraph(default, &ParaAttrs::default())
                .default_tab_interval,
        )
        .max(1),
        mirror_margins: setup.facing_pages,
        track_revisions: settings.tracking == desk_model::Tracking::On,
        auto_hyphenation: settings.hyphenation,
        footnotes: note_props(settings.notes.format, settings.notes.numbering),
        endnotes: note_props(settings.notes.format, settings.notes.numbering),
        endnotes_per_section: settings.notes.kind == NoteKind::SectionEndnotes,
        ..exporter.out.settings
    };
    let metadata = document.metadata();
    exporter.out.properties = w::CoreProperties {
        title: metadata.title.clone(),
        creator: metadata.author.clone(),
        description: metadata.comments.clone(),
        keywords: metadata.keywords.clone(),
    };
    exporter.out
}

fn note_props(format: NoteFormat, numbering: NoteNumbering) -> w::NoteProps {
    w::NoteProps {
        format: match format {
            NoteFormat::Arabic => w::NumFormat::Decimal,
            NoteFormat::Roman => w::NumFormat::LowerRoman,
            NoteFormat::Symbols => w::NumFormat::Chicago,
        },
        restart: match numbering {
            NoteNumbering::Continuous => w::NoteRestart::Continuous,
            NoteNumbering::Page => w::NoteRestart::EachPage,
            NoteNumbering::Section => w::NoteRestart::EachSection,
        },
    }
}

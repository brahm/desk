// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: MPL-2.0

//! The content of a WordprocessingML document, as ECMA-376 (Office Open
//! XML, 5th edition, part 1, Transitional) names it: the body, its
//! styles, lists, sections, headers and footers, notes, comments and the
//! pictures it shows.
//!
//! Lengths are in the units of the format: twips (a twentieth of a
//! point) for the page and the paragraph, half points for the size of
//! text, eighths of a point for borders and EMU (12 700 to a point) for
//! drawings.

use crate::chart::Chart;

/// A color as six hexadecimal digits, red, green and blue.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Rgb(pub u8, pub u8, pub u8);

impl Rgb {
    /// The color as Word writes it, as `1F2E3D`.
    pub fn hex(self) -> String {
        format!("{:02X}{:02X}{:02X}", self.0, self.1, self.2)
    }
}

/// A Word document.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct WordDocument {
    /// The body, in order. A paragraph with a section ends one.
    pub body: Vec<Block>,
    /// The section that ends the body, the last of the document.
    pub section: Section,
    /// The defaults of every style: the formatting of text and of
    /// paragraphs that no style sets.
    pub defaults: (RunProps, ParaProps),
    /// The styles.
    pub styles: Vec<Style>,
    /// The definitions of lists, each the numbering of `nums` that names
    /// it by its place, from 0.
    pub abstract_nums: Vec<AbstractNum>,
    /// The lists that paragraphs name, from 1: `num_id` is the place in
    /// this list plus one.
    pub nums: Vec<Num>,
    /// The headers, which sections name by their place.
    pub headers: Vec<Vec<Block>>,
    /// The footers, which sections name by their place.
    pub footers: Vec<Vec<Block>>,
    /// The footnotes, whose identifiers start at 1.
    pub footnotes: Vec<Note>,
    /// The endnotes, whose identifiers start at 1.
    pub endnotes: Vec<Note>,
    /// The comments, replies among them.
    pub comments: Vec<Comment>,
    /// The pictures that drawings show, by their place.
    pub media: Vec<Media>,
    /// The charts that drawings show, by their place.
    pub charts: Vec<Chart>,
    /// The settings of the document.
    pub settings: Settings,
    /// The title, author and other properties of the package.
    pub properties: CoreProperties,
}

/// The settings of a document (`settings.xml`).
#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    /// The distance between default tab stops, in twips.
    pub default_tab_stop: u32,
    /// Whether left and right pages have headers and footers of their own.
    pub even_and_odd_headers: bool,
    /// Whether left and right pages mirror their margins.
    pub mirror_margins: bool,
    /// Whether changes are tracked as the document is edited.
    pub track_revisions: bool,
    /// How footnotes are numbered.
    pub footnotes: NoteProps,
    /// How endnotes are numbered, and where they go.
    pub endnotes: NoteProps,
    /// Whether endnotes go at the end of each section, not of the document.
    pub endnotes_per_section: bool,
    /// Whether words may be hyphenated at the end of lines.
    pub auto_hyphenation: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            default_tab_stop: 720,
            even_and_odd_headers: false,
            mirror_margins: false,
            track_revisions: false,
            footnotes: NoteProps::default(),
            endnotes: NoteProps {
                format: NumFormat::LowerRoman,
                ..NoteProps::default()
            },
            endnotes_per_section: false,
            auto_hyphenation: false,
        }
    }
}

/// How notes are numbered.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NoteProps {
    /// How their numbers are written.
    pub format: NumFormat,
    /// Where their numbers start again.
    pub restart: NoteRestart,
}

impl Default for NoteProps {
    fn default() -> Self {
        Self {
            format: NumFormat::Decimal,
            restart: NoteRestart::Continuous,
        }
    }
}

/// Where the numbers of notes start again.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum NoteRestart {
    /// Never.
    #[default]
    Continuous,
    /// At each section.
    EachSection,
    /// At each page.
    EachPage,
}

/// The properties of the package (`docProps/core.xml`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CoreProperties {
    /// The title.
    pub title: String,
    /// The author.
    pub creator: String,
    /// What the document is about.
    pub description: String,
    /// Keywords, which Word shows as tags.
    pub keywords: Vec<String>,
}

/// A paragraph or a table.
#[derive(Clone, Debug, PartialEq)]
#[expect(
    clippy::large_enum_variant,
    reason = "nearly every block is a paragraph, which a box would only add an allocation to"
)]
pub enum Block {
    /// A paragraph.
    Paragraph(Paragraph),
    /// A table.
    Table(Table),
}

/// A paragraph.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Paragraph {
    /// Its formatting.
    pub props: ParaProps,
    /// The formatting of the mark that ends it.
    pub mark: RunProps,
    /// The tracked change that inserted or deleted the mark that ends it,
    /// which joins it to the next paragraph when it is undone.
    pub mark_change: Option<(Revision, bool)>,
    /// What it holds.
    pub content: Vec<Inline>,
    /// The section that ends with it, when one does.
    pub section: Option<Section>,
}

/// What a paragraph holds.
#[derive(Clone, Debug, PartialEq)]
#[expect(
    clippy::large_enum_variant,
    reason = "nearly everything in a paragraph is a run, which a box would only add an allocation to"
)]
pub enum Inline {
    /// Text with one formatting.
    Run(Run),
    /// A link, to a page of the web or another file, or a bookmark of the
    /// document.
    Hyperlink {
        /// Where it goes.
        target: LinkTarget,
        /// What shows.
        content: Vec<Inline>,
    },
    /// Text that a tracked change inserted.
    Inserted {
        /// The change.
        change: Revision,
        /// The text.
        content: Vec<Inline>,
    },
    /// Text that a tracked change deleted, which stays until the deletion
    /// is accepted.
    Deleted {
        /// The change.
        change: Revision,
        /// The text.
        content: Vec<Inline>,
    },
    /// Where a bookmark starts.
    BookmarkStart {
        /// The identifier, which its end names.
        id: u32,
        /// The name, which links name.
        name: String,
    },
    /// Where a bookmark ends.
    BookmarkEnd {
        /// The identifier.
        id: u32,
    },
    /// Where the text of a comment starts.
    CommentStart(u32),
    /// Where the text of a comment ends.
    CommentEnd(u32),
    /// A field, as the page number, with the text it shows.
    Field {
        /// The instruction, as `PAGE`.
        instruction: String,
        /// The text it shows until it is updated.
        shown: Vec<Run>,
    },
}

/// Where a link goes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LinkTarget {
    /// Out of the document: an address of the web, of mail or a file.
    External(String),
    /// A bookmark of the document, by its name.
    Bookmark(String),
}

/// A tracked change: who made it and when.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Revision {
    /// The identifier, unique in the document.
    pub id: u32,
    /// Who made it.
    pub author: String,
    /// When, as ISO 8601, if it is known.
    pub date: Option<String>,
}

/// Text with one formatting.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Run {
    /// The formatting.
    pub props: RunProps,
    /// What it holds.
    pub content: Vec<RunContent>,
    /// The formatting the text had before a tracked change of it.
    pub former: Option<(Revision, RunProps)>,
    /// The reading over the text, its phonetic guide: the text of the
    /// `w:rt` of the `w:ruby` whose base the run is in. Next runs with
    /// the same reading share one `w:ruby`.
    pub ruby: Option<String>,
}

impl Run {
    /// A run of text with a formatting.
    pub fn text(props: RunProps, text: &str) -> Self {
        Self {
            props,
            content: vec![RunContent::Text(text.to_owned())],
            former: None,
            ruby: None,
        }
    }
}

/// What a run holds.
#[derive(Clone, Debug, PartialEq)]
pub enum RunContent {
    /// Text.
    Text(String),
    /// A tab.
    Tab,
    /// A break of the line, the column or the page.
    Break(BreakKind),
    /// Where the body refers to a footnote, by its identifier.
    FootnoteReference(u32),
    /// Where the body refers to an endnote, by its identifier.
    EndnoteReference(u32),
    /// The number of the note, at the start of its text.
    NoteNumber,
    /// The mark of a comment, at the end of its text.
    CommentReference(u32),
    /// A picture.
    Drawing(Drawing),
}

/// A break in a run.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BreakKind {
    /// To the next line.
    Line,
    /// To the next column.
    Column,
    /// To the next page.
    Page,
}

/// A picture, a shape or a text box, in the text or floating on the page.
#[derive(Clone, Debug, PartialEq)]
pub struct Drawing {
    /// What it shows.
    pub content: DrawingContent,
    /// Its size, in EMU.
    pub size: (i64, i64),
    /// Its name.
    pub name: String,
    /// What it shows, for those who cannot see it.
    pub description: String,
    /// How it is placed: in the line, or floating.
    pub placement: Placement,
}

/// What a drawing shows.
#[derive(Clone, Debug, PartialEq)]
pub enum DrawingContent {
    /// A picture.
    Picture {
        /// Its place in [`WordDocument::media`].
        media: usize,
        /// The name that Word gives to the picture, which is that of the file
        /// it came from, or one like `Picture 1`.
        name: Option<String>,
    },
    /// A shape of DrawingML or a text box, `wps:wsp` (W170, W172).
    Shape(Box<Shape>),
    /// A chart, by its place in [`WordDocument::charts`].
    Chart(usize),
}

/// A shape of Word, or a text box, which is a shape that holds text.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Shape {
    /// Its preset geometry, as `rect`, `ellipse` or `star5`; empty for a
    /// geometry of its own (`a:custGeom`), which is not read.
    pub geometry: String,
    /// The adjustments of the preset, by name, as `adj` with the inner
    /// radius of a star or the corners of a rounded rectangle.
    pub adjust: Vec<(String, i64)>,
    /// Whether it is a text box (`txBox`) rather than a shape.
    pub text_box: bool,
    /// Its solid fill; none when it is not filled.
    pub fill: Option<Rgb>,
    /// Its outline: the color and the width in EMU; none without one.
    pub line: Option<(Rgb, i64)>,
    /// Its rotation, clockwise, in 60 000ths of a degree.
    pub rotation: i64,
    /// Whether it is flipped left to right.
    pub flip_horizontal: bool,
    /// Whether it is flipped upside down.
    pub flip_vertical: bool,
    /// The room between its edge and its text, in EMU: left, top, right
    /// and bottom.
    pub insets: (i64, i64, i64, i64),
    /// Where its text sits from top to bottom.
    pub anchor: TextAnchor,
    /// Whether its lines run from top to bottom, from the right to the left.
    pub vertical: bool,
    /// Its text; empty when it has none.
    pub text: Vec<Block>,
}

/// Where the text of a shape sits from top to bottom.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TextAnchor {
    /// At the top.
    #[default]
    Top,
    /// In the middle.
    Middle,
    /// At the bottom.
    Bottom,
}

/// The insets of the text of a shape that Word gives when it names none:
/// a tenth of an inch at the sides, a twentieth above and below.
pub const DEFAULT_INSETS: (i64, i64, i64, i64) = (91_440, 45_720, 91_440, 45_720);

/// How a drawing is placed.
#[derive(Clone, Debug, PartialEq)]
pub enum Placement {
    /// In the line of the text, as a character.
    Inline,
    /// Floating, from a corner of the page or of the paragraph.
    Anchored {
        /// From what its offset is measured.
        from: AnchorFrom,
        /// Its offset, in EMU, from the left and the top.
        offset: (i64, i64),
        /// How the text goes around it.
        wrap: WrapKind,
        /// Whether it is behind the text.
        behind: bool,
        /// Its place in the order of drawings, the front ones higher.
        order: u32,
        /// The room between it and the text around it, in EMU.
        distance: i64,
    },
}

/// From where a floating drawing is placed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AnchorFrom {
    /// The corner of the page.
    Page,
    /// The left of the page and the top of the paragraph.
    Paragraph,
    /// The left of the page and the top of the line that its place in the
    /// text is in.
    Line,
}

/// How the text goes around a floating drawing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WrapKind {
    /// Around its box, on both sides.
    Square,
    /// Around its box, on the side with more room.
    Largest,
    /// Around its box, on its left.
    Left,
    /// Around its box, on its right.
    Right,
    /// Above and below it, none beside it.
    TopAndBottom,
    /// Not at all: it is over or behind the text.
    None,
}

/// A picture the document holds.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Media {
    /// The extension of its part, as `png`.
    pub extension: &'static str,
    /// Its media type, as `image/png`.
    pub content_type: &'static str,
    /// The file.
    pub data: std::sync::Arc<[u8]>,
}

/// The formatting of text. `None` leaves an attribute to the style.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RunProps {
    /// The character style, by its identifier.
    pub style: Option<String>,
    /// The font.
    pub font: Option<String>,
    /// The size, in half points.
    pub size: Option<u32>,
    /// Bold.
    pub bold: Option<bool>,
    /// Italic.
    pub italic: Option<bool>,
    /// The underline.
    pub underline: Option<Underline>,
    /// The color of the underline, none for that of the text.
    pub underline_color: Option<Rgb>,
    /// A line through.
    pub strike: Option<bool>,
    /// Two lines through.
    pub double_strike: Option<bool>,
    /// The color.
    pub color: Option<Rgb>,
    /// A color behind the text.
    pub shading: Option<Rgb>,
    /// Marked with the yellow of the highlighter.
    pub highlight: bool,
    /// Superscript or subscript.
    pub vertical: Option<VerticalAlign>,
    /// How far the text is raised, lowered when negative, in half points.
    pub position: Option<i32>,
    /// All capitals.
    pub caps: Option<bool>,
    /// Small capitals.
    pub small_caps: Option<bool>,
    /// The space added between letters, in twips.
    pub spacing: Option<i32>,
    /// Drawn as an outline: a fine line around empty letters.
    pub outline: Option<bool>,
    /// `w14:textOutline`: a line of its own around the letters, or none.
    pub text_line: Option<Option<TextLine>>,
    /// `w14:textFill`: the color inside the letters, or none for empty ones.
    pub text_fill: Option<Option<Rgb>>,
    /// With a shadow.
    pub shadow: Option<bool>,
    /// The language, as `pt-BR`.
    pub language: Option<String>,
    /// `w:em`: an emphasis mark, as `dot`, `comma`, `circle`,
    /// `underDot` or `none`.
    pub emphasis: Option<String>,
}

/// The line around the letters of a text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TextLine {
    /// Its color.
    pub color: Rgb,
    /// Its width, in EMU.
    pub width: u32,
    /// Its dashes.
    pub dash: TextDash,
}

/// The dashes of the line around letters.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextDash {
    /// None: a solid line.
    Solid,
    /// Short dashes.
    Dash,
    /// Long dashes.
    LongDash,
    /// Square dots.
    Dot,
    /// Round dots.
    RoundDot,
}

/// An underline.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Underline {
    /// None.
    None,
    /// One line.
    Single,
    /// Two lines.
    Double,
    /// A thick line.
    Thick,
    /// Dots.
    Dotted,
    /// Dashes.
    Dash,
    /// A wave.
    Wave,
}

/// Superscript or subscript.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VerticalAlign {
    /// Neither.
    Baseline,
    /// Superscript.
    Superscript,
    /// Subscript.
    Subscript,
}

/// The formatting of a paragraph. `None` leaves an attribute to the style.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ParaProps {
    /// The paragraph style, by its identifier.
    pub style: Option<String>,
    /// The list it is an item of, by `num_id`, and its level from 0; a
    /// `num_id` of 0 takes it out of the list of its style.
    pub numbering: Option<(u32, u8)>,
    /// The alignment. In a paragraph from right to left, left is its
    /// start, on the right, as Word reads it.
    pub alignment: Option<Justification>,
    /// `w:bidi`: from right to left.
    pub bidi: Option<bool>,
    /// The space before, in twips.
    pub space_before: Option<u32>,
    /// The space after, in twips.
    pub space_after: Option<u32>,
    /// The spacing of the lines.
    pub line: Option<LineSpacing>,
    /// The left indent, in twips: the indent at the start, on the right,
    /// in a paragraph from right to left.
    pub left: Option<i32>,
    /// The right indent, in twips: the indent at the end, on the left,
    /// in a paragraph from right to left.
    pub right: Option<i32>,
    /// The indent of the first line from the left one, in twips; negative
    /// for a hanging indent.
    pub first_line: Option<i32>,
    /// Kept on the page of the next paragraph.
    pub keep_next: Option<bool>,
    /// Kept on one page.
    pub keep_lines: Option<bool>,
    /// Starts a page.
    pub page_break_before: Option<bool>,
    /// No line alone at the top or the foot of a page.
    pub widow_control: Option<bool>,
    /// Not hyphenated.
    pub suppress_hyphens: Option<bool>,
    /// The tab stops.
    pub tabs: Vec<TabStop>,
    /// A color behind the paragraph.
    pub shading: Option<Rgb>,
    /// Its lines: above, below, left and right.
    pub borders: Option<ParaBorders>,
}

/// The alignment of a paragraph.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Justification {
    /// To the left.
    Left,
    /// In the middle.
    Center,
    /// To the right.
    Right,
    /// To both sides.
    Both,
}

/// The spacing of the lines of a paragraph.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LineSpacing {
    /// A multiple of single, in 240ths: 240 is single.
    Auto(u32),
    /// At least, in twips.
    AtLeast(u32),
    /// Exactly, in twips.
    Exact(u32),
}

/// A tab stop.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TabStop {
    /// Where, in twips from the left indent of the text.
    pub position: i32,
    /// How the text lines up there.
    pub kind: TabKind,
    /// What fills the room before it.
    pub leader: TabLeader,
}

/// How text lines up with a tab stop.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TabKind {
    /// Starts there.
    Left,
    /// Centred on it.
    Center,
    /// Ends there.
    Right,
    /// Its decimal point is there.
    Decimal,
}

/// What fills the room before a tab stop.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TabLeader {
    /// Nothing.
    None,
    /// Dots.
    Dot,
    /// Hyphens.
    Hyphen,
    /// A line.
    Underscore,
}

/// The lines of a paragraph.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ParaBorders {
    /// Above.
    pub top: Option<Border>,
    /// Below.
    pub bottom: Option<Border>,
    /// To the left.
    pub left: Option<Border>,
    /// To the right.
    pub right: Option<Border>,
}

/// A line of a border.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Border {
    /// How it is drawn.
    pub style: BorderStyle,
    /// Its width, in eighths of a point.
    pub size: u32,
    /// Its color.
    pub color: Rgb,
    /// The room between it and the text, in points.
    pub space: u32,
}

/// How a line of a border is drawn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BorderStyle {
    /// Solid.
    Single,
    /// In dashes.
    Dashed,
    /// In dots.
    Dotted,
    /// None.
    Nil,
}

/// A style.
#[derive(Clone, Debug, PartialEq)]
pub struct Style {
    /// The identifier, which paragraphs and runs name.
    pub id: String,
    /// The name shown.
    pub name: String,
    /// What it formats.
    pub kind: StyleKind,
    /// The style it is based on, by its identifier.
    pub based_on: Option<String>,
    /// The style of the paragraph after it.
    pub next: Option<String>,
    /// Whether it is the default of its kind.
    pub default: bool,
    /// The formatting of paragraphs.
    pub paragraph: ParaProps,
    /// The formatting of text.
    pub run: RunProps,
}

/// What a style formats.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StyleKind {
    /// Paragraphs.
    Paragraph,
    /// Text.
    Character,
}

/// The definition of a list: a level for each depth.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AbstractNum {
    /// Its name, as the list style of the program that made it.
    pub name: Option<String>,
    /// The levels, from the first.
    pub levels: Vec<Level>,
}

/// A level of a list.
#[derive(Clone, Debug, PartialEq)]
pub struct Level {
    /// The number of the first item.
    pub start: u32,
    /// How its numbers are written.
    pub format: NumFormat,
    /// The label, with `%1` for the number of the first level, `%2` for
    /// the second.
    pub text: String,
    /// What follows the label.
    pub suffix: LevelSuffix,
    /// Where the text of the item starts, in twips from the edge.
    pub left: i32,
    /// How far the label hangs to the left of the text, in twips.
    pub hanging: i32,
    /// The formatting of the label.
    pub run: RunProps,
}

/// How the numbers of a list or of notes are written.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NumFormat {
    /// 1, 2, 3.
    Decimal,
    /// I, II, III.
    UpperRoman,
    /// i, ii, iii.
    LowerRoman,
    /// A, B, C.
    UpperLetter,
    /// a, b, c.
    LowerLetter,
    /// A bullet: the label is its text.
    Bullet,
    /// No label.
    None,
    /// The symbols of notes: *, †, ‡.
    Chicago,
    /// ①, ②, ③.
    CircledDecimal,
    /// 一, 二, 三, in Chinese and Japanese.
    Counting,
    /// 壹, 贰, 叁.
    LegalSimplified,
    /// 壹, 貳, 參.
    LegalTraditional,
    /// 壱, 弐, 参.
    LegalJapanese,
    /// 甲, 乙, 丙.
    Stems,
    /// 子, 丑, 寅.
    Branches,
    /// ア, イ, ウ.
    Aiueo,
    /// イ, ロ, ハ.
    Iroha,
    /// 가, 나, 다.
    Ganada,
    /// ㄱ, ㄴ, ㄷ.
    Chosung,
    /// 일, 이, 삼.
    KoreanCounting,
}

impl NumFormat {
    /// The names of the formats in `w:numFmt`: the one written, then others
    /// that are read as it.
    const NAMES: [(Self, &[&str]); 20] = [
        (Self::Decimal, &["decimal"]),
        (Self::UpperRoman, &["upperRoman"]),
        (Self::LowerRoman, &["lowerRoman"]),
        (Self::UpperLetter, &["upperLetter"]),
        (Self::LowerLetter, &["lowerLetter"]),
        (Self::Bullet, &["bullet"]),
        (Self::None, &["none"]),
        (Self::Chicago, &["chicago"]),
        (
            Self::CircledDecimal,
            &[
                "decimalEnclosedCircle",
                "decimalEnclosedCircleChinese",
                "ideographEnclosedCircle",
            ],
        ),
        (
            Self::Counting,
            &[
                "chineseCountingThousand",
                "chineseCounting",
                "taiwaneseCounting",
                "taiwaneseCountingThousand",
                "japaneseCounting",
                "ideographDigital",
            ],
        ),
        (Self::LegalSimplified, &["chineseLegalSimplified"]),
        (Self::LegalTraditional, &["ideographLegalTraditional"]),
        (Self::LegalJapanese, &["japaneseLegal"]),
        (Self::Stems, &["ideographTraditional"]),
        (Self::Branches, &["ideographZodiac"]),
        (Self::Aiueo, &["aiueoFullWidth", "aiueo"]),
        (Self::Iroha, &["irohaFullWidth", "iroha"]),
        (Self::Ganada, &["ganada"]),
        (Self::Chosung, &["chosung"]),
        (Self::KoreanCounting, &["koreanCounting"]),
    ];

    /// The value of `w:numFmt`.
    pub fn name(self) -> &'static str {
        let found = Self::NAMES.iter().find(|(format, _)| *format == self);
        let names = found.map_or(&["decimal"][..], |(_, names)| names);
        names.first().copied().unwrap_or("decimal")
    }

    /// The format of a value of `w:numFmt`: 1, 2, 3 for one that is not
    /// known.
    pub fn from_name(name: &str) -> Self {
        let found = Self::NAMES.iter().find(|(_, names)| names.contains(&name));
        found.map_or(Self::Decimal, |(format, _)| *format)
    }
}

/// What follows the label of a list item.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LevelSuffix {
    /// A tab.
    Tab,
    /// A space.
    Space,
    /// Nothing.
    Nothing,
}

/// A list that paragraphs name: a definition, with the levels that start
/// at another number.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Num {
    /// The definition, by its place in [`WordDocument::abstract_nums`].
    pub abstract_num: usize,
    /// The levels whose numbers start again, at a number.
    pub restarts: Vec<(u8, u32)>,
    /// The levels that look otherwise than in the definition, which
    /// still count with the rest of the list.
    pub levels: Vec<(u8, Level)>,
}

/// A section: its pages and their headers and footers.
#[derive(Clone, Debug, PartialEq)]
pub struct Section {
    /// The width and height of the page, in twips.
    pub page: (u32, u32),
    /// Whether the page is turned on its side.
    pub landscape: bool,
    /// The margins, in twips: top, right, bottom and left.
    pub margins: (i32, u32, i32, u32),
    /// The distances of the header and the footer from the edge, in twips.
    pub header_footer: (u32, u32),
    /// The number of columns and the room between them, in twips.
    pub columns: (u32, u32),
    /// Where it starts.
    pub start: SectionStart,
    /// Whether its first page has a header and footer of its own.
    pub title_page: bool,
    /// The headers, by the pages they are for and their place in
    /// [`WordDocument::headers`].
    pub headers: Vec<(HeaderKind, usize)>,
    /// The footers, as the headers.
    pub footers: Vec<(HeaderKind, usize)>,
    /// The number of its first page, when it starts again.
    pub first_number: Option<u32>,
    /// How its page numbers are written.
    pub number_format: NumFormat,
    /// Whether its text runs from top to bottom, its lines from right to
    /// left: `w:textDirection` of `tbRl` (W071).
    pub vertical: bool,
    /// `w:bidi`: its first column is at the right.
    pub bidi: bool,
}

impl Default for Section {
    fn default() -> Self {
        Self {
            page: (12_240, 15_840),
            landscape: false,
            margins: (1440, 1440, 1440, 1440),
            header_footer: (720, 720),
            columns: (1, 720),
            start: SectionStart::NextPage,
            title_page: false,
            headers: Vec::new(),
            footers: Vec::new(),
            first_number: None,
            number_format: NumFormat::Decimal,
            vertical: false,
            bidi: false,
        }
    }
}

/// Where a section starts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SectionStart {
    /// On the next page.
    NextPage,
    /// On the same page.
    Continuous,
    /// On the next page with an even number.
    EvenPage,
    /// On the next page with an odd number.
    OddPage,
}

/// The pages a header or footer is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HeaderKind {
    /// Every page that has no other.
    Default,
    /// The first page of the section.
    First,
    /// The pages with an even number.
    Even,
}

/// A footnote or an endnote.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Note {
    /// The identifier, from 1, which the reference names.
    pub id: u32,
    /// The text.
    pub content: Vec<Block>,
}

/// A comment.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Comment {
    /// The identifier, which the marks of its text name.
    pub id: u32,
    /// Who wrote it.
    pub author: String,
    /// Their initials.
    pub initials: String,
    /// When, as ISO 8601, if it is known.
    pub date: Option<String>,
    /// The text.
    pub content: Vec<Paragraph>,
    /// The comment it replies to, by its identifier.
    pub parent: Option<u32>,
}

/// A table.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Table {
    /// The widths of its columns, in twips.
    pub grid: Vec<u32>,
    /// The rows.
    pub rows: Vec<Row>,
    /// How far it is from the left indent, in twips.
    pub indent: i32,
    /// Its alignment on the page.
    pub alignment: Option<Justification>,
    /// `w:bidiVisual`: its columns go from right to left.
    pub bidi_visual: bool,
}

/// A row of a table.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Row {
    /// Its least height, in twips.
    pub height: Option<u32>,
    /// `w:hRule` of its height: whether it is that height and no more, and
    /// cuts the text that does not fit.
    pub exact: bool,
    /// Whether it repeats at the top of each page.
    pub header: bool,
    /// The cells.
    pub cells: Vec<Cell>,
}

/// A cell of a table.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Cell {
    /// Its width, in twips.
    pub width: u32,
    /// How many columns of the grid it takes.
    pub span: u32,
    /// Whether it is merged with the cell above (`Some(false)`), or starts
    /// cells merged with those below (`Some(true)`).
    pub vertical_merge: Option<bool>,
    /// A color behind it.
    pub shading: Option<Rgb>,
    /// Its lines: above, below, left and right.
    pub borders: ParaBorders,
    /// Where its text is, top to bottom.
    pub vertical_align: Option<CellAlign>,
    /// The room between its lines and its text, in twentieths of a point:
    /// that of its sides on average.
    pub margin: Option<u32>,
    /// What it holds; at least one paragraph.
    pub content: Vec<Block>,
}

/// Where the text of a cell is, top to bottom.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CellAlign {
    /// At the top.
    Top,
    /// In the middle.
    Center,
    /// At the bottom.
    Bottom,
}

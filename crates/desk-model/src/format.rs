// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Character and paragraph formatting.
//!
//! Formatting comes in two forms. The attribute sets ([`CharAttrs`] and
//! [`ParaAttrs`]) have every field optional: a style or a run of text sets
//! only what it changes, and the rest is inherited. The resolved formats
//! ([`CharFormat`] and [`ParaFormat`]) have every field set, and are what
//! layout and drawing read.

use std::sync::Arc;

use crate::Rgba;
use crate::header::Field;
use crate::list::ListLevel;
use crate::object::Fill;
use crate::section::Start;
use crate::style::StyleId;
use crate::units::Length;

/// Declares an attribute set with optional fields and its resolved format,
/// with the same fields always set.
macro_rules! formatting {
    (
        $(#[$attrs_meta:meta])*
        attrs $attrs:ident;
        $(#[$format_meta:meta])*
        format $format:ident;
        fields {
            $(
                $(#[$field_meta:meta])*
                $field:ident: $ty:ty = $default:expr,
            )*
        }
    ) => {
        $(#[$attrs_meta])*
        #[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
        pub struct $attrs {
            $(
                $(#[$field_meta])*
                pub $field: Option<$ty>,
            )*
        }

        $(#[$format_meta])*
        #[derive(Clone, Debug, PartialEq, Eq, Hash)]
        pub struct $format {
            $(
                $(#[$field_meta])*
                pub $field: $ty,
            )*
        }

        impl Default for $format {
            fn default() -> Self {
                Self {
                    $($field: $default,)*
                }
            }
        }

        impl From<$format> for $attrs {
            /// Every attribute set, to the value it has in the format.
            fn from(format: $format) -> Self {
                Self {
                    $($field: Some(format.$field),)*
                }
            }
        }

        impl $attrs {
            /// Whether no attribute is set.
            pub fn is_empty(&self) -> bool {
                true $(&& self.$field.is_none())*
            }

            /// Sets every attribute that `other` sets, keeping the others.
            pub fn merge(&mut self, other: &Self) {
                $(
                    if let Some(value) = &other.$field {
                        self.$field = Some(value.clone());
                    }
                )*
            }

            /// The attributes that are set to a value other than the one
            /// they have in `base`.
            pub fn difference(&self, base: &$format) -> Self {
                Self {
                    $($field: self.$field.clone().filter(|value| *value != base.$field),)*
                }
            }

            /// The attributes without those that `other` sets to the same
            /// value.
            pub fn without(&self, other: &Self) -> Self {
                Self {
                    $($field: self.$field.clone().filter(|v| other.$field.as_ref() != Some(v)),)*
                }
            }

            /// The attributes with those that `other` sets and these do not,
            /// as they are in `base`.
            pub(crate) fn filled(&self, other: &Self, base: &$format) -> Self {
                Self {
                    $(
                        $field: self.$field.clone().or_else(|| {
                            other.$field.is_some().then(|| base.$field.clone())
                        }),
                    )*
                }
            }

            /// Clears every attribute that `other` sets.
            pub fn remove(&mut self, other: &Self) {
                $(
                    if other.$field.is_some() {
                        self.$field = None;
                    }
                )*
            }

            /// Writes the attributes that are set over a resolved format.
            pub fn apply_to(&self, format: &mut $format) {
                $(
                    if let Some(value) = &self.$field {
                        format.$field = value.clone();
                    }
                )*
            }
        }
    };
}

/// The style of an underline or a strikethrough (FMT-01, FMT-02).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum LineStyle {
    /// No line.
    #[default]
    None,
    /// One line.
    Single,
    /// Two lines.
    Double,
}

/// The color of a line drawn with the text, such as a strikethrough.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum LineColor {
    /// The color of the text.
    #[default]
    Text,
    /// A color of its own (FMT-02).
    Custom(Rgba),
}

/// The vertical position of the text (FMT-06).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Baseline {
    /// On the baseline.
    #[default]
    Normal,
    /// Raised, in a smaller font.
    Superscript,
    /// Lowered, in a smaller font.
    Subscript,
}

/// A change of case applied when the text is drawn (FMT-07).
///
/// The text keeps the case it was typed in, as in Pages.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Capitalization {
    /// The text as typed.
    #[default]
    None,
    /// Every letter in upper case.
    AllCaps,
    /// Lower-case letters drawn as small capitals.
    SmallCaps,
    /// The first letter of each word in upper case but for the short
    /// words that join others, as Title Case of Pages 15.4 does (FMT-07).
    Title,
    /// The first letter of every word in upper case: Start Case of Pages
    /// 15.4 (W054).
    Start,
}

/// A language, as a BCP 47 tag such as `pt-BR` (FMT-22).
///
/// It chooses the dictionaries for spelling and hyphenation, and the rules
/// for line breaking.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Language(Arc<str>);

impl Language {
    /// Makes a language from a BCP 47 tag.
    pub fn new(tag: &str) -> Self {
        Self(tag.into())
    }

    /// The undetermined language, `und`, used when nothing sets one.
    pub fn undetermined() -> Self {
        Self::new("und")
    }

    /// The BCP 47 tag.
    pub fn tag(&self) -> &str {
        &self.0
    }
}

/// The weight of a font, from 100 (thin) to 900 (black), as in ODF and
/// CSS (FMT-01, INT-15). Bold is 700, and the weights from 600 up read as
/// bold.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct FontWeight(u16);

impl FontWeight {
    /// The thinnest weight.
    pub const THIN: Self = Self(100);
    /// Light.
    pub const LIGHT: Self = Self(300);
    /// The regular weight.
    pub const NORMAL: Self = Self(400);
    /// Medium.
    pub const MEDIUM: Self = Self(500);
    /// Bold.
    pub const BOLD: Self = Self(700);
    /// The heaviest weight.
    pub const BLACK: Self = Self(900);

    /// A weight, kept between 100 and 900.
    pub fn new(weight: u16) -> Self {
        Self(weight.clamp(100, 900))
    }

    /// The weight as a number.
    pub fn value(self) -> u16 {
        self.0
    }

    /// Whether the weight reads as bold.
    pub fn is_bold(self) -> bool {
        self.0 >= 600
    }

    /// This weight made bold, or no longer bold: a light face turned
    /// bold is bold, a black face stays black, and a bold face no longer
    /// bold is regular.
    pub fn with_bold(self, bold: bool) -> Self {
        match (bold, self.is_bold()) {
            (true, false) => Self::BOLD,
            (false, true) => Self::NORMAL,
            _ => self,
        }
    }
}

impl Default for FontWeight {
    fn default() -> Self {
        Self::NORMAL
    }
}

/// Which ligatures join letters (FMT-09).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Ligatures {
    /// The ligatures the font makes by default, as fi and fl.
    #[default]
    Default,
    /// No ligatures.
    None,
    /// Every ligature of the font, the rare ones included.
    All,
}

/// A shadow under text (FMT-03).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Shadow {
    /// The direction the shadow falls in, in degrees counterclockwise
    /// from the right, as Pages measures it: 315 falls down and right.
    pub angle: i32,
    /// How far the shadow falls from the text.
    pub offset: Length,
    /// The radius of the blur.
    pub blur: Length,
    /// The opacity, in percent.
    pub opacity: u8,
    /// The color.
    pub color: Rgba,
}

impl Shadow {
    /// How far the shadow moves right and down, in points.
    pub fn displacement(&self) -> (f64, f64) {
        let angle = f64::from(self.angle).to_radians();
        let offset = self.offset.to_pt();
        (offset * angle.cos(), -offset * angle.sin())
    }
}

impl Default for Shadow {
    /// The shadow that the Fonts window turns on in Pages.
    fn default() -> Self {
        Self {
            angle: 315,
            offset: Length::from_points(4),
            blur: Length::from_points(4),
            opacity: 75,
            color: Rgba::BLACK,
        }
    }
}

/// The line around the letters of outlined text (FMT-04, PS-1398).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct TextOutline {
    /// How the line is drawn.
    pub style: BorderStyle,
    /// Its color: that of the letters, or its own.
    pub color: LineColor,
    /// How wide it is; none for a hundredth of the size of the text, as
    /// Pages '09 draws it.
    pub width: Option<Length>,
    /// Whether the letters keep what fills them, under the line.
    pub filled: bool,
}

impl TextOutline {
    /// The outline of Pages '09, of ODF and of Word: a fine line in the
    /// color of the letters, with nothing inside.
    pub const HOLLOW: Self = Self {
        style: BorderStyle::Solid,
        color: LineColor::Text,
        width: None,
        filled: false,
    };

    /// The width of the line around text of a size, in points.
    pub fn width_of(&self, size: f64) -> f64 {
        self.width.map_or(size / 100.0, Length::to_pt)
    }
}

impl Default for TextOutline {
    /// What the Outline switch turns on (D-180).
    fn default() -> Self {
        Self {
            style: BorderStyle::Solid,
            color: LineColor::Custom(Rgba::BLACK),
            width: Some(Length::from_points(1)),
            filled: true,
        }
    }
}

/// A feature of an OpenType font, such as old style figures or swashes
/// (FMT-08).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct FontFeature {
    /// The tag, such as `onum`.
    pub tag: [u8; 4],
    /// The value: 0 turns the feature off, 1 on, and more chooses among
    /// alternates.
    pub value: u16,
}

impl FontFeature {
    /// A feature from its tag, which must be four ASCII characters.
    pub fn new(tag: &str, value: u16) -> Option<Self> {
        let tag: [u8; 4] = tag.as_bytes().try_into().ok()?;
        tag.iter()
            .all(|b| b.is_ascii_graphic())
            .then_some(Self { tag, value })
    }

    /// The tag, as text.
    pub fn tag(&self) -> &str {
        std::str::from_utf8(&self.tag).unwrap_or("????")
    }
}

/// The features of a font that the text turns on or off, ordered by tag,
/// one per tag (FMT-08).
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct FontFeatures(Arc<[FontFeature]>);

impl FontFeatures {
    /// No features: the font as it is.
    pub fn none() -> Self {
        Self::default()
    }

    /// Features ordered by tag; of two with one tag, the last is kept.
    pub fn new(features: impl IntoIterator<Item = FontFeature>) -> Self {
        let mut features: Vec<FontFeature> = features.into_iter().collect();
        features.reverse();
        features.sort_by_key(|f| f.tag);
        features.dedup_by_key(|f| f.tag);
        Self(features.into())
    }

    /// The features, ordered by tag.
    pub fn features(&self) -> &[FontFeature] {
        &self.0
    }

    /// Whether there are none.
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// The value of a feature, if set.
    pub fn get(&self, tag: &str) -> Option<u16> {
        self.0.iter().find(|f| f.tag() == tag).map(|f| f.value)
    }

    /// These features with one set, in place of any with its tag.
    pub fn with(&self, feature: FontFeature) -> Self {
        Self::new(self.0.iter().copied().chain([feature]))
    }

    /// These features without one tag.
    pub fn without(&self, tag: &str) -> Self {
        Self::new(self.0.iter().copied().filter(|f| f.tag() != tag))
    }
}

formatting! {
    /// Character attributes that a style or a run of text sets.
    attrs CharAttrs;
    /// Character formatting with every attribute resolved.
    format CharFormat;
    fields {
        /// The font family name.
        font_family: Arc<str> = "Helvetica".into(),
        /// The font size (FMT-05).
        font_size: Length = Length::from_points(12),
        /// The weight of the face, bold among them (FMT-01, INT-15).
        weight: FontWeight = FontWeight::NORMAL,
        /// Italic (FMT-01).
        italic: bool = false,
        /// Underline (FMT-01).
        underline: LineStyle = LineStyle::None,
        /// The color of the underline (FMT-01).
        underline_color: LineColor = LineColor::Text,
        /// Strikethrough (FMT-02).
        strikethrough: LineStyle = LineStyle::None,
        /// The color of the strikethrough (FMT-02).
        strikethrough_color: LineColor = LineColor::Text,
        /// The color of the text (FMT-11).
        color: Rgba = Rgba::BLACK,
        /// A gradient or a picture that fills the letters in place of
        /// their color, the Gradient Fill and Image Fill of the text color
        /// of Pages (PXV-04). The color stays, for when the fill goes.
        fill: Option<Fill> = None,
        /// Whether a gradient fill runs across the whole page rather than
        /// the text that has it: "Apply gradient to entire page" of Pages
        /// 15.4 (W052).
        fill_page: bool = false,
        /// Superscript or subscript (FMT-06).
        baseline: Baseline = Baseline::Normal,
        /// An exact raise (positive) or lowering (negative) of the
        /// baseline, which adds to the superscript or subscript (FMT-06).
        baseline_shift: Length = Length::ZERO,
        /// A change of case when drawing (FMT-07).
        capitalization: Capitalization = Capitalization::None,
        /// The language of the text (FMT-22).
        language: Language = Language::undetermined(),
        /// The space added after each character, in thousandths of the
        /// font size, as the tracking of Pages in percent times ten
        /// (FMT-10). Negative values bring the letters closer.
        tracking: i32 = 0,
        /// A line around the letters (FMT-04).
        outline: Option<TextOutline> = None,
        /// A shadow under the text (FMT-03).
        shadow: Option<Shadow> = None,
        /// Which ligatures join letters (FMT-09).
        ligatures: Ligatures = Ligatures::Default,
        /// Features of the font turned on or off (FMT-08).
        font_features: FontFeatures = FontFeatures::none(),
        /// A color behind the text (FMT-20).
        background: Option<Rgba> = None,
        /// A mark over or under each character, as Chinese, Japanese
        /// and Korean emphasize text (W071).
        emphasis: Emphasis = Emphasis::NONE,
        /// The field that the text is, one [`FIELD_CHARACTER`] for each
        /// (EST-27). Fields belong to the text: styles never hold them,
        /// and typed text never takes them.
        ///
        /// [`FIELD_CHARACTER`]: crate::FIELD_CHARACTER
        field: Option<Field> = None,
        /// Where the text links to (EST-25): a web page, an email address
        /// as `mailto:`, a bookmark of the document as `#name`, or another
        /// file. Links belong to the text, as fields do.
        link: Option<Arc<str>> = None,
        /// The name of the bookmark that the text is (EST-26). A bookmark
        /// is the text that carries its name, which belongs to the text.
        bookmark: Option<Arc<str>> = None,
        /// The reading shown over the text, its phonetic guide (W071):
        /// furigana over kanji, pinyin over hanzi. Next runs with the same
        /// reading share it, centered over all of them. It belongs to the
        /// text, as links do.
        ruby: Option<Arc<str>> = None,
        /// The comments that the text is under (W149, REV-08), which
        /// belong to the text, as bookmarks do.
        comments: crate::CommentIds = crate::CommentIds::none(),
        /// The tracked change, an insertion, a deletion or a change of
        /// formatting, that the text is part of (W148, REV-01), which
        /// belongs to the text, as comments do.
        change: Option<crate::NodeId> = None,
        /// The formatting the text had before a change of its formatting
        /// (W148), when it is known, which belongs to the text with its
        /// change.
        formatted: Option<Arc<crate::Formatting>> = None,
        /// The change that deleted text was part of before a tracked
        /// deletion took it, an insertion or a change of formatting of
        /// another author (W148, B-070): rejecting the deletion gives it
        /// back. It belongs to the text with its change.
        former: Option<crate::NodeId> = None,
    }
}

/// The shape of an emphasis mark (W071), as ODF names them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum EmphasisMark {
    /// No mark.
    #[default]
    None,
    /// A small filled dot, as Chinese and Japanese put over the text.
    Dot,
    /// A small circle.
    Circle,
    /// A larger filled circle.
    Disc,
    /// A sesame, as Japanese puts over the text.
    Accent,
}

impl EmphasisMark {
    /// Every shape, in the order of the menu.
    pub const ALL: [Self; 5] = [
        Self::None,
        Self::Dot,
        Self::Circle,
        Self::Disc,
        Self::Accent,
    ];

    /// The character drawn for the mark, at half the size of the text.
    pub fn character(self) -> Option<char> {
        match self {
            Self::None => None,
            Self::Dot => Some('\u{2022}'),
            Self::Circle => Some('\u{25CB}'),
            Self::Disc => Some('\u{25CF}'),
            Self::Accent => Some('\u{FE45}'),
        }
    }
}

/// An emphasis mark and its side (W071).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Emphasis {
    /// Its shape.
    pub mark: EmphasisMark,
    /// Whether it goes under the text rather than over it.
    pub below: bool,
}

impl Emphasis {
    /// No mark.
    pub const NONE: Self = Self {
        mark: EmphasisMark::None,
        below: false,
    };

    /// Whether there is a mark.
    pub fn is_some(self) -> bool {
        self.mark != EmphasisMark::None
    }
}

/// The direction of a paragraph (W071).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Direction {
    /// From left to right, as Latin text.
    #[default]
    LeftToRight,
    /// From right to left, as Hebrew and Arabic text.
    RightToLeft,
}

impl Direction {
    /// Whether it runs from right to left.
    pub fn is_rtl(self) -> bool {
        self == Self::RightToLeft
    }

    /// The other direction.
    pub fn reversed(self) -> Self {
        match self {
            Self::LeftToRight => Self::RightToLeft,
            Self::RightToLeft => Self::LeftToRight,
        }
    }
}

impl Alignment {
    /// The alignment on the other side of the page: left for right and
    /// right for left. What reversing the direction of a paragraph does to
    /// its alignment, as in Pages 15.4.
    pub fn mirrored(self) -> Self {
        match self {
            Self::Left => Self::Right,
            Self::Right => Self::Left,
            other => other,
        }
    }

    /// The alignment mirrored when `mirror` is true, as it is the
    /// other way round from right to left.
    pub fn mirrored_if(self, mirror: bool) -> Self {
        if mirror { self.mirrored() } else { self }
    }
}

/// The horizontal alignment of a paragraph (FMT-12).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Alignment {
    /// Aligned to the left.
    #[default]
    Left,
    /// Centered.
    Center,
    /// Aligned to the right.
    Right,
    /// Aligned on both sides, except the last line.
    Justify,
    /// Text to the left and numbers to the right, as "Auto Align" does in
    /// table cells.
    Auto,
}

/// The spacing between the lines of a paragraph (FMT-14).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum LineSpacing {
    /// A multiple of the natural line height, in percent: 100 is single
    /// and 200 is double.
    Multiple {
        /// The multiple, in percent.
        percent: u32,
    },
    /// At least this distance from one baseline to the next.
    AtLeast(Length),
    /// Exactly this distance from one baseline to the next.
    Exactly(Length),
    /// This space added between the lines, without making the lines
    /// taller.
    Between(Length),
}

impl LineSpacing {
    /// Single spacing.
    pub const SINGLE: Self = Self::Multiple { percent: 100 };
    /// Double spacing.
    pub const DOUBLE: Self = Self::Multiple { percent: 200 };
}

impl Default for LineSpacing {
    fn default() -> Self {
        Self::SINGLE
    }
}

/// Where the text after a tab lines up with its tab stop (FMT-16).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum TabAlignment {
    /// The text starts at the stop.
    #[default]
    Left,
    /// The text is centered on the stop.
    Center,
    /// The text ends at the stop.
    Right,
    /// The decimal separator of the text is at the stop, and text without
    /// one ends there.
    Decimal,
}

/// What fills the space that a tab leaves before its text (FMT-16).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum TabLeader {
    /// Nothing.
    #[default]
    None,
    /// A row of dots.
    Dots,
    /// A row of dashes.
    Dashes,
    /// A line.
    Line,
    /// A row of arrows.
    Arrows,
}

impl TabLeader {
    /// The character repeated to fill the space, if any.
    pub fn character(self) -> Option<char> {
        match self {
            Self::None => None,
            Self::Dots => Some('.'),
            Self::Dashes => Some('-'),
            Self::Line => Some('_'),
            Self::Arrows => Some('\u{2192}'),
        }
    }
}

/// A tab stop (FMT-16).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct TabStop {
    /// The distance from the left edge of the text, as the ruler shows it,
    /// not from the indent.
    pub position: Length,
    /// How the text lines up with the stop.
    pub alignment: TabAlignment,
    /// What fills the space before the text.
    pub leader: TabLeader,
    /// The decimal separator, for a decimal stop.
    pub decimal: char,
}

impl TabStop {
    /// A left stop without a leader at a position.
    pub fn left(position: Length) -> Self {
        Self {
            position,
            alignment: TabAlignment::Left,
            leader: TabLeader::None,
            decimal: '.',
        }
    }
}

/// The most tab stops of a paragraph: far more than a line can use, as
/// a file could give thousands, and the Tabs pane made rows for each
/// (review RV, batch 5).
pub const MAX_TAB_STOPS: usize = 100;

/// The tab stops of a paragraph, ordered by position, with at most one at
/// each position (FMT-16).
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct TabStops(Arc<[TabStop]>);

impl TabStops {
    /// No stops: tabs go to the default stops.
    pub fn none() -> Self {
        Self::default()
    }

    /// The stops, ordered by position. Of two stops at one position, the
    /// last is kept; past `MAX_TAB_STOPS`, the first ones.
    pub fn new(stops: impl IntoIterator<Item = TabStop>) -> Self {
        let mut stops: Vec<TabStop> = stops.into_iter().collect();
        stops.reverse();
        stops.sort_by_key(|s| s.position);
        stops.dedup_by_key(|s| s.position);
        stops.truncate(MAX_TAB_STOPS);
        Self(stops.into())
    }

    /// The stops, ordered by position.
    pub fn stops(&self) -> &[TabStop] {
        &self.0
    }

    /// Whether there are no stops.
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// Whether a stop at `position` can be added: one is there to be
    /// replaced, or there are fewer than `MAX_TAB_STOPS`, past which
    /// [`TabStops::with`] leaves out the last one.
    pub fn can_take(&self, position: Length) -> bool {
        self.0.len() < MAX_TAB_STOPS || self.0.iter().any(|s| s.position == position)
    }

    /// These stops with one added, or put in place of the one at its
    /// position.
    pub fn with(&self, stop: TabStop) -> Self {
        Self::new(self.0.iter().copied().chain([stop]))
    }

    /// These stops without the one at a position.
    pub fn without(&self, position: Length) -> Self {
        Self::new(self.0.iter().copied().filter(|s| s.position != position))
    }

    /// The first stop past `x`, a distance from the left edge of the text.
    pub fn after(&self, x: Length) -> Option<&TabStop> {
        self.0.iter().find(|s| s.position > x)
    }
}

/// The distance between the default tab stops of Pages, half an inch.
pub const DEFAULT_TAB_INTERVAL: Length = Length::from_points(36);

/// Which sides of a paragraph have a line (FMT-21, PS-0396).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct BorderSides {
    /// A line above.
    pub above: bool,
    /// A line below.
    pub below: bool,
    /// A line on the left.
    pub left: bool,
    /// A line on the right.
    pub right: bool,
}

impl BorderSides {
    /// No line.
    pub const NONE: Self = Self {
        above: false,
        below: false,
        left: false,
        right: false,
    };

    /// A rule above.
    pub const ABOVE: Self = Self {
        above: true,
        ..Self::NONE
    };

    /// A rule below.
    pub const BELOW: Self = Self {
        below: true,
        ..Self::NONE
    };

    /// Rules above and below.
    pub const ABOVE_AND_BELOW: Self = Self {
        above: true,
        ..Self::BELOW
    };

    /// A border all around.
    pub const AROUND: Self = Self {
        above: true,
        below: true,
        left: true,
        right: true,
    };

    /// Whether there is any line.
    pub fn any(self) -> bool {
        self != Self::NONE
    }
}

/// A line drawn as a pen or a brush draws it, the artistic lines of
/// Pages 15.4 (B-044), in a drawing of Desk's own.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Brush {
    /// Chalk: a grainy line, broken in small pieces.
    Chalk,
    /// A thick brush: a line that swells and thins, tapered at its ends.
    ThickBrush,
    /// A chisel pen: a nib held at 45 degrees, thick across it and thin
    /// along it.
    ChiselPen,
    /// A dry brush: bristles that leave streaks with gaps.
    DryBrush,
    /// Uneven ink: a line that wobbles a little and pools here and there.
    UnevenInk,
}

impl Brush {
    /// Every brush, in the order of their menus.
    pub const ALL: [Self; 5] = [
        Self::Chalk,
        Self::ThickBrush,
        Self::ChiselPen,
        Self::DryBrush,
        Self::UnevenInk,
    ];
}

/// How the line of a border is drawn (FMT-21).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum BorderStyle {
    /// A solid line.
    #[default]
    Solid,
    /// Dashes as long as twice the width, with gaps as long.
    Dashed,
    /// Square dots, as long as the width, with gaps as long.
    Dotted,
    /// Dashes as long as four times the width, with gaps half as long.
    LongDashed,
    /// Round dots, as wide as the line, with gaps as long.
    RoundDots,
    /// The line of a pen or a brush (B-044).
    Artistic(Brush),
}

impl BorderStyle {
    /// Every style of line, the plain ones first, in the order of their
    /// menus.
    pub const ALL: [Self; 10] = [
        Self::Solid,
        Self::Dotted,
        Self::Dashed,
        Self::LongDashed,
        Self::RoundDots,
        Self::Artistic(Brush::Chalk),
        Self::Artistic(Brush::ThickBrush),
        Self::Artistic(Brush::ChiselPen),
        Self::Artistic(Brush::DryBrush),
        Self::Artistic(Brush::UnevenInk),
    ];

    /// The lengths of the dashes and gaps of a line `width` wide, empty
    /// for a solid line and for the line of a brush.
    pub fn dashes(self, width: f64) -> Vec<f64> {
        match self {
            Self::Solid | Self::Artistic(_) => Vec::new(),
            Self::Dashed => vec![2.0 * width, 2.0 * width],
            Self::Dotted => vec![width, width],
            Self::LongDashed => vec![4.0 * width, 2.0 * width],
            // A dash as long as nothing, which its round ends draw.
            Self::RoundDots => vec![0.0, 2.0 * width],
        }
    }

    /// Whether each dash has round ends.
    pub fn is_round(self) -> bool {
        self == Self::RoundDots
    }

    /// The pattern most like dashes and gaps given as multiples of the
    /// width of the line, with round ends or not, from another program.
    pub fn like_dashes(dashes: &[f64], round: bool) -> Self {
        match dashes.first() {
            Some(dash) if *dash < 0.5 => Self::RoundDots,
            Some(dash) if *dash <= 1.5 && round => Self::RoundDots,
            Some(dash) if *dash <= 1.5 => Self::Dotted,
            Some(dash) if *dash > 3.0 => Self::LongDashed,
            _ => Self::Dashed,
        }
    }

    /// The brush that draws the line, if it is an artistic one.
    pub fn brush(self) -> Option<Brush> {
        match self {
            Self::Artistic(brush) => Some(brush),
            _ => None,
        }
    }

    /// The name of the style in the files of Desk.
    pub fn name(self) -> &'static str {
        match self {
            Self::Solid => "solid",
            Self::Dashed => "dashed",
            Self::Dotted => "dotted",
            Self::LongDashed => "long-dashed",
            Self::RoundDots => "round-dots",
            Self::Artistic(Brush::Chalk) => "chalk",
            Self::Artistic(Brush::ThickBrush) => "thick-brush",
            Self::Artistic(Brush::ChiselPen) => "chisel-pen",
            Self::Artistic(Brush::DryBrush) => "dry-brush",
            Self::Artistic(Brush::UnevenInk) => "uneven-ink",
        }
    }

    /// The style of a name that [`BorderStyle::name`] gives.
    pub fn from_name(name: &str) -> Option<Self> {
        let name = name.trim();
        Self::ALL.into_iter().find(|s| s.name() == name)
    }
}

/// The rules and border of a paragraph (FMT-21).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ParaBorder {
    /// Which sides have a line.
    pub sides: BorderSides,
    /// The width of the line.
    pub width: Length,
    /// The color of the line.
    pub color: Rgba,
    /// How the line is drawn.
    pub style: BorderStyle,
    /// The distance between the line and the text.
    pub offset: Length,
    /// Whether the corners of a border all around are rounded (PS-0398).
    pub rounded: bool,
}

impl ParaBorder {
    /// Whether the corners show round: only those of lines that go all
    /// around do.
    pub fn is_round(&self) -> bool {
        self.rounded && self.sides == BorderSides::AROUND
    }

    /// The radius of the corners, in points: as far as the line is from the
    /// text, as in Pages 16.0 (D-206), and none when they are square.
    pub fn radius(&self) -> f32 {
        if self.is_round() {
            self.offset.to_pt() as f32
        } else {
            0.0
        }
    }

    /// The space that a line takes on its side of the text: the offset
    /// and the width.
    pub fn space(&self) -> Length {
        self.offset + self.width
    }
}

impl Default for ParaBorder {
    /// No lines; when one is turned on, a solid black line one point wide,
    /// six points from the text, as in Pages.
    fn default() -> Self {
        Self {
            sides: BorderSides::NONE,
            width: Length::from_points(1),
            color: Rgba::BLACK,
            style: BorderStyle::Solid,
            offset: Length::from_points(6),
            rounded: false,
        }
    }
}

/// A drop cap: the first letters of a paragraph made as tall as some of
/// its lines, which wrap beside them (PXV-06).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct DropCap {
    /// How many lines the letters reach down, from 2.
    pub lines: u8,
    /// How many characters are made large, from 1.
    pub characters: u8,
    /// The space between the letters and the text beside them, past the
    /// width of the letters.
    pub distance: Length,
    /// How many of the lines the letters rise above the first line of the
    /// text, which moves down to make room; fewer than `lines`.
    pub raised: u8,
    /// Whether the lines beside the letters follow their shape, rather
    /// than the rectangle around them.
    pub follow_shape: bool,
    /// How far the letters stand out into the margin, in percent of their
    /// width, from 0 to 200: at 100 they end at the indent, and the lines
    /// beside them start there.
    pub outdent: u8,
    /// A shape behind the letters, which the text then wraps around.
    pub background: Option<DropCapShape>,
}

/// The shape behind the letters of a drop cap (PXV-06): a rectangle as
/// tall as the letters would be, with rounded corners, and the letters
/// smaller in its middle.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct DropCapShape {
    /// The color inside.
    pub fill: Rgba,
    /// The width of the line around it; none when zero.
    pub border_width: Length,
    /// How the line around it is drawn.
    pub border_style: BorderStyle,
    /// The color of the line around it.
    pub border_color: Rgba,
    /// How tall the letters are, in percent of their height without the
    /// shape.
    pub scale: u8,
    /// How round the corners are, in percent of half the shorter side:
    /// 100 makes a circle of a square.
    pub radius: u8,
}

impl Default for DropCapShape {
    /// A gray shape without a line, the letters at 80 % and the corners
    /// at 20 %, as Pages 15.4 starts it.
    fn default() -> Self {
        Self {
            fill: Rgba::rgb(127, 127, 127),
            border_width: Length::ZERO,
            border_style: BorderStyle::Solid,
            border_color: Rgba::BLACK,
            scale: 80,
            radius: 20,
        }
    }
}

impl Default for DropCap {
    /// One character three lines tall, which the text wraps around, as
    /// Pages 15.4 makes it.
    fn default() -> Self {
        Self {
            lines: 3,
            characters: 1,
            distance: Length::ZERO,
            raised: 0,
            follow_shape: false,
            outdent: 0,
            background: None,
        }
    }
}

formatting! {
    /// Paragraph attributes that a style or a paragraph sets.
    attrs ParaAttrs;
    /// Paragraph formatting with every attribute resolved.
    format ParaFormat;
    fields {
        /// The horizontal alignment (FMT-12). It stays the side of the
        /// page that it names in a paragraph from right to left.
        alignment: Alignment = Alignment::Left,
        /// The direction of the paragraph (W071): the order of its runs
        /// of words and the side its first-line indent is on. Pages calls
        /// changing it Reverse Text Direction.
        direction: Direction = Direction::LeftToRight,
        /// The spacing between lines (FMT-14).
        line_spacing: LineSpacing = LineSpacing::SINGLE,
        /// The space above the paragraph. Between two paragraphs, the
        /// larger of the space after and the space before applies
        /// (FMT-15).
        space_before: Length = Length::ZERO,
        /// The space below the paragraph (FMT-15).
        space_after: Length = Length::ZERO,
        /// The indent of the first line, relative to the left indent. A
        /// negative value makes a hanging indent (FMT-18).
        first_line_indent: Length = Length::ZERO,
        /// The left indent (FMT-18).
        left_indent: Length = Length::ZERO,
        /// The right indent (FMT-18).
        right_indent: Length = Length::ZERO,
        /// Start the paragraph on a new page (EST-04, EST-05).
        page_break_before: bool = false,
        /// Start the paragraph in the next column, or on the next page in
        /// the last column (EST-08).
        column_break_before: bool = false,
        /// The section or layout that starts at the paragraph, which then
        /// starts the text of it (EST-09, EST-16). It belongs to the
        /// paragraph, never to its style.
        start: Option<Arc<Start>> = None,
        /// Keep the paragraph on the same page as the next one (EST-05).
        keep_with_next: bool = false,
        /// Keep the lines of the paragraph on one page (EST-05).
        keep_lines_together: bool = false,
        /// Avoid a single line of the paragraph alone at the top or the
        /// bottom of a page (EST-05).
        widow_control: bool = false,
        /// The tab stops (FMT-16).
        tab_stops: TabStops = TabStops::none(),
        /// The distance between the default tab stops, which tabs go to
        /// past the last stop (FMT-16).
        default_tab_interval: Length = DEFAULT_TAB_INTERVAL,
        /// A color behind the paragraph, from margin to margin (FMT-20).
        background: Option<Rgba> = None,
        /// Rules above or below, or a border around (FMT-21).
        border: ParaBorder = ParaBorder::default(),
        /// The list style, which makes the paragraph an item of a list
        /// when its level has a label (LST-02).
        list_style: Option<StyleId> = None,
        /// The level in the list, from 0 to 8 (LST-02).
        list_level: u8 = 0,
        /// The number that the item takes, where its list starts again,
        /// instead of the one after the item before it (LST-04).
        list_start: Option<u32> = None,
        /// The level of the list that the item has instead of the one of
        /// its list style (LST-03): what the bullets and numbering of the
        /// Inspector change for the selected items, until the list style
        /// is redefined from them.
        list_override: Option<Arc<ListLevel>> = None,
        /// That the paragraph is in its list without a label, and is not
        /// counted, as the header of an ODF list (`text:list-header`): its
        /// text starts where the text of the items of its level starts
        /// (B-052). It belongs to the paragraph, never to its style.
        list_header: bool = false,
        /// Whether words break with a hyphen at the ends of lines, by the
        /// patterns of their language (TXT-09).
        hyphenate: bool = false,
        /// The drop cap that starts the paragraph, if it has one (PXV-06).
        drop_cap: Option<DropCap> = None,
        /// That the paragraph is an entry of a table of contents (EST-22),
        /// which updating the table makes again. It belongs to the
        /// paragraph, never to its style.
        toc_entry: Option<crate::toc::TocEntry> = None,
        /// The tracked change, an insertion or a deletion, that the break
        /// at the end of the paragraph is part of (W148, REV-01). It
        /// belongs to the paragraph, never to its style.
        break_change: Option<crate::NodeId> = None,
        /// The insertion of another author that the break was part of
        /// before a tracked deletion took it (W148, B-072): rejecting the
        /// deletion gives it back, as it gives text back (B-070). It
        /// belongs to the paragraph with its break.
        break_former: Option<crate::NodeId> = None,
        /// The tracked change of the formatting of the paragraph, its
        /// style or what is set on it, that the paragraph is part of
        /// (W148). It belongs to the paragraph, never to its style.
        format_change: Option<crate::NodeId> = None,
        /// The style and the formatting the paragraph had before that
        /// change, when it is known, which rejecting it puts back.
        formatted: Option<Arc<crate::ParaFormatting>> = None,
    }
}

impl CharAttrs {
    /// The attributes without those that belong to the text: its field,
    /// its link, its bookmark and its reading. Styles never hold them.
    pub fn without_field(&self) -> Self {
        Self {
            field: None,
            link: None,
            bookmark: None,
            ruby: None,
            comments: None,
            change: None,
            formatted: None,
            former: None,
            ..self.clone()
        }
    }

    /// Only the attributes that belong to the text: what reverting and
    /// pasting a style keep.
    pub fn text_bound(&self) -> Self {
        Self {
            field: self.field.clone(),
            link: self.link.clone(),
            bookmark: self.bookmark.clone(),
            ruby: self.ruby.clone(),
            comments: self.comments.clone(),
            change: self.change,
            formatted: self.formatted.clone(),
            former: self.former,
            ..Self::default()
        }
    }
}

impl ParaAttrs {
    /// The breaks of the paragraph that are part of the text rather than
    /// of its formatting: its column break and the section or layout that
    /// starts at it, with its entry of a table of contents, whether it is
    /// the header of its list, and its tracked changes. Styles never hold
    /// them, and reverting or copying a
    /// style keeps them where they are.
    pub fn structure(&self) -> Self {
        Self {
            column_break_before: self.column_break_before,
            start: self.start.clone(),
            toc_entry: self.toc_entry,
            list_header: self.list_header,
            break_change: self.break_change,
            break_former: self.break_former,
            format_change: self.format_change,
            formatted: self.formatted.clone(),
            ..Self::default()
        }
    }

    /// The attributes with the alignment and the indents of `resolved`
    /// when they set the direction (W071). Formats that read the start
    /// and the end of a paragraph by its direction, as ODF reads its
    /// alignment and Word its alignment and indents, would otherwise put
    /// what the paragraph inherits on the other side when its direction
    /// is not that of its style.
    pub fn with_sides_of(&self, resolved: &ParaFormat) -> Self {
        if self.direction.is_none() {
            return self.clone();
        }
        Self {
            alignment: self.alignment.or(Some(resolved.alignment)),
            left_indent: self.left_indent.or(Some(resolved.left_indent)),
            right_indent: self.right_indent.or(Some(resolved.right_indent)),
            ..self.clone()
        }
    }

    /// The attributes without [`ParaAttrs::structure`].
    pub fn without_structure(&self) -> Self {
        Self {
            column_break_before: None,
            start: None,
            toc_entry: None,
            list_header: None,
            break_change: None,
            break_former: None,
            format_change: None,
            formatted: None,
            ..self.clone()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn merge_overrides_only_what_is_set() {
        let mut attrs = CharAttrs {
            weight: Some(FontWeight::BOLD),
            italic: Some(true),
            ..CharAttrs::default()
        };
        attrs.merge(&CharAttrs {
            italic: Some(false),
            font_size: Some(Length::from_points(14)),
            ..CharAttrs::default()
        });
        assert_eq!(attrs.weight, Some(FontWeight::BOLD));
        assert_eq!(attrs.italic, Some(false));
        assert_eq!(attrs.font_size, Some(Length::from_points(14)));
        assert!(!attrs.is_empty());
        assert!(CharAttrs::default().is_empty());
    }

    #[test]
    fn weights_turn_bold_and_back() {
        assert_eq!(FontWeight::LIGHT.with_bold(true), FontWeight::BOLD);
        assert_eq!(FontWeight::BLACK.with_bold(true), FontWeight::BLACK);
        assert_eq!(FontWeight::BLACK.with_bold(false), FontWeight::NORMAL);
        assert_eq!(FontWeight::LIGHT.with_bold(false), FontWeight::LIGHT);
        assert_eq!(FontWeight::new(1000), FontWeight::BLACK);
        assert!(FontWeight::new(600).is_bold());
    }

    #[test]
    fn fmt_16_tab_stops_are_ordered_and_one_per_position() {
        let at = |pt| Length::from_points(pt);
        let stops = TabStops::new([TabStop::left(at(144)), TabStop::left(at(72))]);
        let right = TabStop {
            alignment: TabAlignment::Right,
            ..TabStop::left(at(144))
        };
        let stops = stops.with(right);
        assert_eq!(stops.stops().len(), 2);
        assert_eq!(stops.stops()[0].position, at(72));
        assert_eq!(stops.stops()[1].alignment, TabAlignment::Right);
        assert_eq!(stops.after(at(72)).map(|s| s.position), Some(at(144)));
        assert_eq!(stops.after(at(144)), None);
        assert_eq!(stops.without(at(72)).stops().len(), 1);
    }

    #[test]
    fn a_paragraph_keeps_at_most_a_hundred_tab_stops() {
        // Review RV, batch 5: a file could give a paragraph thousands of
        // stops, and the Tabs pane built rows for each.
        let stops = TabStops::new(
            (1..=5000)
                .rev()
                .map(|pt| TabStop::left(Length::from_points(pt))),
        );
        assert_eq!(stops.stops().len(), MAX_TAB_STOPS);
        assert_eq!(stops.stops()[0].position, Length::from_points(1));
        // Second review: one more is refused before it is left out, and
        // one in place of a stop is still taken.
        assert!(!stops.can_take(Length::from_points(1000)));
        assert!(stops.can_take(Length::from_points(1)));
        assert!(
            stops
                .without(Length::from_points(1))
                .can_take(Length::from_points(1000))
        );
    }

    #[test]
    fn b_044_line_styles_have_names_of_their_own() {
        let names: std::collections::HashSet<&str> =
            BorderStyle::ALL.iter().map(|s| s.name()).collect();
        assert_eq!(names.len(), BorderStyle::ALL.len());
        for style in BorderStyle::ALL {
            assert_eq!(BorderStyle::from_name(style.name()), Some(style));
            // A brush draws with no dashes.
            if style.brush().is_some() {
                assert!(style.dashes(2.0).is_empty());
            }
        }
        assert_eq!(
            BorderStyle::from_name(" chalk "),
            Some(BorderStyle::Artistic(Brush::Chalk))
        );
        assert_eq!(BorderStyle::from_name("crayon"), None);
        assert_eq!(BorderStyle::Dashed.brush(), None);
    }

    #[test]
    fn obj_35_dashes_of_other_programs_find_the_nearest_pattern() {
        for style in BorderStyle::ALL {
            let dashes = style.dashes(1.0);
            if !dashes.is_empty() {
                assert_eq!(BorderStyle::like_dashes(&dashes, style.is_round()), style);
            }
        }
        for (dashes, round, style) in [
            (&[1.0, 1.0][..], true, BorderStyle::RoundDots),
            (&[0.001, 2.0], false, BorderStyle::RoundDots),
            (&[3.0, 1.0], true, BorderStyle::Dashed),
            (&[8.0, 3.0], false, BorderStyle::LongDashed),
            (&[], false, BorderStyle::Dashed),
        ] {
            assert_eq!(BorderStyle::like_dashes(dashes, round), style, "{dashes:?}");
        }
    }

    #[test]
    fn apply_to_fills_a_format() {
        let mut format = ParaFormat::default();
        ParaAttrs {
            alignment: Some(Alignment::Justify),
            line_spacing: Some(LineSpacing::Exactly(Length::from_points(18))),
            ..ParaAttrs::default()
        }
        .apply_to(&mut format);
        assert_eq!(format.alignment, Alignment::Justify);
        assert_eq!(
            format.line_spacing,
            LineSpacing::Exactly(Length::from_points(18))
        );
        assert_eq!(format.space_before, Length::ZERO);
    }
}

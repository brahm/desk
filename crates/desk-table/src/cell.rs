// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Cells: what they hold and how they look.

use std::fmt::Debug;
use std::hash::{Hash, Hasher};
use std::sync::Arc;

use crate::conditional::Rule;
use crate::fill::Fill;
use crate::format::{Format, Locale, Negative, parse_input};
use desk_formula::Value;

/// The text of a cell, as the app keeps it: plain text in Desk Tables and
/// formatted paragraphs in Desk Writer and Desk Slides.
pub trait CellText: Clone + Debug + PartialEq + Eq + Hash {
    /// How the text of a whole cell looks, which the table keeps for the
    /// app: what typing in an empty cell starts with.
    type Look: Clone + Debug + Default + Eq + Hash + serde::Serialize + serde::de::DeserializeOwned;

    /// The text without its formatting, with a line feed between
    /// paragraphs.
    fn plain(&self) -> String;

    /// Text without formatting, with a paragraph for each line.
    fn from_plain(text: &str) -> Self;

    /// The texts joined, with a tab between them when `across` or a line
    /// break (U+2028) otherwise, as merging cells joins them in Pages 15.4
    /// (TAB-23, W131).
    fn join(parts: &[Self], across: bool) -> Self {
        let sep = if across { "\t" } else { "\u{2028}" };
        let plain: Vec<String> = parts.iter().map(Self::plain).collect();
        Self::from_plain(&plain.join(sep))
    }

    /// The text of a cell of a table with a look, for a cell with another,
    /// where it goes on looking the same.
    #[must_use]
    fn in_look(
        self,
        _from: &CellStyle<Self::Look>,
        _to: &CellStyle<Self::Look>,
        _table: &crate::Table<Self>,
    ) -> Self {
        self
    }
}

impl CellText for String {
    type Look = ();

    fn plain(&self) -> String {
        self.clone()
    }

    fn from_plain(text: &str) -> Self {
        text.to_owned()
    }
}

/// A number of a cell, compared by its bits so that the model stays
/// comparable and hashable.
#[derive(Clone, Copy, Debug, Default, PartialOrd, serde::Serialize, serde::Deserialize)]
pub struct Num(pub f64);

impl PartialEq for Num {
    fn eq(&self, other: &Self) -> bool {
        self.0.to_bits() == other.0.to_bits()
    }
}

impl Eq for Num {}

impl Hash for Num {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.0.to_bits().hash(state);
    }
}

/// What a cell holds, as it was typed (TAB-16, TAB-18).
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum Content<T> {
    /// Nothing.
    #[default]
    Empty,
    /// Text.
    Text(T),
    /// A number.
    Number(Num),
    /// True or false, as a checkbox shows it.
    Bool(bool),
    /// A date and time, in days from 30 December 1899.
    Date(Num),
    /// A length of time, in days.
    Duration(Num),
    /// A formula, as it is written, with the `=` (TAB-32).
    Formula(String),
}

impl<T> Content<T> {
    /// Whether the cell holds nothing.
    pub fn is_empty(&self) -> bool {
        matches!(self, Self::Empty)
    }

    /// The formula, if the cell holds one.
    pub fn formula(&self) -> Option<&str> {
        match self {
            Self::Formula(f) => Some(f),
            _ => None,
        }
    }
}

/// A color in sRGB with straight alpha, the one of all of Desk: `desk-model`
/// gives it to the others as its own.
#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize,
)]
pub struct Rgba {
    /// Red.
    pub r: u8,
    /// Green.
    pub g: u8,
    /// Blue.
    pub b: u8,
    /// Opacity, 255 for opaque.
    pub a: u8,
}

impl Rgba {
    /// Opaque black.
    pub const BLACK: Self = Self::rgb(0, 0, 0);
    /// Opaque white.
    pub const WHITE: Self = Self::rgb(255, 255, 255);

    /// Makes an opaque color.
    pub const fn rgb(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b, a: 255 }
    }

    /// The color halfway between this one and another.
    pub fn mix(self, other: Self) -> Self {
        let half = |a: u8, b: u8| ((u16::from(a) + u16::from(b)).div_ceil(2)) as u8;
        Self {
            r: half(self.r, other.r),
            g: half(self.g, other.g),
            b: half(self.b, other.b),
            a: half(self.a, other.a),
        }
    }
}

/// Where the text of a cell sits across it.
#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize,
)]
pub enum HAlign {
    /// Text to the left, numbers to the right, as iWork aligns by
    /// default.
    #[default]
    Auto,
    /// To the left.
    Left,
    /// In the middle.
    Center,
    /// To the right.
    Right,
    /// Filling the width.
    Justify,
}

/// Where the text of a cell sits down it.
#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize,
)]
pub enum VAlign {
    /// At the top.
    #[default]
    Top,
    /// In the middle.
    Middle,
    /// At the bottom.
    Bottom,
}

/// How a cell looks, with the look of its text as the app keeps it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct CellStyle<L> {
    /// Its fill; none for that of its area of the table.
    pub fill: Option<Fill>,
    /// The look of its text.
    pub text: L,
    /// Where the text sits across.
    pub h_align: HAlign,
    /// Where the text sits down.
    pub v_align: VAlign,
    /// Whether text longer than the cell wraps to new lines; otherwise it
    /// runs into empty cells beside it (TAB-20).
    pub wrap: bool,
    /// The room between its borders and its text, in thousandths of a point;
    /// none for that of the table.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub inset: Option<u32>,
}

/// A cell.
#[derive(Clone, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct Cell<T: CellText> {
    /// What it holds.
    pub content: Content<T>,
    /// How its value is written (TAB-28).
    pub format: Format,
    /// How it looks.
    pub style: CellStyle<T::Look>,
    /// The rules of conditional formatting (TAB-21).
    pub rules: Arc<[Rule]>,
    /// The comment on it, by the identifier under which the app keeps it
    /// with its other comments and their replies (TAB-27, W149).
    pub comment: Option<std::num::NonZeroU64>,
    /// The tracked change of what it holds or how it looks, with what it
    /// was before, which rejecting the change puts back (W148, REV-05);
    /// none when it is in no change.
    #[serde(default = "untracked", skip_serializing_if = "Option::is_none")]
    pub tracked: Option<Arc<Tracked<T>>>,
    /// The objects in the lines of the cell after its content, as
    /// pictures, shapes and equations pasted into a cell of Pages 15.4,
    /// by the identifiers under which the app keeps them (W106). A cell
    /// copied or filled from another takes none of them, as it takes no
    /// comment: the app copies the objects it holds.
    #[serde(default = "no_objects", skip_serializing_if = "<[_]>::is_empty")]
    pub objects: Arc<[std::num::NonZeroU64]>,
    /// Where its text links to, all of it, in the form of the links of the
    /// app (T093).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub link: Option<Arc<str>>,
}

/// No objects, for a cell written without any.
fn no_objects() -> Arc<[std::num::NonZeroU64]> {
    Arc::from([])
}

/// No tracked change, for a cell written without one.
fn untracked<T: CellText>() -> Option<Arc<Tracked<T>>> {
    None
}

/// What a cell held and how it looked before a tracked change, as Pages
/// '09 tracked the content, formulas, format, fill and text of cells
/// (W148, REV-05, D-003), by the identifier under which the app keeps
/// the change with its other changes.
#[derive(Clone, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct Tracked<T: CellText> {
    /// The change.
    pub change: std::num::NonZeroU64,
    /// What it held.
    pub content: Content<T>,
    /// How its value was written.
    pub format: Format,
    /// How it looked.
    pub style: CellStyle<T::Look>,
    /// Whether authors other than that of the change changed it after,
    /// which its mark shows in gray (REV-05).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub others: bool,
}

impl<T: CellText> Default for Cell<T> {
    fn default() -> Self {
        Self {
            content: Content::Empty,
            format: Format::Automatic,
            style: CellStyle {
                wrap: true,
                ..CellStyle::default()
            },
            rules: Arc::from([]),
            comment: None,
            tracked: None,
            objects: Arc::from([]),
            link: None,
        }
    }
}

impl<T: CellText> Cell<T> {
    /// Whether it shows as another cell with the same value, but for its fill
    /// and what its rules do. No cell shows its formula.
    pub fn shows_as(&self, other: &Self) -> bool {
        let of = |cell: &Self| CellStyle {
            fill: None,
            ..cell.style.clone()
        };
        let same = match (&self.content, &other.content) {
            (Content::Formula(_), Content::Formula(_)) => true,
            (own, other) => own == other,
        };
        same && self.format == other.format
            && self.link == other.link
            && self.objects == other.objects
            && of(self) == of(other)
    }

    /// The cell moved `cols` columns and `rows` rows: the relative
    /// references of its formula and of its rules move along.
    pub(crate) fn move_references(&mut self, cols: i64, rows: i64) {
        if let Content::Formula(f) = &self.content
            && let Ok(parsed) = desk_formula::Formula::parse(f)
        {
            self.content = Content::Formula(parsed.moved(cols, rows).to_string());
        }
        self.rules = crate::conditional::moved_rules(&self.rules, cols, rows);
    }

    /// An empty cell that looks like this one, as a row added takes the
    /// look of the row beside it, in no tracked change.
    pub fn cleared(&self) -> Self {
        Self {
            content: self.format.start(),
            format: match &self.format {
                Format::Typed(_) => Format::Automatic,
                own => own.clone(),
            },
            style: self.style.clone(),
            rules: self.rules.clone(),
            comment: self.comment,
            tracked: None,
            objects: Arc::from([]),
            link: None,
        }
    }

    /// Writes the value in another format. A number, a date or a duration
    /// in a cell that becomes Text is the text that showed, and a text that
    /// was in one is what it says again (NCEL-17). A cell whose value cannot
    /// go to a control, or leave one, for that format stays as it is
    /// (NS-1288).
    pub fn set_format(&mut self, mut format: Format, locale: &Locale) {
        if format.is_control() || self.format.is_control() {
            let Some(content) = self.format.hand_over(&self.content, &format, locale) else {
                return;
            };
            if let Some(value) = content.constant().filter(|_| format.is_automatic()) {
                let own = self.format.written_for(&value);
                if !own.is_automatic() {
                    format = Format::Typed(Box::new(own.clone()));
                }
            }
            if content != self.content {
                self.content = content;
                self.link = None;
            }
        }
        if format.is_text() != self.format.is_text() {
            let value = self.content.constant();
            let value = value.filter(|value| !matches!(value, Value::Text(_)));
            if let Some(value) = value.filter(|_| format.is_text()) {
                // Text has no red to tell that a number is negative.
                let mut own = self.format.written_for(&value).clone();
                if let Format::Number { negative, .. }
                | Format::Currency { negative, .. }
                | Format::Percent { negative, .. } = &mut own
                    && *negative == Negative::Red
                {
                    *negative = Negative::Minus;
                }
                let shown = own.show(&value, locale);
                let sign = shown.left_symbol.unwrap_or_default();
                self.content = Content::Text(T::from_plain(&(sign + &shown.text)));
            } else if let Content::Text(text) = &self.content
                && self.format.is_text()
            {
                let (read, typed) = parse_input(&text.plain(), &Format::Automatic, locale);
                if !matches!(read, Content::Text(_) | Content::Formula(_)) {
                    self.content = read;
                    if let Some(typed) = typed.filter(|_| format.is_automatic()) {
                        format = Format::Typed(Box::new(typed));
                    }
                }
            }
        }
        self.format = format;
    }

    /// Where its text links to: a cell links while it holds text.
    pub fn linked(&self) -> Option<&Arc<str>> {
        self.link
            .as_ref()
            .filter(|_| matches!(self.content, Content::Text(_)))
    }
}

// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The text of a paragraph as the layout sees it.
//!
//! The model keeps the text as it was typed. Capitalization (FMT-07) is
//! applied here, when the text is laid out, and so are the ligatures that
//! Pages makes with some fonts (DOC-05), so the laid out text can differ
//! from the model text. Offsets in the results are always model offsets.

use std::ops::Range;

use desk_model::{
    Capitalization, CharFormat, Length, Ligatures, LineStyle, ListItem, ListLabel, ParaFormat,
    Paragraph, Picture, Styles, TabStops, TextSettings,
};

use crate::fonts::pages_font;
use crate::layout::SOFT_HYPHEN;

/// The language whose patterns hyphenate text of an undetermined
/// language: Pages 15.4 hyphenates such text, as the documents of Pages
/// '09 have, as English, where Pages '09 found no break in it (B-023).
const UNDETERMINED_HYPHENATION: &str = "en-US";

/// The byte offsets in a text where its words may break with a hyphen,
/// in order: none for a language without patterns, nor in words that
/// have soft hyphens of their own.
fn hyphen_points(text: &str, language: &str, settings: &TextSettings) -> Vec<usize> {
    let language = if language == "und" {
        UNDETERMINED_HYPHENATION
    } else {
        language
    };
    let Some(patterns) = desk_lang::patterns(language) else {
        return Vec::new();
    };
    desk_lang::words(text)
        .into_iter()
        .filter(|range| {
            let word = &text[range.clone()];
            !word.contains(SOFT_HYPHEN) && settings.may_hyphenate(word)
        })
        .flat_map(|range| {
            patterns
                .hyphenate(&text[range.clone()])
                .into_iter()
                .map(move |point| range.start + point)
        })
        .collect()
}

/// U+FB01 LATIN SMALL LIGATURE FI.
pub(crate) const FI: char = '\u{fb01}';
/// U+FB02 LATIN SMALL LIGATURE FL.
pub(crate) const FL: char = '\u{fb02}';
/// U+FB00 LATIN SMALL LIGATURE FF.
pub(crate) const FF: char = '\u{fb00}';
/// U+FB03 LATIN SMALL LIGATURE FFI.
pub(crate) const FFI: char = '\u{fb03}';
/// U+FB04 LATIN SMALL LIGATURE FFL.
pub(crate) const FFL: char = '\u{fb04}';

/// The size of synthesized small capitals, relative to the font size.
///
/// To be checked against Pages in the reference VM.
pub const SMALL_CAPS_SCALE: f32 = 0.8;

/// A piece of the laid out text with one format.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct StyledRange {
    /// The range in the laid out text.
    pub range: Range<usize>,
    /// The index of the format in [`ParagraphText::formats`].
    pub format: u32,
    /// Whether these are lower-case letters drawn as small capitals.
    pub small_caps: bool,
}

/// The label of a list item: a bullet or a number, drawn before the
/// first line of the paragraph (LST-02 to LST-05).
#[derive(Clone, Debug, PartialEq)]
pub struct Label {
    /// The text, as "•" or "1.1.".
    pub text: String,
    /// The index of its format in [`ParagraphText::formats`].
    pub format: u32,
    /// The distance from the left indent of the paragraph to the label.
    pub indent: f32,
    /// The distance from the label to the text, or the width of the label
    /// when it is wider.
    pub text_indent: f32,
    /// How far the label is raised above the baseline.
    pub raise: f32,
    /// The distance from the label to the start of the lines after the
    /// first, when it is `text_indent` whatever the width of the label,
    /// as in Screen View.
    pub continuation: Option<f32>,
    /// The size of the first text of the item, T.
    pub text_size: f32,
    /// The size of its paragraph mark, M, at which the width of a digit
    /// in the font of the label decides whether its text goes to a tab
    /// stop, and by which the distance to the stop scales as M / T (steps
    /// 19k and 19l of W1).
    pub mark_size: f32,
    /// In Screen View, the label as it prints.
    pub printed: Option<PrintedLabel>,
    /// What follows the label: with a space or nothing, the text never
    /// goes to a tab stop.
    pub followed_by: desk_model::LabelFollow,
    /// The picture of an image bullet and its height, in points, drawn
    /// instead of the text (LST-03).
    pub image: Option<(Picture, f32)>,
}

/// What the fields of a paragraph show: the number of its page and the
/// number of pages (EST-27).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FieldValues {
    /// The number that the page of the paragraph shows.
    pub page: u32,
    /// The number of pages of the document.
    pub pages: u32,
    /// How the numbers of the pages of its section are written, which a
    /// page number field in digits shows (W094).
    pub page_format: desk_model::NumberFormat,
    /// The marks of the notes, by note (EST-13).
    pub notes: Option<std::sync::Arc<std::collections::HashMap<desk_model::NodeId, String>>>,
    /// The numbers of the pages that paragraphs of the body start on, by
    /// paragraph (EST-22), with how the section of each writes them
    /// (W094).
    pub pages_of: Option<
        std::sync::Arc<
            std::collections::HashMap<desk_model::NodeId, (u32, desk_model::NumberFormat)>,
        >,
    >,
    /// The width and height of the objects in the text, by object
    /// (OBJ-01): the mark of one that is not here shows nothing.
    pub objects:
        Option<std::sync::Arc<std::collections::HashMap<desk_model::NodeId, (Length, Length)>>>,
    /// The tracked changes whose text does not show, as the deletions in
    /// the views of markup without them (W148, REV-04): it takes no room,
    /// and a cursor in it stands where it would be.
    pub hidden: Option<std::sync::Arc<std::collections::HashSet<desk_model::NodeId>>>,
}

impl Default for FieldValues {
    fn default() -> Self {
        Self {
            page: 1,
            pages: 1,
            page_format: desk_model::NumberFormat::Decimal,
            notes: None,
            pages_of: None,
            objects: None,
            hidden: None,
        }
    }
}

impl FieldValues {
    /// The text that a field shows.
    pub fn text(&self, field: &desk_model::Field) -> String {
        match field {
            desk_model::Field::NoteMark { note } => self
                .notes
                .as_ref()
                .and_then(|n| n.get(note).cloned())
                .unwrap_or_default(),
            desk_model::Field::PageOf { paragraph } => self
                .pages_of
                .as_ref()
                .and_then(|p| p.get(paragraph))
                .map_or_else(|| "1".to_owned(), |(page, format)| format.write(*page)),
            desk_model::Field::PageNumber {
                format: desk_model::NumberFormat::Decimal,
            } => self.page_format.write(self.page),
            desk_model::Field::ObjectMark { object } => {
                if self.object_size(*object).is_some() {
                    OBJECT_CHARACTER.to_string()
                } else {
                    String::new()
                }
            }
            other => other.text(self.page, self.pages),
        }
    }

    /// The width and height of an object in the text, in points.
    pub fn object_size(&self, object: desk_model::NodeId) -> Option<(f32, f32)> {
        let (w, h) = self.objects.as_ref()?.get(&object)?;
        Some((w.to_pt() as f32, h.to_pt() as f32))
    }
}

/// The character that stands for an object in the laid out text: a space
/// that does not break, made as wide as the object.
pub(crate) const OBJECT_CHARACTER: char = '\u{a0}';

/// A paragraph ready for layout: its text with capitalization applied, its
/// character formats and its paragraph format.
#[derive(Clone, Debug, PartialEq)]
pub struct ParagraphText {
    text: String,
    /// The model offset of each character start of the laid out text, and
    /// of its end, when the two texts differ. Empty when they are the same.
    offsets: Vec<(usize, usize)>,
    /// Where text that does not show was left out: the offset in the laid
    /// out text and the model offset where it starts, which a cursor there
    /// stands before (W148).
    gaps: Vec<(usize, usize)>,
    formats: Vec<CharFormat>,
    pub(crate) ranges: Vec<StyledRange>,
    paragraph: ParaFormat,
    label: Option<Label>,
    /// The objects in the text: the format of the mark of each, which is
    /// its own, and its width and height (OBJ-01).
    pub(crate) objects: Vec<(u32, f32, f32)>,
    /// How Screen View shows the paragraph, while the styles resolve
    /// formatting as it does (PXV-01).
    screen: Option<Screen>,
    /// The left and right margins of the page, in points, which decide
    /// a tie near the right edge of the text (step 19o of W1).
    page_margins: (f64, f64),
    /// Whether the paragraph shows in the one before it, whose deleted
    /// break does not show (W148, B-071): it then takes no room of its
    /// own.
    joined: bool,
}

/// What lays out a paragraph as Screen View of Pages 15.4 shows it.
#[derive(Clone, Debug, PartialEq)]
pub struct Screen {
    /// The Text Size, 1 for 100%.
    pub zoom: f32,
    /// The character formatting of the paragraph style as it prints, whose
    /// font and size space the paragraph from its neighbours (step 19i of
    /// W1).
    pub style: CharFormat,
    /// The paragraph formatting as it prints, and the size of its first
    /// text as it prints, which decide whether the label of a list item
    /// moves (step 19k of W1).
    pub printed: ParaFormat,
    /// The size of the first text of the paragraph as it prints.
    pub size: f32,
}

/// A list label as it prints, for Screen View, which moves the label of
/// an item whose text is pushed to a tab stop in print (step 19k of W1).
#[derive(Clone, Debug, PartialEq)]
pub struct PrintedLabel {
    /// The distance from the edge of the text to the label.
    pub position: f32,
    /// The distance from the label to the text.
    pub text_indent: f32,
    /// The size of the paragraph mark, at which a digit measures the room
    /// the label needs (step 19l of W1).
    pub size: f32,
    /// The tab stops and the distance between the default ones.
    pub tab_stops: TabStops,
    /// The distance between the default tab stops.
    pub default_tab_interval: f32,
}

impl ParagraphText {
    /// Prepares a paragraph of a document, resolving its styles.
    pub fn new(styles: &Styles, paragraph: &Paragraph) -> Self {
        Self::new_with(styles, &TextSettings::default(), paragraph)
    }

    /// Prepares a paragraph of a document with the settings of its text:
    /// whether it is hyphenated and has ligatures at all, and the words
    /// never hyphenated.
    pub fn new_with(styles: &Styles, settings: &TextSettings, paragraph: &Paragraph) -> Self {
        Self::new_with_values(styles, settings, paragraph, FieldValues::default())
    }

    /// Prepares a paragraph of a document, as [`ParagraphText::new_with`]
    /// does, with its fields showing these values.
    pub fn new_with_values(
        styles: &Styles,
        settings: &TextSettings,
        paragraph: &Paragraph,
        values: FieldValues,
    ) -> Self {
        let base = styles.resolve_character(paragraph.style(), None, &Default::default());
        let format = styles.resolve_paragraph(paragraph.style(), paragraph.attrs());
        let runs = paragraph.runs().map(|run| {
            let format = styles.resolve_character(paragraph.style(), run.style, &run.attrs);
            (run.text(), format)
        });
        let mut text = Self::from_runs_in(settings, values, format, base, runs);
        text.screen = styles.screen().map(|zoom| {
            let mut printed = styles.clone();
            printed.set_screen(None);
            let size = paragraph
                .runs()
                .next()
                .map(|run| printed.resolve_character(paragraph.style(), run.style, &run.attrs))
                .unwrap_or_else(|| {
                    printed.resolve_character(paragraph.style(), None, &Default::default())
                })
                .font_size
                .to_pt() as f32;
            Screen {
                zoom: zoom as f32,
                style: styles.printed_character(paragraph.style()),
                printed: printed.resolve_paragraph(paragraph.style(), paragraph.attrs()),
                size,
            }
        });
        text
    }

    /// How Screen View shows the paragraph, while the styles resolve
    /// formatting as it does.
    pub fn screen(&self) -> Option<&Screen> {
        self.screen.as_ref()
    }

    /// Sets the left and right margins of the page the paragraph is on,
    /// in points.
    pub fn set_page_margins(&mut self, left: f64, right: f64) {
        self.page_margins = (left, right);
    }

    /// The left and right margins of the page, in points.
    pub fn page_margins(&self) -> (f64, f64) {
        self.page_margins
    }

    /// Marks the paragraph as shown in the one before it, whose deleted
    /// break does not show (W148, B-071).
    pub fn set_joined(&mut self, joined: bool) {
        self.joined = joined;
    }

    /// Whether the paragraph shows in the one before it, and takes no
    /// room of its own.
    pub fn is_joined(&self) -> bool {
        self.joined
    }

    /// Prepares a paragraph of a document that is an item of a list, as
    /// [`Styles::list_items`] numbers them, or not in a list with `None`.
    pub fn new_in_list(styles: &Styles, paragraph: &Paragraph, item: Option<&ListItem>) -> Self {
        Self::new_in_document(styles, &TextSettings::default(), paragraph, item)
    }

    /// Prepares a paragraph of a document, with the settings of its text,
    /// as an item of a list or not in a list with `None`.
    pub fn new_in_document(
        styles: &Styles,
        settings: &TextSettings,
        paragraph: &Paragraph,
        item: Option<&ListItem>,
    ) -> Self {
        Self::new_in_document_with(styles, settings, paragraph, item, FieldValues::default())
    }

    /// Prepares a paragraph of a document, as
    /// [`ParagraphText::new_in_document`] does, with its fields showing
    /// these values.
    pub fn new_in_document_with(
        styles: &Styles,
        settings: &TextSettings,
        paragraph: &Paragraph,
        item: Option<&ListItem>,
        values: FieldValues,
    ) -> Self {
        let text = Self::new_with_values(styles, settings, paragraph, values);
        match item {
            Some(item) => text.with_label(item),
            None => text,
        }
    }

    /// The same paragraph as an item of a list, with the label of the
    /// item. The label takes the font of the first character, at the size
    /// and in the color of its level, without lines or a background.
    pub fn with_label(mut self, item: &ListItem) -> Self {
        let level = &item.definition;
        let first = self
            .ranges
            .first()
            .map_or(&self.formats[0], |r| &self.formats[r.format as usize]);
        let mut format = first.clone();
        let text_size = first.font_size.to_pt() as f32;
        // The label is drawn at the size of the paragraph mark, not of the
        // text (step 19l of W1).
        let mark = self.formats[0].font_size.to_pt();
        let base = if level.scale_with_text { mark } else { 12.0 };
        format.font_size = Length::from_pt(base * f64::from(level.size) / 100.0);
        // Screen View draws it at its printed size, whatever the Text
        // Size, when the text and the mark differ in size.
        if let Some(screen) = &self.screen
            && level.scale_with_text
            && screen.style.font_size.to_pt() as f32 != screen.size
        {
            format.font_size = Length::from_pt(
                screen.style.font_size.to_pt() * f64::from(level.size)
                    / 100.0
                    / f64::from(screen.zoom),
            );
        }
        if let Some(color) = level.color {
            format.color = color;
        }
        format.underline = LineStyle::None;
        format.strikethrough = LineStyle::None;
        format.background = None;
        format.capitalization = Capitalization::None;
        let size = format.font_size.to_pt() as f32;
        let index = match self.formats.iter().position(|f| f == &format) {
            Some(index) => index,
            None => {
                self.formats.push(format);
                self.formats.len() - 1
            }
        } as u32;
        let image = match &level.label {
            ListLabel::Image(picture) => Some((picture.clone(), size)),
            _ => None,
        };
        // Screen View puts the label 18 points on the screen further in at
        // each level, whatever the indents of the list (step 19i of W1).
        // Its text starts 18/17 of the size of the text on the screen after
        // it, or after the label when it is wider; the lines after the
        // first always start there (step 19j, 6,624 positions exact).
        let (indent, text_indent, continuation) = match &self.screen {
            Some(screen) => {
                // 18/17 of the size of the mark on the screen (step 19l).
                let gap = 18.0 / 17.0 * mark as f32;
                (18.0 * f32::from(item.level) / screen.zoom, gap, Some(gap))
            }
            None => (
                level.label_indent.to_pt() as f32,
                level.text_indent.to_pt() as f32,
                None,
            ),
        };
        let printed = self.screen.as_ref().map(|screen| PrintedLabel {
            position: (screen.printed.left_indent + level.label_indent).to_pt() as f32,
            text_indent: level.text_indent.to_pt() as f32,
            size: screen.style.font_size.to_pt() as f32,
            tab_stops: screen.printed.tab_stops.clone(),
            default_tab_interval: screen.printed.default_tab_interval.to_pt() as f32,
        });
        self.label = Some(Label {
            image,
            text: item.label.clone(),
            format: index,
            indent,
            text_indent,
            raise: level.raise.to_pt() as f32,
            continuation,
            text_size,
            mark_size: mark as f32,
            printed,
            followed_by: level.followed_by,
        });
        self
    }

    /// The label, for an item of a list.
    pub fn label(&self) -> Option<&Label> {
        self.label.as_ref()
    }

    /// Prepares text from pieces with resolved formats. `base` is the
    /// format that an empty paragraph takes, for the height of its line.
    pub fn from_runs<'a>(
        paragraph: ParaFormat,
        base: CharFormat,
        runs: impl IntoIterator<Item = (&'a str, CharFormat)>,
    ) -> Self {
        Self::from_runs_with(&TextSettings::default(), paragraph, base, runs)
    }

    /// Prepares text from pieces with resolved formats, with the settings
    /// of the text of its document.
    pub fn from_runs_with<'a>(
        settings: &TextSettings,
        paragraph: ParaFormat,
        base: CharFormat,
        runs: impl IntoIterator<Item = (&'a str, CharFormat)>,
    ) -> Self {
        Self::from_runs_in(settings, FieldValues::default(), paragraph, base, runs)
    }

    /// Prepares text from pieces with resolved formats, with the settings
    /// of the text of its document and the values of its fields. A field
    /// takes the place of its character, whole: an offset inside its text
    /// is the offset of the field.
    pub fn from_runs_in<'a>(
        settings: &TextSettings,
        values: FieldValues,
        paragraph: ParaFormat,
        base: CharFormat,
        runs: impl IntoIterator<Item = (&'a str, CharFormat)>,
    ) -> Self {
        let mut out = Self {
            text: String::new(),
            offsets: Vec::new(),
            gaps: Vec::new(),
            formats: vec![base],
            ranges: Vec::new(),
            paragraph,
            label: None,
            objects: Vec::new(),
            screen: None,
            page_margins: (0.0, 0.0),
            joined: false,
        };
        let mut model_offset = 0;
        let mut transformed = false;
        let mut previous: Option<char> = None;
        // Whether a word came before, for title case (FMT-07).
        let mut first_word = true;
        let hyphenate = out.paragraph.hyphenate && settings.hyphenation;
        for (text, mut format) in runs {
            // Text that does not show is left out (W148).
            if let (Some(hidden), Some(change)) = (&values.hidden, format.change)
                && hidden.contains(&change)
            {
                if out.gaps.last().is_none_or(|g| g.0 != out.text.len()) {
                    out.gaps.push((out.text.len(), model_offset));
                }
                model_offset += text.len();
                transformed = true;
                continue;
            }
            // A document without ligatures has none anywhere (FMT-09).
            if !settings.ligatures {
                format.ligatures = Ligatures::None;
            }
            // Where words may break with a hyphen, by the patterns of
            // their language (TXT-09).
            let hyphens = if hyphenate && format.field.is_none() {
                hyphen_points(text, format.language.tag(), settings)
            } else {
                Vec::new()
            };
            let run_start = model_offset;
            let index = match out.formats.iter().position(|f| f == &format) {
                Some(index) => index,
                None => {
                    out.formats.push(format.clone());
                    out.formats.len() - 1
                }
            } as u32;
            // Pages joins fi and fl in the fonts of the Mac that have those
            // ligatures, ff and ffi in some faces, and ffl in fewer, and no
            // other letters (DOC-05).
            let pages = (format.capitalization == Capitalization::None
                && format.ligatures != Ligatures::None)
                .then(|| pages_font(&format.font_family, format.weight.value(), format.italic))
                .flatten();
            let ligatures = pages.is_some_and(|f| f.ligatures);
            let ff_ligatures = pages.is_some_and(|f| f.ff_ligatures);
            let ffl_ligatures = pages.is_some_and(|f| f.ffl_ligatures);
            let mut chars = text.chars().peekable();
            while let Some(c) = chars.next() {
                if let Some(field) = &format.field {
                    let start = out.text.len();
                    let shown = values.text(field);
                    out.text.push_str(&shown);
                    out.offsets.push((start, model_offset));
                    if !shown.is_empty() {
                        out.push_range(start..out.text.len(), index, false);
                    }
                    if let desk_model::Field::ObjectMark { object } = field
                        && let Some((w, h)) = values.object_size(*object)
                        && !shown.is_empty()
                    {
                        out.objects.push((index, w, h));
                    }
                    model_offset += c.len_utf8();
                    transformed = true;
                    previous = shown.chars().last();
                    continue;
                }
                if hyphens.binary_search(&(model_offset - run_start)).is_ok() {
                    let start = out.text.len();
                    out.text.push(SOFT_HYPHEN);
                    out.offsets.push((start, model_offset));
                    out.push_range(start..out.text.len(), index, false);
                    transformed = true;
                }
                let start = out.text.len();
                let mut ahead = chars.clone();
                let ligature = match (c, ahead.next(), ahead.next()) {
                    ('f', Some('f'), Some('i')) if ff_ligatures => Some((FFI, 3)),
                    ('f', Some('f'), Some('l')) if ffl_ligatures => Some((FFL, 3)),
                    ('f', Some('f'), _) if ff_ligatures => Some((FF, 2)),
                    ('f', Some('i'), _) if ligatures => Some((FI, 2)),
                    ('f', Some('l'), _) if ligatures => Some((FL, 2)),
                    _ => None,
                };
                if let Some((ligature, letters)) = ligature {
                    for _ in 1..letters {
                        previous = chars.next();
                    }
                    out.text.push(ligature);
                    out.offsets.push((start, model_offset));
                    out.push_range(start..out.text.len(), index, false);
                    model_offset += letters;
                    transformed = true;
                    continue;
                }
                let word_start = !previous.is_some_and(char::is_alphanumeric);
                // Title case leaves the short words that join others in
                // lower case, but for the first word (FMT-07).
                let minor = format.capitalization == Capitalization::Title
                    && word_start
                    && c.is_alphanumeric()
                    && !first_word
                    && {
                        let word: String = std::iter::once(c)
                            .chain(chars.clone().take_while(|c| c.is_alphanumeric()))
                            .collect();
                        is_minor_word(&word, format.language.tag())
                    };
                if c.is_alphanumeric() {
                    first_word = false;
                }
                // As in Pages 15.4 (FMT-07), everything but capitals and
                // spaces is drawn small: a space keeps the size of the text.
                let small = format.capitalization == Capitalization::SmallCaps
                    && !c.is_uppercase()
                    && !c.is_whitespace();
                let upper = match format.capitalization {
                    Capitalization::None => false,
                    Capitalization::AllCaps | Capitalization::SmallCaps => true,
                    Capitalization::Title => word_start && !minor,
                    Capitalization::Start => word_start,
                };
                if upper && c.is_lowercase() {
                    out.text.extend(c.to_uppercase());
                    transformed = true;
                } else {
                    out.text.push(c);
                }
                out.offsets.push((start, model_offset));
                out.push_range(start..out.text.len(), index, small);
                model_offset += c.len_utf8();
                previous = Some(c);
            }
        }
        out.offsets.push((out.text.len(), model_offset));
        if !transformed {
            out.offsets.clear();
        }
        out
    }

    fn push_range(&mut self, range: Range<usize>, format: u32, small_caps: bool) {
        match self.ranges.last_mut() {
            Some(last)
                if last.range.end == range.start
                    && last.format == format
                    && last.small_caps == small_caps =>
            {
                last.range.end = range.end;
            }
            _ => self.ranges.push(StyledRange {
                range,
                format,
                small_caps,
            }),
        }
    }

    /// The text as it is laid out, with capitalization applied.
    pub fn text(&self) -> &str {
        &self.text
    }

    /// The width and height of the object whose mark has a format, if
    /// one has it.
    pub(crate) fn object_box(&self, format: u32) -> Option<(f32, f32)> {
        self.objects
            .iter()
            .find(|(f, _, _)| *f == format)
            .map(|&(_, w, h)| (w, h))
    }

    /// The paragraph format.
    pub fn paragraph(&self) -> &ParaFormat {
        &self.paragraph
    }

    /// The paragraph format, to change it for where the paragraph goes, as
    /// the space above a note (EST-13).
    pub fn paragraph_mut(&mut self) -> &mut ParaFormat {
        &mut self.paragraph
    }

    /// The character formats, by index. The first one is the base format
    /// of the paragraph.
    pub fn formats(&self) -> &[CharFormat] {
        &self.formats
    }

    /// The text from `start`, a character boundary of the laid out text,
    /// with offsets that still lead to the model, and without the drop cap
    /// or the list label: what a drop cap leaves to the lines beside it
    /// and under it (PXV-06).
    pub(crate) fn without_start(&self, start: usize) -> Self {
        let text = self.text[start..].to_owned();
        let offsets = if self.offsets.is_empty() {
            text.char_indices()
                .map(|(i, _)| (i, i + start))
                .chain([(text.len(), self.text.len())])
                .collect()
        } else {
            self.offsets
                .iter()
                .filter(|&&(laid, _)| laid >= start)
                .map(|&(laid, model)| (laid - start, model))
                .collect()
        };
        let ranges = self
            .ranges
            .iter()
            .filter(|r| r.range.end > start)
            .map(|r| StyledRange {
                range: r.range.start.max(start) - start..r.range.end - start,
                ..r.clone()
            })
            .collect();
        let mut paragraph = self.paragraph.clone();
        paragraph.drop_cap = None;
        let gaps = self
            .gaps
            .iter()
            .filter(|&&(laid, _)| laid >= start)
            .map(|&(laid, model)| (laid - start, model))
            .collect();
        Self {
            text,
            offsets,
            gaps,
            formats: self.formats.clone(),
            ranges,
            paragraph,
            label: None,
            objects: self.objects.clone(),
            screen: self.screen.clone(),
            page_margins: self.page_margins,
            joined: self.joined,
        }
    }

    /// The index of the format of the character at an offset of the laid
    /// out text.
    pub(crate) fn format_at(&self, offset: usize) -> u32 {
        self.ranges
            .iter()
            .find(|r| r.range.contains(&offset))
            .map_or(0, |r| r.format)
    }

    /// The model offset of an offset in the laid out text.
    pub fn to_model(&self, offset: usize) -> usize {
        if self.offsets.is_empty() {
            return offset;
        }
        if let Ok(i) = self.gaps.binary_search_by_key(&offset, |g| g.0) {
            return self.gaps[i].1;
        }
        let index = self.offsets.partition_point(|&(laid, _)| laid <= offset);
        self.offsets[index.saturating_sub(1)].1
    }
}

/// Whether title case leaves `word` in lower case in `language`, a BCP 47
/// tag: an article, a short preposition or a conjunction, as Pages 15.4
/// leaves them (FMT-07). Pages tells them by the grammar of the sentence;
/// Desk by these lists, of Portuguese and English, both when the language
/// is neither.
fn is_minor_word(word: &str, language: &str) -> bool {
    const PORTUGUESE: &[&str] = &[
        "a", "à", "ao", "aos", "as", "às", "com", "da", "das", "de", "do", "dos", "e", "em", "na",
        "nas", "nem", "no", "nos", "o", "os", "ou", "pela", "pelas", "pelo", "pelos", "por", "sem",
        "um", "uma", "umas", "uns",
    ];
    const ENGLISH: &[&str] = &[
        "a", "an", "and", "as", "at", "but", "by", "for", "in", "nor", "of", "on", "or", "per",
        "the", "to", "via", "vs",
    ];
    let word = word.to_lowercase();
    let primary = language.split(['-', '_']).next().unwrap_or("");
    let lists: &[&[&str]] = match primary {
        "pt" => &[PORTUGUESE],
        "en" => &[ENGLISH],
        _ => &[PORTUGUESE, ENGLISH],
    };
    lists.iter().any(|list| list.contains(&word.as_str()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn format(capitalization: Capitalization) -> CharFormat {
        CharFormat {
            capitalization,
            ..CharFormat::default()
        }
    }

    #[test]
    fn fmt_07_title_case_leaves_short_joining_words_in_lower_case() {
        let title = |text: &str, language: &str| {
            let format = CharFormat {
                capitalization: Capitalization::Title,
                language: desk_model::Language::new(language),
                ..CharFormat::default()
            };
            ParagraphText::from_runs(
                ParaFormat::default(),
                CharFormat::default(),
                [(text, format)],
            )
            .text()
            .to_owned()
        };
        // As Pages 15.4 wrote them.
        assert_eq!(
            title("o livro de receitas da avó e os segredos do mar", "pt-BR"),
            "O Livro de Receitas da Avó e os Segredos do Mar"
        );
        assert_eq!(
            title("the return of the king and a tale of two cities", "en-US"),
            "The Return of the King and a Tale of Two Cities"
        );
        // English has no "do" to leave small, and an undetermined language
        // takes both lists.
        assert_eq!(title("what we do", "en"), "What We Do");
        assert_eq!(title("cidade do porto", "und"), "Cidade do Porto");
    }

    #[test]
    fn pxv_05_start_case_capitalizes_every_word() {
        let text = ParagraphText::from_runs(
            ParaFormat::default(),
            CharFormat::default(),
            [(
                "the return of the king and 'single quotes'",
                format(Capitalization::Start),
            )],
        );
        // As Pages 15.4 drew it: every word, "and" and "of" too.
        assert_eq!(text.text(), "The Return Of The King And 'Single Quotes'");
    }

    #[test]
    fn capitalization_maps_back_to_model_offsets() {
        let text = ParagraphText::from_runs(
            ParaFormat::default(),
            CharFormat::default(),
            [
                ("straße ", format(Capitalization::AllCaps)),
                ("são paulo", format(Capitalization::Title)),
            ],
        );
        assert_eq!(text.text(), "STRASSE São Paulo");
        // "SS" comes from one "ß", which is two bytes in the model.
        assert_eq!(text.to_model(4), 4);
        assert_eq!(text.to_model(5), 4);
        assert_eq!(text.to_model(6), 6);
        assert_eq!(text.to_model(text.text().len()), "straße são paulo".len());
    }

    #[test]
    fn small_caps_mark_all_but_capitals() {
        let text = ParagraphText::from_runs(
            ParaFormat::default(),
            CharFormat::default(),
            [("Ab Cd", format(Capitalization::SmallCaps))],
        );
        assert_eq!(text.text(), "AB CD");
        let small: Vec<_> = text.ranges.iter().map(|r| r.small_caps).collect();
        assert_eq!(small, [false, true, false, true]);
    }

    #[test]
    fn identical_text_keeps_offsets() {
        let text = ParagraphText::from_runs(
            ParaFormat::default(),
            CharFormat::default(),
            [("abc", CharFormat::default())],
        );
        assert_eq!(text.to_model(2), 2);
        assert_eq!(text.ranges.len(), 1);
        assert_eq!(text.formats().len(), 1);
    }

    #[test]
    fn w094_a_page_number_in_digits_shows_the_format_of_its_section() {
        use desk_model::{Field, NumberFormat};
        let values = FieldValues {
            page: 12,
            page_format: NumberFormat::UpperRoman,
            ..FieldValues::default()
        };
        assert_eq!(values.text(&Field::PAGE_NUMBER), "XII");
        // One with a format of its own keeps it.
        let own = Field::PageNumber {
            format: NumberFormat::LowerAlpha,
        };
        assert_eq!(values.text(&own), "l");
        assert_eq!(values.text(&Field::PAGE_COUNT), "1");
        // The page of a paragraph, in a table of contents, as its section
        // writes it.
        let paragraph = desk_model::Document::new_word_processing().new_id();
        let values = FieldValues {
            pages_of: Some(std::sync::Arc::new(
                [(paragraph, (4, NumberFormat::LowerRoman))]
                    .into_iter()
                    .collect(),
            )),
            ..FieldValues::default()
        };
        assert_eq!(values.text(&Field::PageOf { paragraph }), "iv");
    }

    #[test]
    fn est_27_a_field_shows_its_value_whole() {
        let mut field = format(Capitalization::None);
        field.field = Some(desk_model::Field::PAGE_NUMBER);
        let text = ParagraphText::from_runs_in(
            &TextSettings::default(),
            FieldValues {
                page: 12,
                pages: 20,
                page_format: desk_model::NumberFormat::Decimal,
                notes: None,
                pages_of: None,
                objects: None,
                hidden: None,
            },
            ParaFormat::default(),
            CharFormat::default(),
            [
                ("p. ", CharFormat::default()),
                ("\u{fffc}", field),
                (".", CharFormat::default()),
            ],
        );
        assert_eq!(text.text(), "p. 12.");
        assert_eq!(text.to_model(3), 3);
        assert_eq!(text.to_model(4), 3);
        assert_eq!(text.to_model(5), 6);
    }
}

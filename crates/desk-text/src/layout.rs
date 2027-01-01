// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Paragraph layout on top of Parley.
//!
//! Parley shapes the text, picks the fonts, places the glyphs and aligns
//! each line. Desk decides where each line ends, as the proof of concept
//! of pull request 5 settled (see `docs/project-log.md`): that keeps hyphens, the space
//! around wrapped objects and the rules that must match Pages in our code.

use std::collections::HashMap;
use std::ops::Range;
use std::sync::Arc;

use desk_model::{Baseline, CharFormat, Ligatures, LineStyle, Rgba, Shadow};
use parley::style::{FontFamily, FontStyle, FontWeight, Language, LineHeight, StyleProperty};
use parley::{FontContext, Layout, LayoutContext, VerticalAlign};

use crate::annotations::Annotation;
use crate::breaking::Breaking;
use crate::describing::Describing;
use crate::font::Font;
use crate::fonts::{FontChoice, FontMatch, choose, pages_font};
use crate::input::{ObjectBox, ParagraphText, SMALL_CAPS_SCALE};
use crate::kept::Kept;
use crate::line_tabs::tab_ruler;
use crate::measured::Measured;
use crate::space::LineSpace;

/// U+00AD SOFT HYPHEN: a place where a word may break, with a hyphen drawn
/// at the end of the line when it does.
pub const SOFT_HYPHEN: char = '\u{ad}';

/// The size of superscripts and subscripts, relative to the font size, as
/// measured in Pages (FMT-06).
pub const SCRIPT_SCALE: f32 = 2.0 / 3.0;

/// The width that a list label is laid out in, wider than any label.
pub(crate) const LABEL_ROOM: f32 = 10_000.0;

/// The narrowest piece of a line that is worth filling.
pub const MIN_SEGMENT_WIDTH: f32 = 18.0;

/// One glyph, in the coordinates of the layout.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Glyph {
    /// The glyph identifier in its font.
    pub id: u32,
    /// The position of its origin, on the baseline.
    pub x: f32,
    /// The position of its baseline.
    pub y: f32,
}

/// A line drawn with the text: an underline or a strikethrough.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Decoration {
    /// Where it starts.
    pub x0: f32,
    /// Where it ends.
    pub x1: f32,
    /// The center of the line, or of the first line when it is double.
    pub y: f32,
    /// The thickness.
    pub thickness: f32,
    /// One line or two.
    pub style: LineStyle,
    /// The color.
    pub color: Rgba,
}

/// Glyphs in one font, size and format.
#[derive(Clone, Debug)]
pub struct GlyphRun {
    /// The font.
    pub font: Font,
    /// The font size, in points.
    pub size: f32,
    /// The index of the character format in [`ParagraphText::formats`].
    pub format: u32,
    /// The color of the text (FMT-11).
    pub color: Rgba,
    /// The text that the glyphs draw, for the text of a PDF: ligatures
    /// stand for the letters they join.
    pub text: String,
    /// The clusters of the text, in order: how many bytes of `text` each
    /// draws with how many glyphs. Empty when the glyphs cannot be told
    /// apart.
    pub clusters: Vec<(u32, u32)>,
    /// The glyphs.
    pub glyphs: Vec<Glyph>,
    /// Where the run starts.
    pub x: f32,
    /// The width of the run.
    pub advance: f32,
    /// The baseline of the run, shifted for superscripts and subscripts.
    pub baseline: f32,
    /// The line around the glyphs (FMT-04).
    pub outline: Option<desk_model::TextOutline>,
    /// The shadow under the run (FMT-03).
    pub shadow: Option<Shadow>,
    /// The color behind the run, over the height of the line (FMT-20).
    pub background: Option<Rgba>,
    /// A gradient or picture that fills the glyphs in place of the color
    /// (PXV-04).
    pub fill: Option<desk_model::Fill>,
    /// Whether the fill runs across the whole page (W052).
    pub fill_page: bool,
}

/// One line of a paragraph, or one piece of a line beside a wrapped object.
#[derive(Clone, Debug)]
pub struct Line {
    /// The text of the line, as model offsets in the paragraph.
    pub range: Range<usize>,
    /// The left edge of the space the line was given.
    pub x: f32,
    /// The width of the space the line was given.
    pub width: f32,
    /// The width that the text of the line takes before justification, a
    /// hyphen included and trailing spaces left out.
    pub advance: f32,
    /// The top of the line.
    pub top: f32,
    /// The distance from this line's top to the next line's top.
    pub height: f32,
    /// The baseline.
    pub baseline: f32,
    /// The bottom of the text: the baseline plus the descent, without the
    /// leading or any extra space below.
    pub text_bottom: f32,
    /// The glyphs, in runs.
    pub runs: Vec<GlyphRun>,
    /// Underlines and strikethroughs.
    pub decorations: Vec<Decoration>,
    /// Whether the line ends at a soft hyphen, with a hyphen drawn.
    pub hyphenated: bool,
    /// Where a text cursor stands at each place it can stop on the line:
    /// a model offset in the paragraph and the distance from the left of
    /// the paragraph, ordered by offset. The end of the line is the last.
    pub carets: Vec<(usize, f32)>,
    /// From the left of the paragraph, where the label of a list item is,
    /// on the first line of the item: what a drag moves to another level
    /// (LST-02).
    pub label: Option<Range<f32>>,
    /// The picture of an image bullet on the first line of an item
    /// (LST-03).
    pub label_image: Option<LabelImage>,
    /// The shape behind the letters of a drop cap, on the first line of
    /// its paragraph (PXV-06).
    pub drop_cap_shape: Option<DropCapBox>,
}

/// The shape behind the letters of a drop cap, where it is drawn: from
/// the left and the top of the paragraph, as glyphs are placed.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DropCapBox {
    /// The left edge.
    pub x: f32,
    /// The top edge.
    pub y: f32,
    /// The width.
    pub width: f32,
    /// The height.
    pub height: f32,
    /// The radius of the corners.
    pub radius: f32,
    /// Its colors and line.
    pub shape: desk_model::DropCapShape,
}

/// The picture of an image bullet, where it is drawn: from the left and
/// the top of the paragraph, as glyphs are placed.
#[derive(Clone, Debug, PartialEq)]
pub struct LabelImage {
    /// The picture.
    pub picture: desk_model::Picture,
    /// The left edge.
    pub x: f32,
    /// The top edge.
    pub y: f32,
    /// The width.
    pub width: f32,
    /// The height.
    pub height: f32,
}

impl Line {
    /// Where a cursor before `offset` stands on the line: the nearest
    /// place it can stop at or before the offset.
    pub fn caret_x(&self, offset: usize) -> f32 {
        let at = self.carets.partition_point(|&(o, _)| o <= offset);
        match at {
            0 => self.carets.first().map_or(self.x, |c| c.1),
            i => self.carets[i - 1].1,
        }
    }

    /// The offset of the place on the line nearest to `x`.
    pub fn offset_at(&self, x: f32) -> usize {
        self.carets
            .iter()
            .min_by(|a, b| (a.1 - x).abs().total_cmp(&(b.1 - x).abs()))
            .map_or(self.range.start, |c| c.0)
    }
}

/// A laid out paragraph.
#[derive(Clone, Debug)]
pub struct ParagraphLayout {
    /// The lines, top to bottom and left to right.
    pub lines: Vec<Line>,
    /// The top of the paragraph.
    pub top: f32,
    /// The bottom of the last line.
    pub bottom: f32,
}

/// The size of the space that stands for an object in the text, small
/// enough for the width of the space to be nothing beside the object's.
const OBJECT_FONT_SIZE: f32 = 0.01;

/// The fonts and scratch space for laying out text. Make one and keep it:
/// loading the system fonts is the slow part.
pub struct TextSystem {
    fonts: FontContext,
    layouts: LayoutContext<u32>,
    /// The font chosen for each family named so far.
    choices: HashMap<Arc<str>, FontChoice>,
    /// The metrics of each font, by family, weight and slant, at a size of
    /// one point, for Screen View (PXV-01).
    pub(crate) unit_metrics: HashMap<(Arc<str>, u16, bool), parley::FontMetrics>,
    /// The width of the digit 2 of each font, in ems.
    pub(crate) digit_widths: HashMap<(Arc<str>, u16, bool), f32>,
    /// How each character of each font kerns with a space after it, in
    /// ems.
    pub(crate) space_kerns: HashMap<(Arc<str>, u16, bool, char), f32>,
    /// Whether text is laid out for vertical lines, with the vertical
    /// forms of the font (W071).
    vertical: bool,
    /// The paragraphs shaped so far, by a hash of their text and formats:
    /// an edit lays the whole document out again, and shaping each of its
    /// paragraphs again was most of the time of a key in a long document
    /// (B-059).
    shaped: Kept<Shaping, Layout<u32>>,
    /// The paragraphs laid out so far in a column of a width with
    /// nothing in it, by a hash of their text and formats, with the width
    /// in its bits and whether the lines were vertical (B-059).
    columns: Kept<(ParagraphText, u32, bool), ParagraphLayout>,
    /// Which fonts lay out text: another number each time that they change,
    /// and in each system.
    epoch: u64,
}

/// The next number for [`TextSystem::fonts_now`].
fn next_epoch() -> u64 {
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
}

/// What shaping a paragraph depends on, besides the fonts.
#[derive(PartialEq)]
pub(crate) struct Shaping {
    text: String,
    formats: Vec<CharFormat>,
    ranges: Vec<crate::input::StyledRange>,
    rtl: bool,
    objects: Vec<(u32, ObjectBox)>,
    vertical: bool,
}

impl Default for TextSystem {
    fn default() -> Self {
        Self::new()
    }
}

impl TextSystem {
    /// Loads the system fonts through fontconfig, and the fonts that Desk
    /// brings for those of the Mac that no free font has the metrics of.
    pub fn new() -> Self {
        let mut system = Self {
            fonts: FontContext::new(),
            layouts: LayoutContext::new(),
            choices: HashMap::new(),
            unit_metrics: HashMap::new(),
            digit_widths: HashMap::new(),
            space_kerns: HashMap::new(),
            shaped: Kept::new(),
            columns: Kept::new(),
            vertical: false,
            epoch: next_epoch(),
        };
        for data in crate::fonts::BUNDLED {
            system.add_fonts(data.to_vec());
        }
        system
    }

    /// Lays out text from now on for vertical lines, or not, and gives
    /// back whether it did before (W071). Vertical lines take the forms of
    /// the font that stand upright in them: the punctuation of Chinese
    /// and Japanese, the small kana, the long vowel mark.
    pub fn set_vertical(&mut self, vertical: bool) -> bool {
        std::mem::replace(&mut self.vertical, vertical)
    }

    /// Adds the fonts of a font file to those that lay out text, as if
    /// they were installed, such as the test fonts of the corpus. Gives
    /// back how many fonts the data held.
    pub fn add_fonts(&mut self, data: Vec<u8>) -> usize {
        let blob = parley::fontique::Blob::new(std::sync::Arc::new(data));
        let added = self.fonts.collection.register_fonts(blob, None);
        // A family chosen before may now be installed, and what was
        // measured of it was measured with the font that stood for it.
        self.choices.clear();
        self.unit_metrics.clear();
        self.digit_widths.clear();
        self.space_kerns.clear();
        self.forget_shaped();
        added.iter().map(|(_, fonts)| fonts.len()).sum()
    }

    /// The font that lays out a family: the family itself when it is
    /// installed, or the free font that stands for it (DOC-05).
    pub fn font_choice(&mut self, family: &str) -> FontChoice {
        if let Some(choice) = self.choices.get(family) {
            return choice.clone();
        }
        let collection = &mut self.fonts.collection;
        // The family from a PostScript name may be spaced otherwise than
        // the installed one: DeskSansSpace60 for "DeskSans Space60".
        let squeezed = |name: &str| -> String {
            name.chars()
                .filter(|c| !c.is_whitespace())
                .flat_map(char::to_lowercase)
                .collect()
        };
        let installed = if collection.family_id(family).is_none() {
            let want = squeezed(family);
            collection
                .family_names()
                .find(|name| squeezed(name) == want)
                .map(str::to_owned)
        } else {
            None
        };
        let choice = match installed {
            Some(name) => FontChoice {
                requested: family.into(),
                used: name.into(),
                kind: FontMatch::Installed,
            },
            None => choose(family, |name| collection.family_id(name).is_some()),
        };
        self.choices.insert(family.into(), choice.clone());
        choice
    }

    /// The bytes of the font file that lays out a family in a weight and
    /// slant, for the fonts that an EPUB carries (W032): none when the
    /// face is one of a collection of several, which a book cannot name.
    pub fn font_file(&mut self, family: &str, weight: u16, italic: bool) -> Option<Vec<u8>> {
        use parley::fontique::{FontStyle, FontWeight, FontWidth};
        let used = self.font_choice(family).used;
        let collection = &mut self.fonts.collection;
        let id = collection.family_id(&used)?;
        let info = collection.family(id)?;
        let style = if italic {
            FontStyle::Italic
        } else {
            FontStyle::Normal
        };
        let font = info.match_font(
            FontWidth::NORMAL,
            style,
            FontWeight::new(f32::from(weight)),
            false,
        )?;
        if font.index() != 0 {
            return None;
        }
        let blob = font.load(None)?;
        let data: &[u8] = blob.as_ref();
        (!data.starts_with(b"ttcf")).then(|| data.to_vec())
    }

    /// Forgets the fonts chosen so far, so that [`TextSystem::substitutions`]
    /// lists only those of the documents laid out from now on. The system
    /// fonts stay loaded.
    pub fn forget_choices(&mut self) {
        self.choices.clear();
        self.forget_shaped();
    }

    /// Forgets the paragraphs shaped so far, whose fonts may have changed.
    fn forget_shaped(&mut self) {
        self.shaped.clear();
        self.columns.clear();
        self.epoch = next_epoch();
    }

    /// What a layout depends on besides the text: the fonts, by a number that
    /// changes with them, and whether the lines are vertical. A layout made
    /// with the same is the same.
    pub fn fonts_now(&self) -> (u64, bool) {
        (self.epoch, self.vertical)
    }

    /// A paragraph laid out at the top of a column of a width with
    /// nothing in it, as pagination lays out each paragraph before it
    /// places its lines: from those laid out before when it was laid out
    /// already, so that a key in a long document lays out again only the
    /// paragraph it changed (B-059).
    pub fn layout_in_column(&mut self, text: &ParagraphText, width: f32) -> ParagraphLayout {
        use std::hash::{Hash, Hasher};
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        text.text().hash(&mut hasher);
        text.formats().hash(&mut hasher);
        text.paragraph().hash(&mut hasher);
        width.to_bits().hash(&mut hasher);
        let hash = hasher.finish();
        let key = (text.clone(), width.to_bits(), self.vertical);
        if let Some(laid) = self.columns.get(hash, &key) {
            return laid;
        }
        let laid = self.layout(text, &crate::Column::new(width), 0.0);
        self.columns.insert(hash, key, laid.clone());
        laid
    }

    /// A paragraph shaped as one line, from those shaped before when it
    /// was shaped already (B-059).
    fn shaped(&mut self, text: &ParagraphText) -> Layout<u32> {
        use std::hash::{Hash, Hasher};
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        text.text().hash(&mut hasher);
        text.formats().hash(&mut hasher);
        self.vertical.hash(&mut hasher);
        let hash = hasher.finish();
        let key = Shaping {
            text: text.text().to_owned(),
            formats: text.formats().to_vec(),
            ranges: text.ranges.clone(),
            rtl: text.paragraph().direction.is_rtl(),
            objects: text.objects.clone(),
            vertical: self.vertical,
        };
        if let Some(layout) = self.shaped.get(hash, &key) {
            return layout;
        }
        let layout = self.build(text);
        self.shaped.insert(hash, key, layout.clone());
        layout
    }

    /// The families laid out so far with another font, by name: what the
    /// Warnings window lists.
    pub fn substitutions(&self) -> Vec<FontChoice> {
        let mut out: Vec<FontChoice> = self
            .choices
            .values()
            .filter(|c| c.is_substitution())
            .cloned()
            .collect();
        out.sort_by(|a, b| a.requested.cmp(&b.requested));
        out
    }

    pub(crate) fn build(&mut self, text: &ParagraphText) -> Layout<u32> {
        let formats = text.formats();
        let families: Vec<Arc<str>> = formats
            .iter()
            .map(|f| self.font_choice(&f.font_family).used)
            .collect();
        let mut builder = self
            .layouts
            // Font metrics rounded to whole points, as Pages lays out lines.
            .ranged_builder(&mut self.fonts, text.text(), 1.0, true);
        // The paragraph sets its direction, as Pages does: a paragraph
        // from left to right that starts with a Hebrew word stays so
        // (W071).
        builder.set_base_direction(if text.paragraph().direction.is_rtl() {
            parley::BaseDirection::Rtl
        } else {
            parley::BaseDirection::Ltr
        });
        for property in properties(&formats[0], &families[0], false, self.vertical) {
            builder.push_default(property);
        }
        builder.push_default(StyleProperty::Brush(0));
        // Every line is laid out at the height of its fonts, and the
        // spacing of the paragraph is applied when the lines are placed.
        builder.push_default(StyleProperty::LineHeight(LineHeight::MetricsRelative(1.0)));
        for range in &text.ranges {
            if range.format == 0 && !range.small_caps {
                continue;
            }
            let index = range.format as usize;
            for property in properties(
                &formats[index],
                &families[index],
                range.small_caps,
                self.vertical,
            ) {
                builder.push(property, range.range.clone());
            }
            builder.push(StyleProperty::Brush(range.format), range.range.clone());
        }
        // An object in the text is a tiny space, spaced out to its
        // width (OBJ-01).
        for range in &text.ranges {
            if let Some(ObjectBox { width, .. }) = text.object_box(range.format) {
                builder.push(
                    StyleProperty::FontSize(OBJECT_FONT_SIZE),
                    range.range.clone(),
                );
                builder.push(StyleProperty::LetterSpacing(width), range.range.clone());
            }
        }
        // A place where a word may break draws nothing, so tracking adds
        // no space there.
        for (at, _) in text.text().match_indices(SOFT_HYPHEN) {
            builder.push(
                StyleProperty::LetterSpacing(0.0),
                at..at + SOFT_HYPHEN.len_utf8(),
            );
        }
        builder.build(text.text())
    }

    /// Lays out a paragraph in a space, starting at `top`.
    pub fn layout(
        &mut self,
        text: &ParagraphText,
        space: &dyn LineSpace,
        top: f32,
    ) -> ParagraphLayout {
        // A drop cap, which a list item does not have (PXV-06).
        if let Some(cap) = text.paragraph().drop_cap
            && text.label().is_none()
            && let Some(laid) = self.layout_drop_cap(text, cap, space, top)
        {
            return laid;
        }
        let mut format = text.paragraph().clone();
        // From right to left, the label and the indents of a list item are
        // worked out as from left to right, with the sides swapped, and
        // swapped back after (W071).
        let rtl = format.direction.is_rtl();
        if rtl {
            std::mem::swap(&mut format.left_indent, &mut format.right_indent);
        }
        let label = self.lay_label(text, space, &mut format);
        if rtl {
            std::mem::swap(&mut format.left_indent, &mut format.right_indent);
        }
        let mut layout = self.shaped(text);
        let measured = Measured::new(self, text, &mut layout);
        let hidden_stop = label.as_ref().and_then(|label| label.hidden_stop);
        let ruler = tab_ruler(text, &mut format, space.width(), hidden_stop);
        let breaking = Breaking {
            text,
            format: &format,
            space,
            measured: &measured,
            ruler: &ruler,
            breaks: measured.breaks(),
        };
        let placed = breaking.lines(&mut layout, top);

        let describing = Describing {
            text,
            measured: &measured,
            ruler: &ruler,
            alignment: format.alignment,
        };
        let mut lines = Vec::with_capacity(placed.len());
        // The marks and readings of each line, laid out once the lines are
        // (W071).
        let mut annotations: Vec<(usize, Annotation)> = Vec::new();
        for (index, (line, place)) in layout.lines().zip(&placed).enumerate() {
            let (line, own) = describing.line(&line, place);
            lines.push(line);
            annotations.extend(own.into_iter().map(|annotation| (index, annotation)));
        }
        // After the text of their lines, so that what looks for the runs
        // of the text, leaders and the hyphen among them, finds them
        // first.
        for (index, annotation) in annotations {
            let runs = self.annotation_runs(&annotation, text);
            if let Some(line) = lines.get_mut(index) {
                line.runs.extend(runs);
            }
        }
        if let Some(label) = label {
            label.put(&mut lines, space.width(), rtl);
        }
        let bottom = lines.last().map_or(top, |l| l.top + l.height);
        ParagraphLayout { lines, top, bottom }
    }
}

/// The Parley style of a character format.
///
/// Superscripts and subscripts are shifted once the line is laid out, by
/// [`script_shift`], since Parley rounds shifts to whole points.
/// `family` is the font chosen for the family of the format.
fn properties<'a>(
    format: &'a CharFormat,
    family: &'a str,
    small_caps: bool,
    vertical: bool,
) -> Vec<StyleProperty<'a, u32>> {
    let mut size = format.font_size.to_pt() as f32;
    let raise = format.baseline_shift.to_pt() as f32;
    if format.baseline != Baseline::Normal {
        size *= SCRIPT_SCALE;
    }
    if small_caps {
        size *= SMALL_CAPS_SCALE;
    }
    let mut properties = vec![
        StyleProperty::FontFamily(FontFamily::named(family)),
        StyleProperty::FontSize(size),
        StyleProperty::FontWeight(FontWeight::new(f32::from(format.weight.value()))),
        StyleProperty::FontStyle(if format.italic {
            FontStyle::Italic
        } else {
            FontStyle::Normal
        }),
        StyleProperty::VerticalAlign(VerticalAlign::length(raise)),
    ];
    let pages = pages_font(&format.font_family, format.weight.value(), format.italic);
    // A family laid out as in Pages spaces its letters so that its lines
    // are as wide as there, whatever font stands for it (DOC-05).
    let spacing = format.tracking as f32 / 1000.0 + pages.map_or(0.0, |f| f.spacing);
    if spacing != 0.0 {
        properties.push(StyleProperty::LetterSpacing(spacing * size));
    }
    properties.push(StyleProperty::FontFeatures(parley::FontFeatures::Source(
        font_features(format, pages.is_some(), vertical).into(),
    )));
    if format.language.tag() != "und"
        && let Ok(language) = Language::parse(format.language.tag())
    {
        properties.push(StyleProperty::Locale(Some(language)));
    }
    properties
}

/// The features of the font for a format, in the syntax of CSS
/// `font-feature-settings` (FMT-08, FMT-09). In the fonts of Pages, the
/// default ligatures are made with the text (DOC-05), and the font makes
/// none of its own. Vertical lines take the vertical forms of the font
/// (W071).
fn font_features(format: &CharFormat, pages: bool, vertical: bool) -> String {
    let mut features: Vec<String> = Vec::new();
    if vertical {
        features.push("\"vert\" 1".into());
    }
    if pages || format.ligatures == Ligatures::None {
        features.push("\"liga\" 0".into());
        features.push("\"clig\" 0".into());
    }
    if format.ligatures == Ligatures::All {
        features.push("\"dlig\" 1".into());
    }
    for feature in format.font_features.features() {
        features.push(format!("\"{}\" {}", feature.tag(), feature.value));
    }
    features.join(", ")
}

#[cfg(test)]
mod letters_tests {
    use super::*;

    #[test]
    fn w071_vertical_lines_take_the_vertical_forms_of_the_font() {
        let format = CharFormat::default();
        assert!(font_features(&format, false, true).contains("\"vert\" 1"));
        assert!(!font_features(&format, false, false).contains("vert"));
        let mut system = TextSystem::new();
        assert!(!system.set_vertical(true));
        assert!(system.set_vertical(false));
    }
}

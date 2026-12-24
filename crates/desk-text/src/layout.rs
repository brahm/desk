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

use desk_model::{
    Alignment, Baseline, CharFormat, LINE_BREAK, Ligatures, LineSpacing, LineStyle, Rgba, Shadow,
    TabStops,
};
use icu_segmenter::LineSegmenter;
use icu_segmenter::options::LineBreakOptions;
use parley::layout::{BreakReason, BreakerState};
use parley::style::{FontFamily, FontStyle, FontWeight, Language, LineHeight, StyleProperty};
use parley::{
    AlignmentOptions, FontContext, FontData, Layout, LayoutContext, PositionedLayoutItem,
    VerticalAlign,
};

use crate::fonts::{FontChoice, FontMatch, PagesFont, choose, pages_font};
use crate::input::{FF, FFI, FFL, FI, FL, ObjectBox, ParagraphText, SMALL_CAPS_SCALE};
use crate::space::LineSpace;
use crate::tabs::{Piece, TabPlace, TabRuler};

/// U+00AD SOFT HYPHEN: a place where a word may break, with a hyphen drawn
/// at the end of the line when it does.
pub const SOFT_HYPHEN: char = '\u{ad}';

/// The size of superscripts and subscripts, relative to the font size, as
/// measured in Pages (FMT-06).
pub const SCRIPT_SCALE: f32 = 2.0 / 3.0;

/// The width that a list label is laid out in, wider than any label.
const LABEL_ROOM: f32 = 10_000.0;

/// The narrowest piece of a line that is worth filling.
pub const MIN_SEGMENT_WIDTH: f32 = 18.0;

/// How far down a line looks for a free piece before it gives up and
/// overflows, in steps of a point: counted, as far down a point added to
/// a position may change nothing.
const MAX_SEARCH: u32 = 10_000;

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
    pub font: FontData,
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
    /// Drawn as an outline (FMT-04).
    pub outline: bool,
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
    unit_metrics: HashMap<(Arc<str>, u16, bool), parley::FontMetrics>,
    /// The width of the digit 2 of each font, in ems.
    digit_widths: HashMap<(Arc<str>, u16, bool), f32>,
    /// How each character of each font kerns with a space after it, in
    /// ems.
    space_kerns: HashMap<(Arc<str>, u16, bool, char), f32>,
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
}

/// What a text system keeps of the paragraphs laid out, by a hash, up to
/// [`KEPT_MAX`]: past it, the half used longest ago is forgotten, so that
/// a document longer than that still finds most of its paragraphs
/// (B-059).
struct Kept<K, V> {
    entries: HashMap<u64, Vec<(K, V, u64)>>,
    count: usize,
    /// Counts the uses, which date each entry.
    clock: u64,
}

impl<K: PartialEq, V: Clone> Kept<K, V> {
    fn new() -> Self {
        Self {
            entries: HashMap::new(),
            count: 0,
            clock: 0,
        }
    }

    fn clear(&mut self) {
        self.entries.clear();
        self.count = 0;
    }

    fn get(&mut self, hash: u64, key: &K) -> Option<V> {
        self.clock += 1;
        let clock = self.clock;
        let (_, value, used) = self
            .entries
            .get_mut(&hash)?
            .iter_mut()
            .find(|(k, _, _)| k == key)?;
        *used = clock;
        Some(value.clone())
    }

    fn insert(&mut self, hash: u64, key: K, value: V) {
        if self.count >= KEPT_MAX {
            let mut uses: Vec<u64> = self
                .entries
                .values()
                .flat_map(|e| e.iter().map(|(_, _, used)| *used))
                .collect();
            let middle = uses.len() / 2;
            let (_, &mut median, _) = uses.select_nth_unstable(middle);
            for entries in self.entries.values_mut() {
                entries.retain(|(_, _, used)| *used > median);
            }
            self.entries.retain(|_, e| !e.is_empty());
            self.count = self.entries.values().map(Vec::len).sum();
        }
        self.clock += 1;
        self.count += 1;
        self.entries
            .entry(hash)
            .or_default()
            .push((key, value, self.clock));
    }
}

/// What shaping a paragraph depends on, besides the fonts.
#[derive(PartialEq)]
struct Shaping {
    text: String,
    formats: Vec<CharFormat>,
    ranges: Vec<crate::input::StyledRange>,
    rtl: bool,
    objects: Vec<(u32, ObjectBox)>,
    vertical: bool,
}

/// The most paragraphs kept laid out, and kept shaped: those of a long
/// book, a few hundred bytes each but for their glyphs. Past it, the half
/// used longest ago is forgotten.
const KEPT_MAX: usize = 20_000;

impl Default for TextSystem {
    fn default() -> Self {
        Self::new()
    }
}

/// A shaped cluster of the unbroken paragraph: where it starts, how wide
/// it is and which shaped run it came from.
struct Cluster {
    start: usize,
    advance: f32,
    run: usize,
    /// How it kerns with a space after it, when a tab or the end of the
    /// paragraph follows it (step 19n of W1).
    kern: f32,
}

/// The box of a run on a line, in whole points as Pages rounds it: how far
/// it reaches over and under the baseline, its leading and its descent.
#[derive(Clone, Copy)]
struct RunBox {
    over: f32,
    under: f32,
    leading: f32,
    /// The part of the leading that a multiple of line spacing leaves as
    /// it is: all of it under the text, none of it over the text, which
    /// Pages scales with the line, as the font has it, before it is
    /// rounded to a whole point (FMT-14).
    fixed: f32,
    descent: f32,
    /// How much lower than `over` Pages 15.4 puts the baseline: it keeps
    /// the box of the line on whole points, but sets the text on the
    /// bottom of the box with the unrounded descent and leading under it
    /// (B-020). It can be negative.
    rise: f32,
}

impl RunBox {
    fn max(self, other: Self) -> Self {
        Self {
            over: self.over.max(other.over),
            under: self.under.max(other.under),
            leading: self.leading.max(other.leading),
            fixed: self.fixed.max(other.fixed),
            descent: self.descent.max(other.descent),
            // The rise of the run whose ascent sets the baseline.
            rise: if other.over > self.over {
                other.rise
            } else if self.over > other.over {
                self.rise
            } else {
                self.rise.max(other.rise)
            },
        }
    }
}

/// What a line was committed with, kept to describe it afterwards.
struct Placed {
    x: f32,
    width: f32,
    top: f32,
    height: f32,
    /// Where the text of the line was committed, and its box: the
    /// baseline is `text_top + over`. No box for a line without text.
    text_top: f32,
    line_box: Option<RunBox>,
    hyphenated: bool,
    hyphen: Option<(FontData, f32, u32, f32)>,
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

    /// Sets the space before and after a paragraph as Screen View of
    /// Pages 15.4 shows it, while the styles resolve formatting as it
    /// does, and leaves it as it is otherwise. The space between two
    /// paragraphs is the larger of the two, in steps of a quarter of the
    /// line of the font and size of the paragraph style without its
    /// leading, on the screen: as many as the space holds quarters of that
    /// line in print, rounded half down, at most four (step 19i of W1,
    /// 1,426 gaps exact).
    pub fn screen_spacing(&mut self, text: &mut ParagraphText) {
        let Some(screen) = text.screen().cloned() else {
            return;
        };
        let size = screen.style.font_size.to_pt() as f32;
        let Some(metrics) = self.unit_metrics(&screen.style) else {
            return;
        };
        let line = |size: f32| {
            let scaled = parley::FontMetrics {
                ascent: metrics.ascent * size,
                descent: metrics.descent * size,
                leading: metrics.leading * size,
                ..metrics
            };
            screen_line(&screen.style, size, &scaled, 1.0).height()
        };
        let printed = line(size);
        let shown =
            line(desk_model::screen_font_size(f64::from(size)) as f32 * screen.zoom) / screen.zoom;
        let steps = |space: desk_model::Length| {
            let space = space.to_pt() as f32;
            if space <= 0.0 || printed <= 0.0 {
                return 0.0;
            }
            (4.0 * space / printed - 0.5).ceil().clamp(0.0, 4.0)
        };
        let format = text.paragraph_mut();
        let step = shown / 4.0;
        format.space_before =
            desk_model::Length::from_pt(f64::from(steps(format.space_before) * step));
        format.space_after =
            desk_model::Length::from_pt(f64::from(steps(format.space_after) * step));
    }

    /// The width of the digit 2 in the font of a format, at its size: the
    /// room a list label needs before its text (step 19k of W1).
    fn digit_width(&mut self, format: &CharFormat) -> f32 {
        let key = (
            format.font_family.clone(),
            format.weight.value(),
            format.italic,
        );
        let size = format.font_size.to_pt() as f32;
        if let Some(em) = self.digit_widths.get(&key) {
            return em * size;
        }
        let mut sized = format.clone();
        sized.font_size = desk_model::Length::from_pt(100.0);
        let probe = ParagraphText::from_runs(
            desk_model::ParaFormat::default(),
            sized.clone(),
            [("2", sized)],
        );
        let em = self
            .layout(&probe, &crate::space::Column::new(LABEL_ROOM), 0.0)
            .lines
            .first()
            .map_or(0.0, |line| line.advance / 100.0);
        self.digit_widths.insert(key, em);
        em * size
    }

    /// How a character in the font of a format kerns with a space after
    /// it, at `size` (step 19n of W1).
    fn space_kern(&mut self, format: &CharFormat, c: char, size: f32) -> f32 {
        let key = (
            format.font_family.clone(),
            format.weight.value(),
            format.italic,
            c,
        );
        if let Some(em) = self.space_kerns.get(&key) {
            return em * size;
        }
        let mut sized = format.clone();
        sized.font_size = desk_model::Length::from_pt(100.0);
        sized.tracking = 0;
        sized.baseline = Baseline::Normal;
        let mut width = |s: &str| {
            let probe = ParagraphText::from_runs(
                desk_model::ParaFormat::default(),
                sized.clone(),
                [(s, sized.clone())],
            );
            self.layout(&probe, &crate::space::Column::new(LABEL_ROOM), 0.0)
                .lines
                .first()
                .map_or(0.0, |line| line.advance)
        };
        let mut pair = String::from(c);
        let alone = width(&pair);
        pair.push(' ');
        let em = (width(&pair) - alone - width(" ")) / 100.0;
        self.space_kerns.insert(key, em);
        em * size
    }

    /// The metrics of the font of a format at a size of one point.
    fn unit_metrics(&mut self, format: &CharFormat) -> Option<parley::FontMetrics> {
        let key = (
            format.font_family.clone(),
            format.weight.value(),
            format.italic,
        );
        if let Some(metrics) = self.unit_metrics.get(&key) {
            return Some(*metrics);
        }
        let mut sized = format.clone();
        sized.font_size = desk_model::Length::from_pt(100.0);
        let probe = ParagraphText::from_runs(
            desk_model::ParaFormat::default(),
            sized.clone(),
            [("x", sized)],
        );
        let mut layout = self.build(&probe);
        layout.break_all_lines(None);
        let mut metrics = None;
        for line in layout.lines() {
            for item in line.items() {
                if let PositionedLayoutItem::GlyphRun(glyph_run) = item {
                    metrics.get_or_insert(*glyph_run.run().font_metrics());
                }
            }
        }
        let metrics = metrics.map(|m| parley::FontMetrics {
            ascent: m.ascent / 100.0,
            descent: m.descent / 100.0,
            leading: m.leading / 100.0,
            ..m
        })?;
        self.unit_metrics.insert(key, metrics);
        Some(metrics)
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
        // The label of a list item, laid out on its own: the text of the
        // item starts after it, on every line (LST-02).
        // The right edge of the text: the column less a right indent,
        // which counts only to the right (step 19m of W1).
        let right = space.width() - (format.right_indent.to_pt() as f32).max(0.0);
        let screen_view = text.screen().is_some();
        let mut label_alone = false;
        let mut hidden_stop = None;
        let label = text.label().cloned().map(|label| {
            let mut label_format = text.formats()[label.format as usize].clone();
            // Pages spaces no letters of a label apart (step 19o of W1).
            label_format.tracking = 0;
            // The label reads as its item does: "1." is ".1" from right
            // to left (W071).
            let label_text = ParagraphText::from_runs(
                desk_model::ParaFormat {
                    direction: format.direction,
                    ..desk_model::ParaFormat::default()
                },
                label_format.clone(),
                [(label.text.as_str(), label_format.clone())],
            );
            let laid = self.layout(&label_text, &crate::space::Column::new(LABEL_ROOM), 0.0);
            let width = match &label.image {
                Some((picture, height)) => *height * picture.aspect() as f32,
                None => laid.lines.first().map_or(0.0, |l| l.advance),
            };
            let mut x = format.left_indent.to_pt() as f32 + label.indent;
            let digit = |system: &mut Self, size: f32| {
                let mut sized = label_format.clone();
                sized.font_size = desk_model::Length::from_pt(f64::from(size));
                system.digit_width(&sized)
            };
            let (first, rest) = match (label.continuation, &label.printed) {
                (Some(rest), printed) => {
                    let mut first = label.text_indent.max(width);
                    // Screen View moves the label and the text of the first
                    // line 36 points on the screen when the text is pushed
                    // to a tab stop in print and the label is not at the
                    // edge (step 19k of W1, 1,849 items exact).
                    if let (Some(p), Some(screen)) = (printed, text.screen())
                        && p.position > 0.0
                    {
                        let need = p.position + digit(self, p.size);
                        let stop = list_text_stop(
                            label.followed_by,
                            p.position,
                            p.text_indent,
                            need,
                            &p.tab_stops,
                            p.default_tab_interval,
                        );
                        // Whatever M / T is, the move is 36 points (step 19l).
                        if stop > p.position + p.text_indent {
                            let shift = 36.0 / screen.zoom;
                            x += shift;
                            first += shift;
                        }
                    }
                    (first, rest)
                }
                (None, _) => {
                    // In print, the text goes to a tab stop when the room
                    // after the label is no wider than the digit 2 of its
                    // font at the size of the paragraph mark, M. The
                    // distance to the stop then scales by M over the size
                    // of the text, T; the other lines start at the larger of
                    // that distance and the indent, scaled alike (steps 19k
                    // and 19l of W1, 13,907 items exact).
                    let need = x + digit(self, label.mark_size);
                    let stop = list_text_stop(
                        label.followed_by,
                        x,
                        label.text_indent,
                        need,
                        &format.tab_stops,
                        format.default_tab_interval.to_pt() as f32,
                    );
                    let k = label.mark_size / label.text_size.max(f32::MIN_POSITIVE);
                    // Pages works the first line out in single precision:
                    // the distance to the stop, then that over T, each
                    // rounded to a float, times M in double. A first line
                    // that ends up exactly 10 points before the edge keeps
                    // its text (step 19n of W1, 2,638 items and the 5,478
                    // of 19m exact).
                    let s = if label.followed_by == desk_model::LabelFollow::Tab {
                        millipoints(stop)
                    } else {
                        // Where a digit ends, which is no length of the
                        // document.
                        f64::from(stop)
                    };
                    let d = (s - millipoints(x)) as f32;
                    let q = d / millipoints(label.text_size).max(0.001) as f32;
                    // The end of the label is its position as a float plus
                    // its width at its own size, kerned inside but not
                    // with the tab; the edge is the column less the right
                    // indent as a float (step 19o of W1, 2,164 items
                    // exact).
                    let label_end = f64::from(millipoints(x) as f32) + f64::from(width);
                    let x1 = (millipoints(x) + f64::from(q) * millipoints(label.mark_size))
                        .max(label_end);
                    // Each margin of the page counts as a float where
                    // that rounds it up, exactly otherwise (6,530 items).
                    let (left_margin, right_margin) = text.page_margins();
                    let up = |m: f64| (f64::from(m as f32) - m).max(0.0);
                    let edge = millipoints(space.width())
                        - up(left_margin)
                        - up(right_margin)
                        - f64::from(format.right_indent.to_pt().max(0.0) as f32);
                    let first = x1 as f32;
                    // Near the right edge (step 19m of W1, 5,325 items
                    // exact): the other lines start 18 points before it at
                    // most, and the first keeps its text only while it
                    // starts more than 10 points before it, or else holds
                    // the label alone. The label is drawn 20 points before
                    // it at most, its stop measured from where it would be.
                    let rest = ((stop - x).max(x + label.text_indent) + (k - 1.0) * (stop - x))
                        .min(right - 18.0);
                    let first = if x1 <= edge - 10.0 {
                        first
                    } else {
                        label_alone = true;
                        rest
                    };
                    // Later tabs are not scaled. Past the custom stops,
                    // one goes to a hidden stop at the indent L less the
                    // stop of the label, S, before the default ones (step
                    // 19n of W1, 1,881 items exact).
                    hidden_stop = Some(x + label.text_indent - stop);
                    let drawn = x.min(right - 20.0);
                    let (first, rest) = (first - drawn, rest - drawn);
                    x = drawn;
                    (first, rest)
                }
            };
            format.left_indent = desk_model::Length::from_pt(f64::from(x + rest));
            format.first_line_indent = desk_model::Length::from_pt(f64::from(first - rest));
            (laid, x, label.format, label.raise, label.image.clone())
        });
        if rtl {
            std::mem::swap(&mut format.left_indent, &mut format.right_indent);
        }
        let mut layout = self.shaped(text);
        let source = text.text();

        // Shaped widths, from the paragraph on one line (or one line per
        // manual line break).
        layout.break_all_lines(None);
        let mut runs: Vec<(FontData, f32)> = Vec::new();
        let mut brushes: Vec<u32> = Vec::new();
        // The tracking of each run, in points after each of its letters.
        let mut tracking: Vec<f32> = Vec::new();
        // The box of each run, rounded as the line heights are.
        let mut boxes: Vec<RunBox> = Vec::new();
        // Whether each run is an object in the text, and the box of the
        // text of each run: for an object, of the text it stands in.
        let mut objects: Vec<bool> = Vec::new();
        let mut text_boxes: Vec<RunBox> = Vec::new();
        // In Screen View, the part of a single line of each run that line
        // spacing scales and its leading, as Pages 15.4 rounds them on
        // the screen (step 19i of W1); none for an object.
        let zoom = text.screen().map(|screen| screen.zoom);
        let mut screen_lines: Vec<Option<ScreenLine>> = Vec::new();
        let mut clusters: Vec<Cluster> = Vec::new();
        for line in layout.lines() {
            for item in line.items() {
                if let PositionedLayoutItem::GlyphRun(glyph_run) = item {
                    let run = glyph_run.run();
                    runs.push((run.font().clone(), run.font_size()));
                    let brush = glyph_run.style().brush;
                    brushes.push(brush);
                    let format = &text.formats()[brush as usize];
                    let object = text.object_box(brush).is_some();
                    tracking.push(if object {
                        0.0
                    } else {
                        format.tracking as f32 / 1000.0 * run.font_size()
                    });
                    objects.push(object);
                    screen_lines.push(match zoom {
                        Some(zoom) if !object => Some(screen_line(
                            format,
                            run.font_size(),
                            run.font_metrics(),
                            zoom,
                        )),
                        _ => None,
                    });
                    text_boxes.push(if object {
                        // Shaped tiny: measured at the size of its text.
                        let size = format.font_size.to_pt() as f32;
                        let k = size / run.font_size().max(f32::MIN_POSITIVE);
                        let metrics = run.font_metrics();
                        let scaled = parley::FontMetrics {
                            ascent: metrics.ascent * k,
                            descent: metrics.descent * k,
                            leading: metrics.leading * k,
                            ..*metrics
                        };
                        run_box(format, size, &scaled)
                    } else {
                        run_box(format, run.font_size(), run.font_metrics())
                    });
                    boxes.push(match text.object_box(brush) {
                        // An object stands on the baseline, and an equation
                        // shares it.
                        Some(ObjectBox { over, under, .. }) => RunBox {
                            over,
                            under,
                            leading: 0.0,
                            fixed: 0.0,
                            descent: 0.0,
                            rise: 0.0,
                        },
                        None => run_box(format, run.font_size(), run.font_metrics()),
                    });
                    for cluster in run.clusters() {
                        clusters.push(Cluster {
                            start: cluster.text_range().start,
                            advance: cluster.advance(),
                            run: runs.len() - 1,
                            kern: 0.0,
                        });
                    }
                }
            }
        }
        clusters.sort_by_key(|c| c.start);
        clusters.dedup_by_key(|c| c.start);
        if source.contains('\t') {
            for i in 0..clusters.len() {
                let end = clusters.get(i + 1).map_or(source.len(), |c| c.start);
                let next = source[end..].chars().next();
                let run = clusters[i].run;
                if objects[run] || !matches!(next, None | Some('\t')) {
                    continue;
                }
                let Some(c) = source[clusters[i].start..end].chars().next_back() else {
                    continue;
                };
                if c == '\t' {
                    continue;
                }
                let format = text.formats()[brushes[run] as usize].clone();
                clusters[i].kern = self.space_kern(&format, c, runs[run].1);
            }
        }
        // Pages '09 kept on a line the space that a font kerns with the
        // character before it, as Gill Sans does after a comma; Pages 15.4
        // lets it hang past the end of the line like any other space, so a
        // line only has to hold its text (DOC-05, B-021).
        let mut breaks: Vec<usize> = LineSegmenter::new_auto(LineBreakOptions::default())
            .segment_str(source)
            .filter(|&b| b > 0)
            .collect();
        // As in Pages, a line may break before an object in the text, even
        // with no space between it and a word (OBJ-18): an object too wide
        // for what is left of the line starts the next.
        breaks.extend(
            clusters
                .iter()
                .filter(|c| objects[c.run] && c.start > 0)
                .map(|c| c.start),
        );
        breaks.sort_unstable();
        breaks.dedup();

        let span = |a: usize, b: usize| {
            let first = clusters.partition_point(|c| c.start < a);
            let last = clusters.partition_point(|c| c.start < b);
            &clusters[first..last]
        };
        let trim =
            |a: usize, b: usize| a + source[a..b].trim_end_matches([' ', LINE_BREAK, '\t']).len();
        // The hyphen drawn when a line ends at the soft hyphen before `b`.
        let hyphen_at = |b: usize| -> Option<(FontData, f32, u32, f32)> {
            if !source[..b].ends_with(SOFT_HYPHEN) {
                return None;
            }
            let run = span(0, b).last().map_or(0, |c| c.run);
            let (font, size) = runs.get(run)?.clone();
            let (id, advance) = hyphen_glyph(&font, size)?;
            Some((font, size, id, advance))
        };
        // In print, a paragraph starts its first line 18 points before the
        // edge of the column at most, and its other lines 18 points before
        // its right edge; tab stops stop short of the edge of the column
        // (step 19m of W1). Screen View has none of these limits.
        let ruler = if screen_view {
            // Every tab goes to the next 36 points on the screen from the
            // edge of the column, whatever the indents (step 19n of W1).
            TabRuler::new(&format).listed(None)
        } else {
            let column = space.width();
            if text.label().is_none() {
                // Whatever the right indent, which gives way instead
                // (step 19o of W1, 869 lines exact).
                let left = format.left_indent.to_pt() as f32;
                let first = left + format.first_line_indent.to_pt() as f32;
                let left = left.min(column - 18.0);
                format.left_indent = desk_model::Length::from_pt(f64::from(left));
                // From right to left the first-line indent is on the right,
                // where the right indent gives way instead (W071).
                if !format.direction.is_rtl() {
                    format.first_line_indent =
                        desk_model::Length::from_pt(f64::from(first.min(column - 18.0) - left));
                }
            }
            // A table of contents is an object of its own in Pages, whose
            // page numbers end at the edge (B-022).
            let ruler = if format.toc_entry.is_some() {
                TabRuler::new(&format)
            } else {
                TabRuler::new(&format).clamped(column)
            };
            if text.label().is_some() {
                ruler.listed(hidden_stop)
            } else {
                ruler
            }
        };
        let has_tabs = source.contains('\t');
        // The advances of the clusters summed from the start, so that the
        // width of a line is found at once for each place it may end: a
        // line of thousands of words, in a tiny font, was summed again for
        // each of them.
        let sums: Vec<f64> = std::iter::once(0.0)
            .chain(clusters.iter().scan(0.0f64, |sum, c| {
                *sum += f64::from(c.advance);
                Some(*sum)
            }))
            .collect();
        let first = |c: &Cluster| source[c.start..].chars().next().unwrap_or(' ');
        let piece = |c: &Cluster| Piece {
            tab: first(c) == '\t',
            advance: c.advance,
            first: first(c),
            kern: c.kern,
        };
        // The width of the text from `a` to `b` on a line from `x` to
        // `limit`, and how much wider its tabs are than as shaped.
        let natural = |a: usize, b: usize, x: f32, limit: f32| -> (f32, f32) {
            let end = trim(a, b);
            let hyphen = hyphen_at(b).map_or(0.0, |h| h.3);
            if !has_tabs {
                let first = clusters.partition_point(|c| c.start < a);
                let last = clusters.partition_point(|c| c.start < end);
                let sum = sums
                    .get(last)
                    .zip(sums.get(first))
                    .map_or(0.0, |(l, f)| l - f);
                return (sum as f32 + hyphen, 0.0);
            }
            let clusters = span(a, end);
            let (tabs, end) = ruler.lay(clusters.iter().map(piece), x, limit);
            let shaped: f32 = clusters
                .iter()
                .filter(|c| first(c) == '\t')
                .map(|c| c.advance)
                .sum();
            let wider = tabs.iter().map(|t| t.width).sum::<f32>() - shaped;
            (end - x + hyphen, wider)
        };
        // The same width for one end `b` after another, each past the one
        // before: a line with tabs grows, and is not measured again from
        // its start (S-013).
        let growing = |a: usize, x: f32, limit: f32| {
            let mut line = ruler.line(x, limit);
            let mut rest = clusters[clusters.partition_point(|c| c.start < a)..].iter();
            move |b: usize| -> f32 {
                if !has_tabs {
                    return natural(a, b, x, limit).0;
                }
                let end = trim(a, b);
                let taken = rest.as_slice().partition_point(|c| c.start < end);
                rest.by_ref().take(taken).for_each(|c| line.push(piece(c)));
                line.end() - x + hyphen_at(b).map_or(0.0, |h| h.3)
            }
        };
        let mandatory = |b: usize| source[..b].ends_with(LINE_BREAK);

        let left = format.left_indent.to_pt() as f32;
        let first = format.first_line_indent.to_pt() as f32;
        let right = format.right_indent.to_pt() as f32;
        let column = space.width();
        let min_piece = space.min_piece();
        // In print, the right indent of a paragraph outside a list gives
        // way to leave each line 18 points, up to the edge of the column
        // (step 19o of W1).
        let gives_way = !screen_view && text.label().is_none();

        let mut placed: Vec<Placed> = Vec::new();
        let mut breaker = layout.break_lines();
        breaker.state_mut().set_layout_max_advance(f32::INFINITY);
        let (mut pos, mut next_break) = (0, 0);
        let mut y = top;
        let mut guess = text.formats()[0].font_size.to_pt() as f32 * 1.2;
        let mut first_line = true;
        // The steps of a point down that the next line took looking for
        // room, and those it took looking for room wide enough for its
        // next word: a budget each, so that a line that went a long way
        // down past an object may still go lower to where its word fits,
        // and the two together stay bounded however they take turns.
        let (mut searched, mut widened): (u32, u32) = (0, 0);
        // Whether the band was measured again with a shorter line.
        let mut shortened = false;
        // The first-line indent is at the start of the line: on the left
        // from left to right, on the right from right to left (W071).
        let rtl = format.direction.is_rtl();
        'band: loop {
            let start = if first_line { first } else { 0.0 };
            let (indent, end) = if rtl {
                (left, right + start)
            } else {
                (left + start, right)
            };
            let edge = |indent: f32| {
                if gives_way {
                    (column - end).max(indent + 18.0).min(column)
                } else {
                    column - end
                }
            };
            let mut segments: Vec<(f32, f32)> = space
                .segments(y, guess)
                .into_iter()
                .filter_map(|(x, w)| {
                    let x0 = x.max(indent);
                    let x1 = (x + w).min(edge(indent));
                    (x1 - x0 >= min_piece).then_some((x0, x1 - x0))
                })
                .collect();
            if segments.is_empty() {
                if space.is_exhausted(y) {
                    break;
                }
                // A space the same all the way down has no room lower.
                let uniform = space.uniform_below().is_some_and(|u| y >= u);
                if searched < MAX_SEARCH && !uniform {
                    searched += 1;
                    y += 1.0;
                    continue;
                }
                // Nothing fits for a long way down, as when the indents are
                // wider than the column: overflow rather than loop forever.
                segments.push((indent, (edge(indent) - indent).max(MIN_SEGMENT_WIDTH)));
            }
            let saved: BreakerState = breaker.state().clone();
            let (saved_pos, saved_next, saved_placed) = (pos, next_break, placed.len());
            let mut tallest = 0.0_f32;
            let count = segments.len();
            for (index, (x, width)) in segments.into_iter().enumerate() {
                // Greedy: the last break that fits, stopping at a manual
                // line break; the first break when nothing fits.
                let mut end = None;
                let mut i = next_break;
                let mut width_to = growing(pos, x, x + width);
                while i < breaks.len() {
                    let wide = width_to(breaks[i]);
                    if wide > width + 0.001 {
                        break;
                    }
                    // Pages 15.4 hyphenates a word only before the first
                    // letter that does not fit: the letter after the
                    // hyphen has to fit in place of the hyphen too (B-023).
                    if let Some(hyphen) = hyphen_at(breaks[i]) {
                        let next = clusters
                            .get(clusters.partition_point(|c| c.start < breaks[i]))
                            .map_or(0.0, |c| c.advance);
                        if wide - hyphen.3 + next > width + 0.001 {
                            break;
                        }
                    }
                    end = Some(i);
                    if mandatory(breaks[i]) {
                        break;
                    }
                    i += 1;
                }
                // A piece beside an object that the next word does not fit
                // stays empty when another piece follows it, as in Pages
                // (OBJ-17).
                if end.is_none() && index + 1 < count && next_break < breaks.len() {
                    continue;
                }
                // A word that does not fit a line narrowed by the room
                // around it, as in a triangle or beside an object, goes
                // lower, where the line may be wider, as in Pages '09 and
                // 15.4 (B-046); a piece after text of the line stays empty.
                let measure = edge(indent) - indent;
                if end.is_none()
                    && next_break < breaks.len()
                    && width + 0.001 < measure
                    && widened < MAX_SEARCH
                    && !space.uniform_below().is_some_and(|u| y >= u)
                {
                    if placed.len() > saved_placed {
                        break;
                    }
                    widened += 1;
                    y += 1.0;
                    continue 'band;
                }
                let (mut line_end, mut chosen) =
                    match end.or((next_break < breaks.len()).then_some(next_break)) {
                        Some(i) => (breaks[i], i + 1),
                        None => (source.len(), next_break),
                    };
                // A word wider than the whole line breaks after its last
                // letter that fits, as in Pages '09 and 15.4, and the rest
                // of it starts the next line (B-023). Indents wider than
                // the column leave no line to fit, and the text overflows.
                if end.is_none()
                    && next_break < breaks.len()
                    && measure >= MIN_SEGMENT_WIDTH
                    && width >= measure
                {
                    let word = trim(pos, breaks[next_break]);
                    let mut width_to = growing(pos, x, x + width);
                    let cut = span(pos, word)
                        .iter()
                        .skip(1)
                        .map(|c| c.start)
                        .take_while(|&c| width_to(c) <= width + 0.001)
                        .last();
                    if let Some(cut) = cut {
                        (line_end, chosen) = (cut, next_break);
                    }
                }
                let hyphen = hyphen_at(line_end);
                let chars = source[pos..line_end].chars().count() as u32;
                // Parley aligns the line as shaped, with narrow tabs, in
                // the width that the tabs leave; they widen afterwards.
                let tabs_wider = natural(pos, line_end, x, x + width).1;

                let commit = |breaker: &mut parley::layout::BreakLines<'_, u32>, line_y: f32| {
                    let state = breaker.state_mut();
                    state.set_line_y(f64::from(line_y));
                    state.set_line_x(x);
                    // Justify to the width less the hyphen, drawn after it.
                    state.set_line_max_advance(
                        width - hyphen.as_ref().map_or(0.0, |h| h.3) - tabs_wider,
                    );
                    breaker.break_next_with_length(chars);
                    (breaker.committed_y() as f32) - line_y
                };
                let before_line = breaker.state().clone();
                let laid_out = commit(&mut breaker, y);
                // The line is as tall as the boxes of its runs, as in Pages,
                // which also measures some fonts otherwise than they say
                // (DOC-05). A line without text keeps the height that
                // Parley gave it.
                let line_box = span(pos, line_end)
                    .iter()
                    .map(|c| boxes[c.run])
                    .reduce(RunBox::max);
                // An object stands on the baseline of the text it is in, so
                // the line keeps the part of that text below the baseline,
                // whatever the spacing (DOC-05).
                let height = line_box.map_or(laid_out, |b| {
                    let under = span(pos, line_end)
                        .iter()
                        .filter(|c| objects[c.run])
                        .map(|c| text_boxes[c.run].under)
                        .fold(b.under, f32::max);
                    b.over + under
                });
                let mut text_top = y;
                // As Pages measured on the reference machine (FMT-14): the
                // text sits at the top of the line and any extra space goes
                // below it, except with exact spacing, where the text sits
                // on the bottom less its descent and leading. A multiple
                // scales the line with the leading over the text, as 1.5
                // makes the 14 points of Helvetica at 12 points 21, and
                // without the leading under it, unrounded: Pages 15.4 makes
                // the 15 points of Liberation Serif at 12 points, with 0.51
                // of leading under the text, 29.49 when doubled, where
                // Pages '09 rounded the leading and the line to 29 (FMT-14).
                let fixed = line_box
                    .or_else(|| boxes.first().copied())
                    .map_or(0.0, |b| b.fixed);
                let screen_pitch = zoom.and_then(|zoom| {
                    let runs = span(pos, line_end);
                    // The tallest text on the line sets it; a line without
                    // text takes the first run of the paragraph.
                    let line = runs
                        .iter()
                        .filter_map(|c| screen_lines[c.run])
                        .chain(
                            screen_lines
                                .first()
                                .copied()
                                .flatten()
                                .filter(|_| runs.is_empty()),
                        )
                        .reduce(ScreenLine::max)?;
                    let multiple = screen_multiple(format.line_spacing, line.natural * zoom);
                    // What the level adds goes under the text: the first
                    // baseline is the part over it down from the top
                    // (step 19j, 423 documents).
                    let pitch = multiple * line.height() + line.leading;
                    // An object taller than the text over the baseline makes
                    // the line taller by as much.
                    let object_over = runs
                        .iter()
                        .filter(|c| objects[c.run])
                        .map(|c| boxes[c.run].over)
                        .fold(line.over, f32::max);
                    let object_under = runs
                        .iter()
                        .filter(|c| objects[c.run])
                        .map(|c| boxes[c.run].under)
                        .fold(line.descent, f32::max);
                    let taller = object_over - line.over + object_under - line.descent;
                    Some((pitch + taller, object_over))
                });
                if let (Some((_, over)), Some(b)) = (screen_pitch, line_box)
                    && (over - b.over - b.rise).abs() > 0.0001
                {
                    // The baseline where Screen View puts it, which is
                    // `text_top + over + rise` as the line is described.
                    breaker.revert_to(before_line.clone());
                    text_top = y + over - b.over - b.rise;
                    commit(&mut breaker, text_top);
                }
                let screen_pitch = screen_pitch.map(|(pitch, _)| pitch);
                let pitch = if let Some(pitch) = screen_pitch {
                    pitch
                } else {
                    match format.line_spacing {
                        // An object in the text is not scaled: the multiple
                        // scales the text of the line, and the object only
                        // makes it taller, as Pages lays out a picture as
                        // tall as the page (DOC-05).
                        LineSpacing::Multiple { percent } => {
                            // The height and what the multiple adds to it, so
                            // that single spacing keeps the height as it is.
                            let scale = |h: f32, fixed: f32| {
                                h + (h - fixed) * (percent as f32 - 100.0) / 100.0
                            };
                            let cs = span(pos, line_end);
                            let object = cs
                                .iter()
                                .filter(|c| objects[c.run])
                                .map(|c| boxes[c.run])
                                .reduce(RunBox::max);
                            let text_box = cs.iter().map(|c| text_boxes[c.run]).reduce(RunBox::max);
                            match (object, text_box) {
                                (Some(object), Some(b))
                                    if object.over > b.over || object.under > b.under =>
                                {
                                    scale(b.over + b.under, b.fixed)
                                        + (object.over - b.over).max(0.0)
                                        + (object.under - b.under).max(0.0)
                                }
                                _ => scale(height, fixed),
                            }
                        }
                        LineSpacing::AtLeast(min) => height.max(min.to_pt() as f32),
                        LineSpacing::Exactly(exact) => {
                            let exact = exact.to_pt() as f32;
                            breaker.revert_to(before_line);
                            text_top = y + (exact - height);
                            commit(&mut breaker, text_top);
                            exact
                        }
                        // Pages 15.4 adds at least a point (step 19k of W1): its
                        // inspector makes less than one point one.
                        LineSpacing::Between(extra) => height + (extra.to_pt() as f32).max(1.0),
                    }
                };
                if pitch > guess + 0.001 {
                    // Taller than the band was measured for: measure the
                    // free space again with the real height.
                    breaker.revert_to(saved);
                    (pos, next_break) = (saved_pos, saved_next);
                    placed.truncate(saved_placed);
                    guess = pitch;
                    continue 'band;
                }
                if pitch + 0.001 < guess
                    && !shortened
                    && space.segments(y, pitch) != space.segments(y, guess)
                {
                    // Shorter than the band was measured for, next to an
                    // object: the line takes only its own height from it,
                    // as in Pages (OBJ-17).
                    breaker.revert_to(saved);
                    (pos, next_break) = (saved_pos, saved_next);
                    placed.truncate(saved_placed);
                    guess = pitch;
                    shortened = true;
                    continue 'band;
                }
                tallest = tallest.max(pitch);
                placed.push(Placed {
                    x,
                    width,
                    // The line box; exact spacing moves only the text in it.
                    top: y,
                    height: pitch,
                    text_top,
                    line_box,
                    hyphenated: hyphen.is_some(),
                    hyphen,
                });
                pos = line_end;
                next_break = chosen;
                first_line = false;
                (searched, widened) = (0, 0);
                if pos >= source.len() {
                    break 'band;
                }
            }
            y += tallest;
            shortened = false;
        }
        breaker.finish();
        layout.align(alignment(format.alignment), AlignmentOptions::default());

        let mut lines = Vec::with_capacity(placed.len());
        // The marks and readings of each line, laid out once the lines are
        // (W071).
        let mut annotations: Vec<(usize, Annotation)> = Vec::new();
        for (line, place) in layout.lines().zip(&placed) {
            let metrics = line.metrics();
            // Where Pages puts the baseline: the rounded box of the line
            // plus the part of the ascent the rounding took off, as Pages
            // 15.4 does (B-020); and how far that moves what Parley laid
            // out.
            let baseline = place
                .line_box
                .map_or(metrics.baseline, |b| place.text_top + b.over + b.rise);
            let delta = baseline - metrics.baseline;
            let mut glyph_runs = Vec::new();
            let mut decorations = Vec::new();
            // The runs of the line with a reading over them (W071).
            let mut readings: Vec<Reading> = Vec::new();
            let mut end_x = place.x;
            let mut descent = None::<f32>;
            let mut carets: Vec<(usize, f32)> = Vec::new();
            // Where the tabs of the line go, from where Parley put the
            // text, and how far each moves what comes after it.
            let tabs = if has_tabs {
                line_tabs(&line, source, &ruler, &clusters, place.x + place.width)
            } else {
                Vec::new()
            };
            // How far justification moves each cluster from where Parley
            // put it, as Pages spreads the spaces and the letters. In a
            // line with tabs, only the text after a last left tab is
            // justified, from its stop.
            let last_tab = tabs.last();
            let (spread, between) = if format.alignment == Alignment::Justify
                && last_tab.is_none_or(|t| t.place.stop.alignment == desk_model::TabAlignment::Left)
                && !matches!(
                    line.break_reason(),
                    BreakReason::None | BreakReason::Explicit
                ) {
                let range = line.text_range();
                let from = last_tab.map_or(range.start, |t| t.offset + '\t'.len_utf8());
                let clusters = span(from, trim(range.start, range.end));
                // Pages tracks no letter after the last of the line.
                let last = clusters
                    .last()
                    .filter(|c| !source[c.start..].starts_with([' ', '\u{a0}']))
                    .and_then(|c| tracking.get(c.run))
                    .copied()
                    .unwrap_or(0.0);
                let hyphen = place.hyphen.as_ref().map_or(0.0, |h| h.3);
                let (given, extra) = match last_tab {
                    None => {
                        let given =
                            place.width - hyphen - (metrics.advance - metrics.hanging_advance);
                        (given, given + last)
                    }
                    Some(tab) => {
                        // Where Parley put the text after the tab, and how
                        // much it widened its spaces.
                        let mut runs = GlyphRuns::default();
                        let spans: Vec<ClusterSpan> = line
                            .items()
                            .filter_map(|item| match item {
                                PositionedLayoutItem::GlyphRun(g) => Some(runs.spans(&g)),
                                _ => None,
                            })
                            .flatten()
                            .collect();
                        let x = |c: &Cluster| {
                            spans.iter().find(|s| s.range.start == c.start).map(|s| s.x)
                        };
                        match (clusters.first(), clusters.last()) {
                            (Some(first), Some(end)) if clusters.len() > 1 => {
                                match (x(first), x(end)) {
                                    (Some(start), Some(stop)) => {
                                        let widths: f32 = clusters.iter().map(|c| c.advance).sum();
                                        let given = stop - start - (widths - end.advance);
                                        let extra = place.x + place.width
                                            - hyphen
                                            - (start + tab.moved)
                                            - widths
                                            + last;
                                        (given, extra)
                                    }
                                    _ => (0.0, 0.0),
                                }
                            }
                            _ => (0.0, 0.0),
                        }
                    }
                };
                letter_spread(clusters, source, given, extra, |c| {
                    runs.get(c.run).map_or(0.0, |r| r.1)
                })
            } else {
                (Vec::new(), 0.0)
            };
            // Pages spreads the letters with the spacing of its characters,
            // which a reader of the PDF takes as part of each letter while
            // it is under a tenth of an em; Desk places each letter, so
            // there it joins the letters of a word to read as one (B-023).
            let whole_words = between > 0.0 && between <= LETTERS_READ_TOGETHER;
            let moved = |offset: usize| -> f32 {
                let i = tabs.partition_point(|t| t.offset < offset);
                let tab = if i == 0 { 0.0 } else { tabs[i - 1].moved };
                let j = spread.partition_point(|s| s.0 <= offset);
                tab + if j == 0 { 0.0 } else { spread[j - 1].1 }
            };
            let mut leaders = Vec::new();
            let mut runs = GlyphRuns::default();
            for item in line.items() {
                let PositionedLayoutItem::GlyphRun(glyph_run) = item else {
                    continue;
                };
                let run = glyph_run.run();
                let format_index = glyph_run.style().brush;
                let format = &text.formats()[format_index as usize];
                let shift =
                    script_shift(format, run.font_size(), run.font_metrics(), run.font()) - delta;
                let spans = runs.spans(&glyph_run);
                let positioned: Vec<_> = glyph_run.positioned_glyphs().collect();
                let mut glyphs: Vec<Glyph> = Vec::with_capacity(positioned.len());
                let mut next_glyph = 0;
                for span in &spans {
                    let dx = moved(span.range.start);
                    let count = span.glyphs.min(positioned.len() - next_glyph);
                    // A tab draws no glyph of its own, only its leader.
                    if !source[span.range.start..].starts_with('\t') {
                        glyphs.extend(positioned[next_glyph..next_glyph + count].iter().map(|g| {
                            Glyph {
                                id: g.id,
                                x: g.x + dx,
                                y: g.y - shift,
                            }
                        }));
                    } else if let Some(tab) = tabs.iter().find(|t| t.offset == span.range.start) {
                        leaders.push((
                            tab.place,
                            run.font().clone(),
                            run.font_size(),
                            format_index,
                        ));
                    }
                    next_glyph += count;
                }
                let range = match (
                    spans.iter().map(|s| s.range.start).min(),
                    spans.iter().map(|s| s.range.end).max(),
                ) {
                    (Some(start), Some(end)) => start..end,
                    _ => run.text_range(),
                };
                let x0 = glyph_run.offset() + moved(range.start);
                let x1 = glyph_run.offset() + glyph_run.advance() + moved(range.end);
                end_x = end_x.max(x1);
                // A cursor stops before each cluster, at its first glyph;
                // in right to left text the start of a cluster is on its
                // right.
                for span in &spans {
                    let left = span.x + moved(span.range.start);
                    let right = span.right + moved(span.range.end);
                    if run.is_rtl() {
                        carets.push((text.to_model(span.range.start), span.right));
                        carets.push((text.to_model(span.range.end), span.x));
                    } else {
                        carets.push((text.to_model(span.range.start), left));
                        carets.push((text.to_model(span.range.end), right));
                    }
                }
                let baseline = glyphs.first().map_or(glyph_run.baseline() - shift, |g| g.y);
                let m = run.font_metrics();
                let run_descent = run_box(format, run.font_size(), m).descent;
                descent = Some(descent.map_or(run_descent, |d| d.max(run_descent)));
                if format.underline != LineStyle::None {
                    decorations.push(Decoration {
                        x0,
                        x1,
                        y: baseline - m.underline_offset,
                        thickness: m.underline_size,
                        style: format.underline,
                        color: match format.underline_color {
                            desk_model::LineColor::Text => format.color,
                            desk_model::LineColor::Custom(color) => color,
                        },
                    });
                }
                if format.strikethrough != LineStyle::None {
                    decorations.push(Decoration {
                        x0,
                        x1,
                        y: baseline - m.strikethrough_offset,
                        thickness: m.strikethrough_size,
                        style: format.strikethrough,
                        color: match format.strikethrough_color {
                            desk_model::LineColor::Text => format.color,
                            desk_model::LineColor::Custom(color) => color,
                        },
                    });
                }
                // A mark over or under each character but spaces (W071).
                if let Some(c) = format.emphasis.mark.character() {
                    let size = run.font_size() * MARK_SCALE;
                    let (ascent, descent, ..) = vertical_metrics(format, run.font_size(), m);
                    let y = if format.emphasis.below {
                        baseline + descent + size * 0.9
                    } else {
                        baseline - ascent + size * 0.1
                    };
                    let centers = spans.iter().filter_map(|span| {
                        let text = source.get(span.range.clone())?;
                        if text.chars().all(|c| c.is_whitespace() || c.is_control()) {
                            return None;
                        }
                        let left = span.x + moved(span.range.start);
                        let right = span.right + moved(span.range.end);
                        Some((left + right) / 2.0)
                    });
                    let centers: Vec<f32> = centers.collect();
                    if !centers.is_empty() {
                        annotations.push((
                            lines.len(),
                            Annotation::Marks {
                                mark: c,
                                size,
                                centers,
                                y,
                                format: format_index,
                            },
                        ));
                    }
                }
                if let Some(ruby) = &format.ruby {
                    let (ascent, ..) = vertical_metrics(format, run.font_size(), m);
                    readings.push(Reading {
                        text: ruby.clone(),
                        range: text.to_model(range.start)..text.to_model(range.end),
                        x0,
                        x1,
                        top: baseline - ascent,
                        size: run.font_size() * RUBY_SCALE,
                        format: format_index,
                    });
                }
                let (run_text, clusters) = run_text(
                    source,
                    run,
                    glyph_run.style_index(),
                    glyphs.len(),
                    whole_words,
                );
                glyph_runs.push(GlyphRun {
                    font: run.font().clone(),
                    size: run.font_size(),
                    format: format_index,
                    color: format.color,
                    text: run_text,
                    clusters,
                    glyphs,
                    x: x0,
                    advance: x1 - x0,
                    baseline,
                    outline: format.outline,
                    shadow: format.shadow,
                    background: format.background,
                    fill: format.fill.clone(),
                    fill_page: format.fill_page,
                });
            }
            for reading in join_readings(readings) {
                annotations.push((
                    lines.len(),
                    Annotation::Reading {
                        center: (reading.x0 + reading.x1) / 2.0,
                        y: reading.top - reading.size * 0.2,
                        text: reading.text,
                        size: reading.size,
                        format: reading.format,
                    },
                ));
            }
            for (place, font, size, format_index) in leaders {
                let format = &text.formats()[format_index as usize];
                let baseline = glyph_runs
                    .iter()
                    .find(|r| r.format == format_index)
                    .map_or(metrics.baseline + delta, |r| r.baseline);
                if let Some(run) = leader_run(place, &font, size, format_index, format, baseline) {
                    glyph_runs.push(run);
                }
            }
            let mut advance =
                metrics.advance - metrics.hanging_advance + tabs.last().map_or(0.0, |t| t.moved);
            if let Some((font, size, id, hyphen_advance)) = &place.hyphen {
                let last = glyph_runs.last();
                let (outline, shadow, background, fill) = last
                    .map_or((false, None, None, None), |r| {
                        (r.outline, r.shadow, r.background, r.fill.clone())
                    });
                let fill_page = last.is_some_and(|r| r.fill_page);
                glyph_runs.push(GlyphRun {
                    font: font.clone(),
                    size: *size,
                    format: glyph_runs.last().map_or(0, |r| r.format),
                    color: glyph_runs
                        .last()
                        .map_or(text.formats()[0].color, |r| r.color),
                    text: "-".into(),
                    clusters: vec![(1, 1)],
                    glyphs: vec![Glyph {
                        id: *id,
                        x: end_x,
                        y: baseline,
                    }],
                    x: end_x,
                    advance: *hyphen_advance,
                    baseline,
                    outline,
                    shadow,
                    background,
                    fill,
                    fill_page,
                });
                advance += hyphen_advance;
            }
            // An empty paragraph has a line over a placeholder past its end.
            let range = line.text_range();
            let range = range.start.min(source.len())..range.end.min(source.len());
            let model_range = text.to_model(range.start)..text.to_model(range.end);
            // Each offset once: where two clusters meet, the start of the
            // later one, and a line without text has its start only.
            carets.retain(|c| model_range.contains(&c.0) || c.0 == model_range.end);
            carets.sort_by_key(|c| c.0);
            carets.dedup_by_key(|c| c.0);
            if carets.is_empty() {
                let x = match format.alignment {
                    Alignment::Center => place.x + place.width / 2.0,
                    Alignment::Right => place.x + place.width,
                    _ => place.x,
                };
                carets.push((model_range.start, x));
            }
            lines.push(Line {
                range: text.to_model(range.start)..text.to_model(range.end),
                x: place.x,
                width: place.width,
                advance,
                top: place.top,
                height: place.height,
                baseline,
                // On whole points, where the rounded box puts it, so that
                // what fits on a page stays as it was (B-020).
                text_bottom: descent.map_or(place.top + place.height, |d| {
                    baseline - place.line_box.map_or(0.0, |b| b.rise) + d
                }),
                runs: glyph_runs,
                decorations,
                hyphenated: place.hyphenated,
                carets,
                label: None,
                label_image: None,
                drop_cap_shape: None,
            });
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
        if label_alone && let Some(pitch) = lines.first().map(|l| l.height) {
            // The label has the first line to itself: the text starts on
            // the next, and the first line holds both.
            for line in &mut lines {
                line.top += pitch;
                line.baseline += pitch;
                line.text_bottom += pitch;
                for run in &mut line.runs {
                    run.baseline += pitch;
                    for glyph in &mut run.glyphs {
                        glyph.y += pitch;
                    }
                }
                for decoration in &mut line.decorations {
                    decoration.y += pitch;
                }
            }
            if let Some(first) = lines.first_mut() {
                first.top -= pitch;
                first.height += pitch;
            }
        }
        let label_lift = if label_alone {
            lines.first().map_or(0.0, |l| l.height / 2.0)
        } else {
            0.0
        };
        let column = space.width();
        // From right to left, the label is as far from the right edge as
        // it was worked out from the left (W071).
        let mirrored = |x: f32, width: f32| if rtl { column - x - width } else { x };
        if let (Some((laid, x, format, raise, image)), Some(first)) = (label, lines.first_mut()) {
            let baseline = first.baseline - raise - label_lift;
            if let Some((picture, height)) = image {
                // As Pages draws it: a third of the picture below the
                // baseline of the line, which the offset of the label
                // does not move (LST-03).
                let width = height * picture.aspect() as f32;
                let x = mirrored(x, width);
                first.label = Some(x..x + width);
                first.label_image = Some(LabelImage {
                    picture,
                    x,
                    y: first.baseline - label_lift - height * 2.0 / 3.0,
                    width,
                    height,
                });
                let bottom = lines.last().map_or(top, |l| l.top + l.height);
                return ParagraphLayout { lines, top, bottom };
            }
            let width = laid.lines.first().map_or(0.0, |l| l.advance);
            let x = mirrored(x, width);
            first.label = Some(x..x + width);
            let runs = laid.lines.into_iter().take(1).flat_map(|line| {
                let shift = baseline - line.baseline;
                line.runs.into_iter().map(move |mut run| {
                    for glyph in &mut run.glyphs {
                        glyph.x += x;
                        glyph.y += shift;
                    }
                    run.x += x;
                    run.baseline += shift;
                    run.format = format;
                    run
                })
            });
            first.runs.splice(0..0, runs);
        }
        let bottom = lines.last().map_or(top, |l| l.top + l.height);
        ParagraphLayout { lines, top, bottom }
    }
}

/// The widest that each space of a justified line grows before the
/// letters are spread too, in ems of the space (FMT-12).
const WIDEST_SPACE_GROWTH: f32 = 0.5;

/// The most that the gap between two letters of a justified line grows,
/// in ems of the letter; past it the rest goes to the spaces again (FMT-12).
const WIDEST_LETTER_GROWTH: f32 = 0.2892;

/// The widest gap, in ems of the letter, that a reader of a PDF such as
/// Poppler still takes as part of the letter before it, not as a space
/// between words (B-023).
const LETTERS_READ_TOGETHER: f32 = 0.1;

/// How Pages justifies a line, as measured on the reference machine
/// (FMT-12). Each space grows in proportion to its own size, up to half
/// of it. Past that, the letters of the words spread too: before each
/// letter that follows another the gap grows by `l` times the size of the
/// letter, and each space by half its size and half `l` times the size of
/// what follows it, `l` being alike in the whole line and at most 0.2892;
/// past that the spaces take the rest, again in proportion to their size.
/// `size` gives the size of the text of a cluster. Gives, for each cluster
/// from which the text moves, the offset where it starts and how far it
/// and what comes after it move from where Parley put them, with the
/// `given` room alike in the spaces, when Pages has `extra` room to spread;
/// nothing when Parley put them right; and how much each gap between
/// letters grows, in ems of the letter.
fn letter_spread(
    clusters: &[Cluster],
    source: &str,
    given: f32,
    extra: f32,
    size: impl Fn(&Cluster) -> f32,
) -> (Vec<(usize, f32)>, f32) {
    let is_space = |c: &Cluster| source[c.start..].starts_with([' ', '\u{a0}']);
    let words = clusters.iter().filter(|c| is_space(c)).count() as f32;
    if extra <= 0.0 {
        return (Vec::new(), 0.0);
    }
    // The sizes of the spaces, of what follows them and of the letters
    // that follow letters.
    let spaces: f32 = clusters.iter().filter(|c| is_space(c)).map(&size).sum();
    let after_spaces: f32 = clusters
        .windows(2)
        .filter(|p| is_space(&p[0]) && !is_space(&p[1]))
        .map(|p| size(&p[1]))
        .sum();
    let letters: f32 = clusters
        .windows(2)
        .filter(|p| !is_space(&p[0]) && !is_space(&p[1]))
        .map(|p| size(&p[1]))
        .sum();
    // How much each point of a space grows, and each point of a letter.
    let (mut grow, mut between) = (0.0, 0.0);
    if spaces <= 0.0 {
        // A line of one word, as when a word is wider than the line: its
        // letters take all the room, as in Pages '09 and 15.4 (B-023).
        if letters <= 0.0 {
            return (Vec::new(), 0.0);
        }
        between = extra / letters;
    } else {
        grow = extra / spaces;
    }
    if spaces > 0.0 && grow > WIDEST_SPACE_GROWTH && letters > 0.0 {
        between = (extra - WIDEST_SPACE_GROWTH * spaces) / (letters + after_spaces / 2.0);
        grow = WIDEST_SPACE_GROWTH;
        if between > WIDEST_LETTER_GROWTH {
            between = WIDEST_LETTER_GROWTH;
            grow = (extra - between * (letters + after_spaces / 2.0)) / spaces;
        }
    }
    let each = if words > 0.0 { given / words } else { 0.0 };
    let mut moved = 0.0;
    let mut spread = Vec::new();
    let mut previous: Option<&Cluster> = None;
    for cluster in clusters {
        let Some(before) = previous.replace(cluster) else {
            continue;
        };
        moved += match (is_space(before), is_space(cluster)) {
            (false, false) => between * size(cluster),
            (true, false) => grow * size(before) + between * size(cluster) / 2.0 - each,
            // A space after a space, at the end of what is spread.
            (true, true) => grow * size(before) - each,
            (false, true) => continue,
        };
        spread.push((cluster.start, moved));
    }
    if spread.iter().all(|s| s.1.abs() < 1e-3) {
        return (Vec::new(), 0.0);
    }
    (spread, between)
}

/// A cluster of a glyph run, in visual order: its text, where it starts
/// and ends, and how many glyphs draw it.
struct ClusterSpan {
    range: Range<usize>,
    x: f32,
    right: f32,
    glyphs: usize,
}

/// The glyph runs of a line met so far, to tell apart those of one run
/// and one format: a run of one font can hold glyph runs of several
/// formats, and a format can come back after another, as text under a
/// comment does in the middle of text that is not, each time with a glyph
/// run of its own.
#[derive(Default)]
struct GlyphRuns(HashMap<(usize, u16), usize>);

impl GlyphRuns {
    /// The clusters of the next glyph run of the line.
    fn spans(&mut self, glyph_run: &parley::GlyphRun<'_, u32>) -> Vec<ClusterSpan> {
        let seen = self
            .0
            .entry((glyph_run.run().index(), glyph_run.style_index()))
            .or_default();
        let block = *seen;
        *seen += 1;
        cluster_spans(glyph_run, block)
    }
}

/// The clusters of a glyph run, the `block`th of the line with its run and
/// its format: those of that format, in the `block`th stretch of them in
/// visual order.
fn cluster_spans(glyph_run: &parley::GlyphRun<'_, u32>, block: usize) -> Vec<ClusterSpan> {
    let xs: Vec<f32> = glyph_run.positioned_glyphs().map(|g| g.x).collect();
    let end = glyph_run.offset() + glyph_run.advance();
    let mut spans: Vec<ClusterSpan> = Vec::new();
    let mut next = 0;
    let style = glyph_run.style_index();
    let mut stretch = 0;
    let mut inside = false;
    for cluster in glyph_run.run().visual_clusters() {
        if cluster.style_index() != style {
            if inside {
                stretch += 1;
                inside = false;
            }
            continue;
        }
        inside = true;
        if stretch < block {
            continue;
        }
        if stretch > block {
            break;
        }
        let glyphs = cluster.glyphs().count();
        spans.push(ClusterSpan {
            range: cluster.text_range(),
            x: xs.get(next).copied().unwrap_or(end),
            right: end,
            glyphs,
        });
        next += glyphs;
    }
    for i in 1..spans.len() {
        spans[i - 1].right = spans[i].x;
    }
    spans
}

/// A tab of a line: where it is in the text, where it went, and how far
/// it moves the text after it, the moves of the tabs before it included.
#[derive(Clone, Copy)]
struct LineTab {
    offset: usize,
    place: TabPlace,
    moved: f32,
}

/// Where the tabs of a laid out line go, given the right edge of the line.
/// Lines of right to left text are left as Parley laid them out.
fn line_tabs(
    line: &parley::Line<'_, u32>,
    source: &str,
    ruler: &TabRuler,
    clusters: &[Cluster],
    limit: f32,
) -> Vec<LineTab> {
    let mut spans = Vec::new();
    let mut runs = GlyphRuns::default();
    for item in line.items() {
        if let PositionedLayoutItem::GlyphRun(glyph_run) = item {
            if glyph_run.run().is_rtl() {
                return Vec::new();
            }
            spans.extend(runs.spans(&glyph_run));
        }
    }
    let first = |s: &ClusterSpan| source[s.range.start..].chars().next().unwrap_or(' ');
    if !spans.iter().any(|s| first(s) == '\t') {
        return Vec::new();
    }
    let pieces = spans.iter().map(|s| Piece {
        tab: first(s) == '\t',
        advance: s.right - s.x,
        first: first(s),
        kern: clusters
            .binary_search_by_key(&s.range.start, |c| c.start)
            .map_or(0.0, |i| clusters[i].kern),
    });
    let (places, _) = ruler.lay(pieces, spans[0].x, limit);
    let mut moved = 0.0;
    spans
        .iter()
        .filter(|s| first(s) == '\t')
        .zip(places)
        .map(|(span, place)| {
            // Where the tab starts once the tabs before it have moved.
            let place = TabPlace {
                start: place.start,
                ..place
            };
            moved += place.width - (span.right - span.x);
            LineTab {
                offset: span.range.start,
                place,
                moved,
            }
        })
        .collect()
}

/// The most dots, dashes or rules of the leader of a tab.
const MAX_LEADER_GLYPHS: usize = 10_000;

/// The leader of a tab: its character repeated across the space of the
/// tab, ending where the tab does.
fn leader_run(
    place: TabPlace,
    font: &FontData,
    size: f32,
    index: u32,
    format: &CharFormat,
    baseline: f32,
) -> Option<GlyphRun> {
    let c = place.stop.leader.character()?;
    let (id, advance) = char_glyph(font, size, c)?;
    if advance <= 0.0 || place.width < advance {
        return None;
    }
    // As many as a wide page holds at a readable size: a file may set the
    // tab at a thousandth of a point, which would make millions.
    let count = (((place.width + 0.01) / advance).floor() as usize).min(MAX_LEADER_GLYPHS);
    let end = place.start + place.width;
    let x = end - count as f32 * advance;
    Some(GlyphRun {
        font: font.clone(),
        size,
        format: index,
        color: format.color,
        text: std::iter::repeat_n(c, count).collect(),
        clusters: vec![(c.len_utf8() as u32, 1); count],
        glyphs: (0..count)
            .map(|i| Glyph {
                id,
                x: x + i as f32 * advance,
                y: baseline,
            })
            .collect(),
        x,
        advance: count as f32 * advance,
        baseline,
        outline: format.outline,
        shadow: format.shadow,
        // The background of the tab, which spans the whole of it, is drawn
        // with the tab.
        background: None,
        fill: format.fill.clone(),
        fill_page: format.fill_page,
    })
}

fn alignment(alignment: Alignment) -> parley::Alignment {
    match alignment {
        Alignment::Left | Alignment::Auto => parley::Alignment::Left,
        Alignment::Center => parley::Alignment::Center,
        Alignment::Right => parley::Alignment::Right,
        Alignment::Justify => parley::Alignment::Justify,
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

/// How far a run is raised for a superscript, or lowered (negative) for a
/// subscript. Pages 15.4 raises a superscript until the top of its
/// capitals meets the top of the capitals of the text at full size, as
/// measured in its PDFs (FMT-06, B-022), where Pages '09 raised it until
/// the top of its text met the top of the text; a font that does not say
/// how tall its capitals are is raised as Pages '09 did. A subscript is
/// lowered until its bottom meets the bottom of the text. `size` is the
/// size of the run and `metrics` its font's metrics at that size.
fn script_shift(
    format: &CharFormat,
    size: f32,
    metrics: &parley::FontMetrics,
    font: &FontData,
) -> f32 {
    let full = format.font_size.to_pt() as f32 / size - 1.0;
    let (ascent, descent, _, _) = vertical_metrics(format, size, metrics);
    match format.baseline {
        Baseline::Normal => 0.0,
        Baseline::Superscript => cap_height(font).map_or(ascent, |cap| cap * size) * full,
        Baseline::Subscript => -descent * full,
    }
}

/// The height of the capitals of a font, in ems, when the font says it.
fn cap_height(font: &FontData) -> Option<f32> {
    use skrifa::raw::TableProvider;
    let font = skrifa::FontRef::from_index(font.data.as_ref(), font.index).ok()?;
    let units = f32::from(font.head().ok()?.units_per_em());
    let cap = f32::from(font.os2().ok()?.s_cap_height()?);
    (cap > 0.0).then_some(cap / units)
}

/// Where the leading of a line goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum LeadingPlace {
    /// Over the text, as Pages puts it with Apple's own fonts.
    Above,
    /// Under the text, as Pages puts it with fonts that have a line gap.
    Below,
    /// Split around the text, as Parley splits it, the larger half below.
    Around,
}

/// The ascent, descent and leading of a run in points, and where its
/// leading goes: those Pages uses for its family and weight when they were
/// measured (DOC-05), otherwise those of its font. `size` is the size of
/// the run and `metrics` its font's metrics at that size.
fn vertical_metrics(
    format: &CharFormat,
    size: f32,
    metrics: &parley::FontMetrics,
) -> (f32, f32, f32, LeadingPlace) {
    match pages_font(&format.font_family, format.weight.value(), format.italic) {
        // A fifth of the height above the text, where the leading of the
        // face rounds to nothing.
        Some(PagesFont {
            ascent,
            descent,
            leading,
            fifth: true,
            ..
        }) if (leading * size).round() == 0.0 => (
            ascent * size,
            descent * size,
            (ascent + descent) * size / 5.0,
            LeadingPlace::Above,
        ),
        Some(PagesFont {
            ascent,
            descent,
            leading,
            leading_above,
            ..
        }) => (
            ascent * size,
            descent * size,
            leading * size,
            if leading_above {
                LeadingPlace::Above
            } else {
                LeadingPlace::Below
            },
        ),
        None => (
            metrics.ascent,
            metrics.descent,
            metrics.leading,
            LeadingPlace::Around,
        ),
    }
}

/// A length of the document, kept in thousandths of a point, as a
/// double again: what Pages computes with before it rounds to a float.
fn millipoints(points: f32) -> f64 {
    (f64::from(points) * 1000.0).round() / 1000.0
}

/// Where Pages 15.4 starts the text of a list item after its label at
/// `label`, `text_indent` after it by the indents of the list, when the
/// label needs the room up to `need`, its position plus the width of the
/// digit 2 of its font at the size of the text: at the indent when it is
/// further than that, or a custom tab stop before it, otherwise at the
/// first tab stop from there, custom or default (step 19k of W1, 1,849
/// items exact). Positions are from the edge of the text.
fn list_text_stop(
    followed_by: desk_model::LabelFollow,
    label: f32,
    text_indent: f32,
    need: f32,
    tabs: &TabStops,
    interval: f32,
) -> f32 {
    // After a space or nothing, the text starts where the label needs it
    // to, or after the label when it is wider (step 19k of W1).
    if followed_by != desk_model::LabelFollow::Tab {
        return need;
    }
    let indent = label + text_indent;
    let custom = |from: f32| {
        tabs.stops()
            .iter()
            .map(|stop| stop.position.to_pt() as f32)
            .find(|&position| position >= from)
    };
    if indent > need {
        return custom(need).filter(|&c| c < indent).unwrap_or(indent);
    }
    custom(need).unwrap_or_else(|| {
        let interval = interval.max(1.0);
        (need / interval).ceil().max(1.0) * interval
    })
}

/// The line spacings of Screen View of Pages 15.4, as multiples of the
/// height of a line without its leading, and the line spacing, as a
/// multiple of single, up to which each applies, ties to the lower: the
/// midpoints between them. Whatever the paragraph sets, the line takes the
/// level its spacing falls in (step 19j of W1, 5,261 values swept in
/// steps of 1/240 without a miss).
const SCREEN_LINE_LEVELS: [(f32, f32); 3] = [(1.175, 1.1), (1.375, 1.25), (1.75, 1.5)];

/// The multiple of the line without its leading that Screen View spaces a
/// line by, for a line spacing and a line whose natural height, the
/// ascent, descent and leading of its font unrounded, is `natural` points
/// on the screen. A distance (at least, exactly, between) counts as a
/// multiple of that height, so it may fall a level as the Text Size grows
/// (step 19j).
fn screen_multiple(spacing: LineSpacing, natural: f32) -> f32 {
    let lines = match spacing {
        LineSpacing::Multiple { percent } => percent as f32 / 100.0,
        LineSpacing::AtLeast(length)
        | LineSpacing::Exactly(length)
        | LineSpacing::Between(length) => length.to_pt() as f32 / natural.max(f32::MIN_POSITIVE),
    };
    SCREEN_LINE_LEVELS
        .iter()
        .find(|(to, _)| lines <= *to)
        .map_or(2.0, |(_, multiple)| *multiple)
}

/// A run as Screen View of Pages 15.4 measures its line, in points of the
/// document (steps 19i and 19j of W1, every baseline of 364 and 105
/// captures to the pixel). The ascent, the descent and the leading are
/// each rounded to a whole point on the screen; the line without its
/// leading, H0, is their sum less the leading unrounded.
#[derive(Clone, Copy)]
struct ScreenLine {
    /// The part of H0 over the baseline: H0 less the descent unrounded.
    over: f32,
    /// The descent, unrounded.
    descent: f32,
    /// The leading, unrounded.
    leading: f32,
    /// The ascent, descent and leading unrounded, which a distance of line
    /// spacing is compared with.
    natural: f32,
}

impl ScreenLine {
    /// A line with runs of several sizes and fonts takes the largest of
    /// each part (step 19j, 105 cases).
    fn max(self, other: Self) -> Self {
        Self {
            over: self.over.max(other.over),
            descent: self.descent.max(other.descent),
            leading: self.leading.max(other.leading),
            natural: self.natural.max(other.natural),
        }
    }

    /// H0, which line spacing multiplies and which space between
    /// paragraphs counts in quarters.
    fn height(self) -> f32 {
        self.over + self.descent
    }
}

/// How Screen View measures the line of a run at a Text Size of `zoom`.
/// `size` is the size of the run and `metrics` its font's metrics at that
/// size.
fn screen_line(
    format: &CharFormat,
    size: f32,
    metrics: &parley::FontMetrics,
    zoom: f32,
) -> ScreenLine {
    let scaled = parley::FontMetrics {
        ascent: metrics.ascent * zoom,
        descent: metrics.descent * zoom,
        leading: metrics.leading * zoom,
        ..*metrics
    };
    let (ascent, descent, leading, _) = vertical_metrics(format, size * zoom, &scaled);
    let whole = ascent.round() + descent.round() + leading.round();
    // The room of readings and marks, as in print (W071).
    let (above, below) = annotation_room(format, size);
    ScreenLine {
        over: (whole - leading - descent) / zoom + above,
        descent: descent / zoom + below,
        leading: leading / zoom,
        natural: (ascent + descent + leading) / zoom,
    }
}

/// The box of a run, in whole points: Pages rounds the ascent, the descent
/// and the leading each to a whole point. A shift of the baseline moves
/// the box.
fn run_box(format: &CharFormat, size: f32, metrics: &parley::FontMetrics) -> RunBox {
    let (exact, exact_descent, exact_leading, place) = vertical_metrics(format, size, metrics);
    let (ascent, descent, leading) = (exact.round(), exact_descent.round(), exact_leading.round());
    let over = match place {
        LeadingPlace::Above => ascent + leading,
        LeadingPlace::Below => ascent,
        LeadingPlace::Around => ascent + (leading / 2.0).floor(),
    };
    let raise = (format.baseline_shift.to_pt() as f32).round();
    let (above, below) = annotation_room(format, size);
    RunBox {
        over: over + raise + above,
        under: ascent + descent + leading - over - raise + below,
        leading,
        fixed: match place {
            LeadingPlace::Above => 0.0,
            LeadingPlace::Below | LeadingPlace::Around => exact_leading,
        },
        descent,
        // Pages 15.4 sets the text on the bottom of the rounded box: the
        // unrounded descent, and the unrounded leading when some of it is
        // under the text, up from the bottom (B-020).
        rise: ascent + descent + leading
            - exact_descent
            - match place {
                LeadingPlace::Above => 0.0,
                LeadingPlace::Below | LeadingPlace::Around => exact_leading,
            }
            - over,
    }
}

/// Adds a character of the laid-out text as the letters it stands for: a
/// ligature that Pages joins as its letters, so that a PDF reads and finds
/// them, and a place where the word may break as nothing.
fn push_letters(text: &mut String, c: char) {
    match c {
        FI => text.push_str("fi"),
        FL => text.push_str("fl"),
        FF => text.push_str("ff"),
        FFI => text.push_str("ffi"),
        FFL => text.push_str("ffl"),
        SOFT_HYPHEN => {}
        c => text.push(c),
    }
}

/// The text that a run draws and its clusters, as [`GlyphRun::text`] and
/// [`GlyphRun::clusters`] describe them, given how many glyphs it has,
/// tabs left out.
fn run_text(
    source: &str,
    run: &parley::Run<'_, u32>,
    style: u16,
    glyphs: usize,
    whole_words: bool,
) -> (String, Vec<(u32, u32)>) {
    let mut text = String::new();
    let mut clusters: Vec<(u32, u32)> = Vec::new();
    let mut count = 0;
    // Whether the last cluster is a letter that the next one may join.
    let mut in_word = false;
    // The text of clusters without glyphs before the first with any.
    let mut pending = 0;
    for cluster in run.visual_clusters() {
        if cluster.style_index() != style {
            continue;
        }
        // A tab draws no glyph, and its leader is a run of its own.
        if source[cluster.text_range()].starts_with('\t') {
            in_word = false;
            continue;
        }
        let start = text.len();
        for c in source[cluster.text_range()].chars() {
            push_letters(&mut text, c);
        }
        let n = cluster.glyphs().count();
        count += n;
        let bytes = (text.len() - start) as u32;
        if n == 0 && cluster.is_ligature_continuation() {
            // A letter that a ligature of the font joins to the one before
            // it draws no glyph of its own: it goes with that ligature, so
            // that the ligature reads as all its letters.
            match clusters.last_mut() {
                Some(last) => last.0 += bytes,
                None => pending += bytes,
            }
        } else if n > 0 {
            let letter = !source[cluster.text_range()].contains(char::is_whitespace);
            match clusters.last_mut() {
                // With its letters spread, a word is one cluster, so that
                // a PDF reads it whole (B-023).
                Some(last) if whole_words && letter && in_word => {
                    last.0 += bytes;
                    last.1 += n as u32;
                }
                _ => clusters.push((bytes + std::mem::take(&mut pending), n as u32)),
            }
            in_word = letter;
        } else if bytes > 0 {
            clusters.push((bytes, 0));
            in_word = false;
        }
    }
    if pending > 0
        && let Some(last) = clusters.last_mut()
    {
        last.0 += pending;
    }
    if count != glyphs {
        clusters.clear();
    }
    (text, clusters)
}

/// The hyphen glyph of a font and its advance at a size.
fn hyphen_glyph(font: &FontData, size: f32) -> Option<(u32, f32)> {
    char_glyph(font, size, '-')
}

/// A run with a reading over it, on a line (W071).
struct Reading {
    text: Arc<str>,
    range: Range<usize>,
    x0: f32,
    x1: f32,
    top: f32,
    size: f32,
    format: u32,
}

/// The runs of a line with a reading, those next to each other with the
/// same reading joined: it goes over all of them (W071).
fn join_readings(mut readings: Vec<Reading>) -> Vec<Reading> {
    readings.sort_by_key(|r| r.range.start);
    let mut out: Vec<Reading> = Vec::with_capacity(readings.len());
    for reading in readings {
        match out.last_mut() {
            Some(last) if last.text == reading.text && last.range.end == reading.range.start => {
                last.range.end = reading.range.end;
                last.x0 = last.x0.min(reading.x0);
                last.x1 = last.x1.max(reading.x1);
                last.top = last.top.min(reading.top);
            }
            _ => out.push(reading),
        }
    }
    out
}

/// What is drawn over or under the text of a line (W071).
enum Annotation {
    /// The emphasis mark `mark` centered on each of `centers`.
    Marks {
        mark: char,
        size: f32,
        centers: Vec<f32>,
        y: f32,
        format: u32,
    },
    /// A reading centered on `center`.
    Reading {
        text: Arc<str>,
        size: f32,
        center: f32,
        y: f32,
        format: u32,
    },
}

impl TextSystem {
    /// The glyphs of a mark or a reading, in the format of the text under
    /// it at its own size, in the fonts that have its characters. They
    /// are no text of their own: a PDF reads the text under them.
    fn annotation_runs(&mut self, annotation: &Annotation, text: &ParagraphText) -> Vec<GlyphRun> {
        let (shown, size, format, y) = match annotation {
            Annotation::Marks {
                mark,
                size,
                format,
                y,
                ..
            } => (mark.to_string(), *size, *format, *y),
            Annotation::Reading {
                text,
                size,
                format,
                y,
                ..
            } => (text.to_string(), *size, *format, *y),
        };
        let Some(base) = text.formats().get(format as usize) else {
            return Vec::new();
        };
        let look = CharFormat {
            font_size: desk_model::Length::from_pt(f64::from(size)),
            emphasis: desk_model::Emphasis::NONE,
            ruby: None,
            baseline: desk_model::Baseline::Normal,
            baseline_shift: desk_model::Length::ZERO,
            tracking: 0,
            underline: LineStyle::None,
            strikethrough: LineStyle::None,
            background: None,
            field: None,
            link: None,
            ..base.clone()
        };
        let paragraph = ParagraphText::from_runs(
            desk_model::ParaFormat::default(),
            look.clone(),
            [(shown.as_str(), look)],
        );
        let laid = self.layout(&paragraph, &crate::Column::new(100_000.0), 0.0);
        let Some(line) = laid.lines.into_iter().next() else {
            return Vec::new();
        };
        let left = line.runs.iter().map(|r| r.x).fold(f32::MAX, f32::min);
        let right = line
            .runs
            .iter()
            .map(|r| r.x + r.advance)
            .fold(f32::MIN, f32::max);
        if left > right {
            return Vec::new();
        }
        let place = |mut run: GlyphRun, dx: f32| {
            let dy = y - line.baseline;
            for glyph in &mut run.glyphs {
                glyph.x += dx;
                glyph.y += dy;
            }
            run.x += dx;
            run.baseline += dy;
            run.format = format;
            run.text.clear();
            run.clusters.clear();
            run.background = None;
            run
        };
        match annotation {
            Annotation::Reading { center, .. } => {
                let dx = center - (left + right) / 2.0;
                line.runs.into_iter().map(|r| place(r, dx)).collect()
            }
            Annotation::Marks { centers, .. } => {
                // The mark once, then at each place.
                let Some(mark) = line.runs.into_iter().find(|r| !r.glyphs.is_empty()) else {
                    return Vec::new();
                };
                let width = right - left;
                let first = mark.glyphs[0];
                let mut run = place(mark, 0.0);
                run.glyphs = centers
                    .iter()
                    .map(|c| Glyph {
                        id: first.id,
                        x: c - width / 2.0,
                        y,
                    })
                    .collect();
                let lo = centers.iter().copied().fold(f32::MAX, f32::min);
                let hi = centers.iter().copied().fold(f32::MIN, f32::max);
                run.x = lo - width / 2.0;
                run.advance = hi - lo + width;
                vec![run]
            }
        }
    }
}

/// How large an emphasis mark is beside its text (W071).
const MARK_SCALE: f32 = 0.5;

/// How large a reading is beside the text under it (W071).
const RUBY_SCALE: f32 = 0.5;

/// The room above a run for its reading, and above or below it for its
/// marks, which the line grows by (W071).
fn annotation_room(format: &CharFormat, size: f32) -> (f32, f32) {
    let mut above = 0.0;
    let mut below = 0.0;
    if format.ruby.is_some() {
        above += (size * RUBY_SCALE * 1.2).round();
    }
    if format.emphasis.is_some() {
        let room = (size * MARK_SCALE * 0.6).round();
        if format.emphasis.below {
            below += room;
        } else {
            above += room;
        }
    }
    (above, below)
}

/// The glyph of a character in a font and its advance at a size.
fn char_glyph(font: &FontData, size: f32, c: char) -> Option<(u32, f32)> {
    use skrifa::MetadataProvider;
    use skrifa::instance::{LocationRef, Size};
    let font = skrifa::FontRef::from_index(font.data.as_ref(), font.index).ok()?;
    let id = font.charmap().map(c)?;
    let advance = font
        .glyph_metrics(Size::new(size), LocationRef::default())
        .advance_width(id)?;
    Some((id.to_u32(), advance))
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

    #[test]
    fn ligatures_are_their_letters_in_the_text_of_a_run() {
        // Review RV, batch 4: the ffl of Hoefler Text was left as U+FB04
        // in PDFs, where a search for "baffle" did not find it.
        let mut text = String::new();
        for c in ['b', 'a', FFL, 'e', ' ', FI, FL, FF, FFI, SOFT_HYPHEN] {
            push_letters(&mut text, c);
        }
        assert_eq!(text, "baffle fiflffffi");
    }

    #[test]
    fn what_was_measured_of_a_missing_font_is_measured_again_once_it_is_added() {
        // Review RV, batch 4: the widths of digits, the metrics and the
        // kerning of spaces kept those of the font that stood for the
        // family before it was added.
        let name = "DeskSansSpace60";
        let fonts =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../corpus/fixtures/fonts");
        let data = std::fs::read(fonts.join(format!("{name}.ttf"))).unwrap();
        let format = CharFormat {
            font_family: name.into(),
            ..CharFormat::default()
        };
        let mut system = TextSystem::new();
        system.digit_width(&format);
        system.unit_metrics(&format);
        assert!(!system.digit_widths.is_empty() && !system.unit_metrics.is_empty());
        system.add_fonts(data);
        assert!(system.digit_widths.is_empty());
        assert!(system.unit_metrics.is_empty());
        assert!(system.space_kerns.is_empty());
    }
}

#[cfg(test)]
mod kept_tests {
    use super::*;

    #[test]
    fn b_059_past_its_size_what_was_used_longest_ago_is_forgotten() {
        let mut kept: Kept<u64, u64> = Kept::new();
        for n in 0..KEPT_MAX as u64 {
            kept.insert(n % 7, n, n);
        }
        // The first paragraphs are used again, as the next layout of the
        // document does.
        for n in 0..100 {
            assert_eq!(kept.get(n % 7, &n), Some(n));
        }
        kept.insert(0, u64::MAX, 1);
        assert!(kept.count <= KEPT_MAX / 2 + 2, "{}", kept.count);
        for n in 0..100 {
            assert_eq!(kept.get(n % 7, &n), Some(n), "{n}");
        }
        assert_eq!(kept.get(1, &1000), None);
        assert_eq!(kept.get(0, &u64::MAX), Some(1));
    }
}

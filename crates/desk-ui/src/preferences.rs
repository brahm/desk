// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The preferences of the apps, which hold for every document (FMT-17).
//!
//! They live in a key file in the configuration folder of the user,
//! `desk/preferences.ini`, which the three apps share. Every window
//! follows a change at once.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::rc::Rc;

use adw::prelude::*;
use gtk::glib;

use desk_model::table::{CALCULATIONS, function};
use desk_model::{AutoCorrect, QuoteStyle, Quotes, Replacement, Rgba};

use crate::TemplateFormat;
use crate::i18n::{tr, trn};
use crate::reduce::{Kept, MovieFormat};

/// The units of the rulers and of lengths in the Inspector (FMT-17).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Units {
    /// Centimeters.
    Centimeters,
    /// Inches.
    Inches,
    /// Points, 72 to the inch.
    Points,
    /// Picas, 6 to the inch.
    Picas,
}

impl Units {
    /// Every unit, in the order of the menu.
    pub const ALL: [Self; 4] = [Self::Centimeters, Self::Inches, Self::Points, Self::Picas];

    /// The points in one unit.
    pub fn points(self) -> f64 {
        match self {
            Self::Centimeters => 72.0 / 2.54,
            Self::Inches => 72.0,
            Self::Points => 1.0,
            Self::Picas => 12.0,
        }
    }

    /// The name in the key file.
    fn key(self) -> &'static str {
        match self {
            Self::Centimeters => "centimeters",
            Self::Inches => "inches",
            Self::Points => "points",
            Self::Picas => "picas",
        }
    }

    fn from_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|u| u.key() == key)
    }

    /// The name shown in the preferences.
    pub fn name(self) -> String {
        match self {
            Self::Centimeters => tr("Centimeters"),
            Self::Inches => tr("Inches"),
            Self::Points => tr("Points"),
            Self::Picas => tr("Picas"),
        }
    }

    /// The symbol written after a length.
    pub fn symbol(self) -> String {
        match self {
            Self::Centimeters => tr("cm"),
            Self::Inches => tr("in"),
            Self::Points => tr("pt"),
            Self::Picas => tr("pc"),
        }
    }

    /// How many decimal places a length in this unit shows.
    pub fn digits(self) -> u32 {
        match self {
            Self::Centimeters | Self::Inches => 2,
            Self::Points | Self::Picas => 1,
        }
    }

    /// The step of a field in this unit, in units.
    pub fn step(self) -> f64 {
        match self {
            Self::Centimeters => 0.1,
            Self::Inches => 0.125,
            Self::Points => 1.0,
            Self::Picas => 0.5,
        }
    }

    /// The distance between numbered ticks of a ruler and how many parts
    /// each is divided in, in units.
    pub fn ticks(self) -> (f64, u32) {
        match self {
            Self::Centimeters => (1.0, 4),
            Self::Inches => (1.0, 8),
            Self::Points => (72.0, 6),
            Self::Picas => (6.0, 6),
        }
    }

    /// The units of a country that measures in inches, centimeters
    /// otherwise, as Pages chooses them from the region.
    pub fn of_region(region: &str) -> Self {
        if matches!(region, "US" | "LR" | "MM") {
            Self::Inches
        } else {
            Self::Centimeters
        }
    }
}

/// What a click on a link of a document to the web does: a link to
/// another document or to a bookmark always opens (decided by the owner
/// in review RV, batch 5).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OpenLinks {
    /// Shows the address and asks first.
    Ask,
    /// Opens it at once.
    Open,
    /// Never opens it.
    Never,
}

impl OpenLinks {
    /// The choices, in the order the preferences list them.
    pub const ALL: [Self; 3] = [Self::Ask, Self::Open, Self::Never];

    /// The word of the preferences file.
    pub fn word(self) -> &'static str {
        match self {
            Self::Ask => "ask",
            Self::Open => "open",
            Self::Never => "never",
        }
    }

    /// The choice of a word of the preferences file.
    pub fn from_word(word: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|c| c.word() == word)
    }

    /// The name the preferences show.
    pub fn label(self) -> String {
        match self {
            Self::Ask => tr("Ask First"),
            Self::Open => tr("Open at Once"),
            Self::Never => tr("Never Open"),
        }
    }
}

/// The preferences.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Preferences {
    /// The units of the rulers (FMT-17).
    pub units: Units,
    /// Whether rulers count in percentages of the width of the text
    /// (FMT-17).
    pub percent: bool,
    /// Whether rulers count from the middle of the text instead of its
    /// left edge (FMT-17).
    pub center_origin: bool,
    /// Whether the vertical ruler shows with the horizontal one (FMT-17).
    pub vertical_ruler: bool,
    /// Whether a paragraph that starts with "•", "-", "*", "+", "1.",
    /// "1)", "a." or "I." and a space becomes a list on Return (LST-01).
    pub automatic_lists: bool,
    /// Whether straight quotes become curly ones as they are typed (TXT-06,
    /// PXV-08).
    pub smart_quotes: bool,
    /// Whether two hyphens become an em dash as they are typed (TXT-06).
    pub smart_dashes: bool,
    /// The quotes that smart quotes make, as Double Quotes and Single
    /// Quotes of Pages 15.4 choose them (PXV-08).
    pub quotes: QuoteStyle,
    /// The corrections made while typing (TXT-07).
    pub autocorrect: AutoCorrect,
    /// Whether misspelled words are marked as they are typed (TXT-10).
    pub check_spelling: bool,
    /// Whether the mistakes of the proofreader are marked as they are
    /// typed (TXT-11).
    pub proofread: bool,
    /// The language that every text is checked in, as a BCP 47 tag; none for
    /// that of each text (PS-2025).
    pub spelling_language: Option<String>,
    /// Whether a misspelled word that the dictionary has one suggestion
    /// for is corrected as it is typed (TXT-07).
    pub accept_single_suggestion: bool,
    /// Whether email and web addresses become links as they are typed
    /// (TXT-07, EST-25). As in Pages, it belongs to the computer, not to
    /// the document.
    pub detect_links: bool,
    /// Whether phone numbers become links as they are typed (NS-0663).
    pub detect_phones: bool,
    /// Whether text that becomes a link takes the character style Link
    /// (NS-0664).
    pub link_style: bool,
    /// The zoom of a new window, in percent (INT-07): 125, as in Pages;
    /// [`AUTOMATIC_ZOOM`] for the zoom that fits the width of the window.
    pub zoom: u32,
    /// The color of the invisible characters (INT-10).
    pub invisibles_color: Rgba,
    /// Whether the words and pages of the document show at the bottom of
    /// the window (DOC-20).
    pub show_counts: bool,
    /// What the count at the bottom of the window counts: words,
    /// characters, characters-without-spaces, paragraphs or pages
    /// (DOC-20).
    pub count: String,
    /// Whether a banner says so when a document opens with problems, as
    /// the Warnings window of Pages shows itself (INT-22).
    pub show_warnings: bool,
    /// Whether a new document opens in Screen View (PXV-01).
    pub screen_view: bool,
    /// The font families of the Favorites collection of the Fonts
    /// popover (INT-15).
    pub font_favorites: Vec<String>,
    /// Whether a saved document holds a picture of its first page, which
    /// file managers show (DOC-09).
    pub include_preview: bool,
    /// Whether movies and sounds are made smaller when they are inserted,
    /// as Pages 15.4 optimizes them for iPhone and iPad (W119).
    pub optimize_media: bool,
    /// Whether an image larger than the slide is made smaller to fit as it
    /// is placed, as the preference of Keynote (KOBJ-02).
    pub scale_placed_images: bool,
    /// What Reduce File Size was set to when it last reduced a file, which
    /// its window opens with (B-268).
    pub reduction: Kept,
    /// What Ctrl+N starts a document from in each app, by the extension of
    /// its templates, as For New Documents of Pages 15.4 (W019, DOC-02):
    /// `chooser`, a template such as `blank`, or `mine:` and the name of
    /// one of My Templates.
    pub new_documents: BTreeMap<String, String>,
    /// Whether new documents of the Blank templates take the font and
    /// size below, as "Set font and size for new Basic documents" of
    /// Pages 15.4 (PXV-03).
    pub set_default_font: bool,
    /// The font family of new documents, when `set_default_font` is on.
    pub default_font: String,
    /// The font size of new documents, in points, when
    /// `set_default_font` is on.
    pub default_font_size: desk_model::Length,
    /// The color of the guides that a drag of objects snaps to (OBJ-27).
    pub guide_color: Rgba,
    /// The color of the guides of the page templates.
    pub template_guide_color: Rgba,
    /// Whether a drag of objects snaps their middles to the middles of the
    /// page and of other objects, with a guide (OBJ-27).
    pub guides_at_center: bool,
    /// Whether a drag of objects snaps their edges to the edges of the
    /// page, its margins and other objects, with a guide (OBJ-27).
    pub guides_at_edges: bool,
    /// Whether an object resized snaps to the sizes of the others, with a
    /// line that shows them (B-238).
    pub guides_relative_sizing: bool,
    /// Whether an object moved snaps to the spaces between the others.
    pub guides_relative_spacing: bool,
    /// Whether a drag of objects shows where they go, how big they get or
    /// how far they turn, next to the pointer (OBJ-23).
    pub show_size_and_position: bool,
    /// Whether a curve drawn with the pen or added to a shape has handles
    /// of its own, and not those that the points beside it give (B-238).
    pub curves_default_to_bezier: bool,
    /// Whether the formulas name the cells by the texts of their headers
    /// (NFOR-10, NS-0644).
    pub header_labels: bool,
    /// Whether a cell being typed is completed with the values of its column
    /// (NS-0642).
    pub cell_suggestions: bool,
    /// The names of the instant calculations that the bar at the foot of Desk
    /// Tables shows (NS-0618).
    pub calculations: Vec<String>,
    /// The names of the last functions put in a formula, the newest first
    /// (T104).
    pub recent_functions: Vec<String>,
    /// Whether a table that grows moves the objects beside and under it
    /// aside, as Pages '09 did (TAB-09).
    pub move_objects_aside: bool,
    /// What a click on a link of a document to the web does; none until
    /// the first such click asks.
    pub open_links: Option<OpenLinks>,
    /// The name that comments and changes are written under (W150); empty
    /// for the full name of the user of the computer.
    pub author: String,
    /// The names that comments and changes were written under before
    /// the author's name changed, which show under the current name, as
    /// in Pages 15.4 (B-066).
    pub former_authors: Vec<String>,
    /// The size of the text of the comments, one of [`COMMENT_SIZES`]
    /// (REV-08).
    pub comment_size: u32,
}

/// The zoom that fits the width of the window, which Default Zoom calls
/// Automatic, as in Pages 16.0 (INT-07).
pub const AUTOMATIC_ZOOM: u32 = 0;

/// The sizes of the text of the comments, which Text Size offers: those
/// of Pages 16.0, read on the Mac on 16 December 2026 (REV-08). Pages
/// counts them in the points of the Mac, which are the pixels of GTK.
pub const COMMENT_SIZES: [u32; 9] = [12, 13, 14, 15, 16, 18, 22, 24, 28];

/// The size of the text of the comments until it is changed: the one
/// nearest the body text of GNOME, 11 points or 14.7 pixels, so that the
/// comments keep the look of the rest of the window (D-083).
pub const COMMENT_SIZE: u32 = 15;

/// The color of invisible characters until it is changed: the blue of
/// Pages, #2E88EB.
pub const INVISIBLES_COLOR: Rgba = Rgba::rgb(46, 136, 235);

/// The color of the alignment guides until it is changed: the yellow of
/// Alignment Guides in the Rulers settings of Pages 15.4, as seen on the
/// owner's Mac on 28 November 2026 (W124); Pages '09 drew them blue.
pub const GUIDE_COLOR: Rgba = Rgba::rgb(232, 203, 72);

/// The color of the guides of the page templates until it is changed, the
/// blue of GNOME, so that they are told from the guides of a page (D-117).
pub const TEMPLATE_GUIDE_COLOR: Rgba = Rgba::rgb(53, 132, 228);

/// The region of the first language that names one, as BR in pt_BR or
/// US in en_US; empty when none does, as in C.UTF-8.
pub(crate) fn region() -> String {
    glib::language_names()
        .iter()
        .find_map(|l| {
            l.split(['.', '@'])
                .next()?
                .split('_')
                .nth(1)
                .map(str::to_owned)
        })
        .unwrap_or_default()
}

impl Default for Preferences {
    fn default() -> Self {
        let region = region();
        Self {
            units: Units::of_region(&region),
            percent: false,
            center_origin: false,
            vertical_ruler: false,
            automatic_lists: true,
            smart_quotes: true,
            smart_dashes: true,
            quotes: QuoteStyle::default(),
            autocorrect: AutoCorrect::default(),
            check_spelling: true,
            proofread: false,
            spelling_language: None,
            accept_single_suggestion: false,
            detect_links: true,
            detect_phones: false,
            link_style: true,
            zoom: 125,
            invisibles_color: INVISIBLES_COLOR,
            show_counts: true,
            count: "words".into(),
            show_warnings: true,
            screen_view: false,
            font_favorites: Vec::new(),
            include_preview: true,
            optimize_media: false,
            scale_placed_images: true,
            reduction: Kept::default(),
            // Ctrl+N starts from Blank at once (INT-01, path E).
            new_documents: BTreeMap::new(),
            // What the sheet of Pages 15.4 offers first.
            set_default_font: false,
            default_font: "Helvetica Neue".into(),
            default_font_size: desk_model::Length::from_pt(11.0),
            guide_color: GUIDE_COLOR,
            template_guide_color: TEMPLATE_GUIDE_COLOR,
            // As in Pages: at the middles, and not at the edges.
            guides_at_center: true,
            guides_at_edges: false,
            guides_relative_sizing: true,
            guides_relative_spacing: true,
            show_size_and_position: true,
            curves_default_to_bezier: false,
            header_labels: true,
            cell_suggestions: true,
            calculations: CALCULATIONS[..5].iter().map(|c| (*c).to_owned()).collect(),
            recent_functions: Vec::new(),
            move_objects_aside: true,
            open_links: None,
            author: String::new(),
            former_authors: Vec::new(),
            comment_size: COMMENT_SIZE,
        }
    }
}

/// How many functions the list of the last ones has.
const MOST_RECENT_FUNCTIONS: usize = 10;

const RULERS: &str = "rulers";
const EDITING: &str = "editing";
const WINDOW: &str = "window";
/// The key of what new documents start from in each app, by the extension
/// of its templates (SF-13 AC-14).
const NEW_DOCUMENTS: [(&str, &str); 3] = [
    ("ott", "new-documents"),
    ("ots", "new-spreadsheets"),
    ("otp", "new-presentations"),
];
const SAVING: &str = "saving";

/// The word of each format of movies of Reduce File Size.
const MOVIE_FORMATS: [(&str, MovieFormat); 3] = [
    ("h264", MovieFormat::Compatible),
    ("hevc", MovieFormat::Efficient),
    ("original", MovieFormat::Original),
];
const FONTS: &str = "fonts";

/// A color as `#rrggbb`, or `#rrggbbaa` when it is not opaque.
fn color_key(color: Rgba) -> String {
    let Rgba { r, g, b, a } = color;
    if a == 255 {
        format!("#{r:02x}{g:02x}{b:02x}")
    } else {
        format!("#{r:02x}{g:02x}{b:02x}{a:02x}")
    }
}

fn color_from_key(key: &str) -> Option<Rgba> {
    let hex = key.strip_prefix('#')?;
    let byte = |i: usize| u8::from_str_radix(hex.get(i..i + 2)?, 16).ok();
    match hex.len() {
        6 => Some(Rgba::rgb(byte(0)?, byte(2)?, byte(4)?)),
        8 => Some(Rgba {
            r: byte(0)?,
            g: byte(2)?,
            b: byte(4)?,
            a: byte(6)?,
        }),
        _ => None,
    }
}

impl Preferences {
    /// What Ctrl+N starts from in the app whose templates have
    /// `extension`, Blank until it is changed.
    pub fn new_from(&self, extension: &str) -> &str {
        self.new_documents
            .get(extension)
            .map_or("blank", String::as_str)
    }

    /// Keeps what Ctrl+N starts from in the app whose templates have
    /// `extension`.
    pub fn set_new_from(&mut self, extension: &str, key: String) {
        self.new_documents.insert(extension.to_owned(), key);
    }

    /// Reads preferences from a key file; what it lacks keeps its default.
    fn read(file: &glib::KeyFile) -> Self {
        let mut out = Self::default();
        if let Some(units) = file
            .string(RULERS, "units")
            .ok()
            .and_then(|u| Units::from_key(&u))
        {
            out.units = units;
        }
        let flag = |key: &str, default: bool| file.boolean(RULERS, key).unwrap_or(default);
        out.percent = flag("percent", out.percent);
        out.center_origin = flag("center-origin", out.center_origin);
        out.vertical_ruler = flag("vertical-ruler", out.vertical_ruler);
        let editing = |key: &str, default: bool| file.boolean(EDITING, key).unwrap_or(default);
        out.automatic_lists = editing("automatic-lists", out.automatic_lists);
        out.smart_quotes = editing("smart-quotes", out.smart_quotes);
        // One switch had both before.
        out.smart_dashes = editing("smart-dashes", out.smart_quotes);
        let quotes = |key: &str, choices: &[Quotes], default: Quotes| {
            file.string(EDITING, key)
                .ok()
                .and_then(|q| Quotes::from_sample(&q, choices))
                .unwrap_or(default)
        };
        out.quotes.double = quotes("double-quotes", &Quotes::DOUBLE, out.quotes.double);
        out.quotes.single = quotes("single-quotes", &Quotes::SINGLE, out.quotes.single);
        out.check_spelling = editing("check-spelling", out.check_spelling);
        out.proofread = editing("proofread", out.proofread);
        out.spelling_language = file
            .string(EDITING, "spelling-language")
            .ok()
            .map(String::from)
            .filter(|language| !language.is_empty());
        out.accept_single_suggestion =
            editing("accept-single-suggestion", out.accept_single_suggestion);
        out.detect_links = editing("detect-links", out.detect_links);
        out.detect_phones = editing("detect-phones", out.detect_phones);
        out.link_style = editing("link-style", out.link_style);
        if let Ok(zoom) = file.integer(RULERS, "zoom") {
            out.zoom = if zoom == AUTOMATIC_ZOOM as i32 {
                AUTOMATIC_ZOOM
            } else {
                zoom.clamp(10, 1000) as u32
            };
        }
        if let Ok(size) = file.integer(EDITING, "comment-size")
            && let Ok(size) = u32::try_from(size)
            && COMMENT_SIZES.contains(&size)
        {
            out.comment_size = size;
        }
        if let Some(color) = file
            .string(WINDOW, "invisibles-color")
            .ok()
            .and_then(|c| color_from_key(&c))
        {
            out.invisibles_color = color;
        }
        out.show_counts = file
            .boolean(WINDOW, "show-counts")
            .unwrap_or(out.show_counts);
        if let Ok(count) = file.string(WINDOW, "count") {
            out.count = count.to_string();
        }
        out.open_links = file
            .string(WINDOW, "open-links")
            .ok()
            .and_then(|w| OpenLinks::from_word(&w));
        if let Ok(author) = file.string(EDITING, "author") {
            out.author = author.trim().to_owned();
        }
        // One a line, as a name has none.
        if let Ok(names) = file.string(EDITING, "former-authors") {
            out.former_authors = names
                .lines()
                .filter(|n| !n.is_empty())
                .map(str::to_owned)
                .collect();
        }
        out.show_warnings = file
            .boolean(WINDOW, "show-warnings")
            .unwrap_or(out.show_warnings);
        out.screen_view = file
            .boolean(WINDOW, "screen-view")
            .unwrap_or(out.screen_view);
        for (extension, name) in NEW_DOCUMENTS {
            if let Ok(key) = file.string(WINDOW, name) {
                out.set_new_from(extension, key.to_string());
            }
        }
        out.set_default_font = editing("set-default-font", out.set_default_font);
        if let Ok(font) = file.string(EDITING, "default-font")
            && !font.is_empty()
        {
            out.default_font = font.to_string();
        }
        if let Ok(size) = file.double(EDITING, "default-font-size") {
            out.default_font_size = desk_model::Length::from_pt(size.clamp(1.0, 1638.0));
        }
        if let Ok(favorites) = file.string(FONTS, "favorites") {
            out.font_favorites = favorites
                .split(';')
                .filter(|n| !n.is_empty())
                .map(str::to_owned)
                .collect();
        }
        out.include_preview = file
            .boolean(SAVING, "include-preview")
            .unwrap_or(out.include_preview);
        out.optimize_media = file
            .boolean(SAVING, "optimize-media")
            .unwrap_or(out.optimize_media);
        let kept = &mut out.reduction;
        let chosen = |key: &str, default| file.boolean(SAVING, key).unwrap_or(default);
        kept.images = chosen("reduce-images", kept.images);
        kept.trimmed = chosen("reduce-trimmed", kept.trimmed);
        if let Ok(word) = file.string(SAVING, "reduce-format")
            && let Some((_, format)) = MOVIE_FORMATS.iter().find(|(w, _)| *w == word)
        {
            kept.format = *format;
        }
        if let Ok(quality) = file.integer(SAVING, "reduce-quality") {
            kept.quality = quality.clamp(0, crate::reduce::QUALITIES.len() as i32 - 1) as u32;
        }
        if let Some(color) = file
            .string(EDITING, "guide-color")
            .ok()
            .and_then(|c| color_from_key(&c))
        {
            out.guide_color = color;
        }
        if let Some(color) = file
            .string(EDITING, "template-guide-color")
            .ok()
            .and_then(|c| color_from_key(&c))
        {
            out.template_guide_color = color;
        }
        out.show_size_and_position = editing("show-size-and-position", out.show_size_and_position);
        out.scale_placed_images = editing("scale-placed-images", out.scale_placed_images);
        out.curves_default_to_bezier =
            editing("curves-default-to-bezier", out.curves_default_to_bezier);
        out.header_labels = editing("use-header-names-as-labels", out.header_labels);
        out.cell_suggestions = editing("show-cell-suggestions", out.cell_suggestions);
        if let Ok(names) = file.string(EDITING, "instant-calculations") {
            let on = |name: &&str| names.split(',').any(|on| on == *name);
            out.calculations = CALCULATIONS
                .into_iter()
                .filter(on)
                .map(str::to_owned)
                .collect();
        }
        if let Ok(names) = file.string(EDITING, "recent-functions") {
            let known = |name: &&str| function(name).is_some();
            let names = names.split(',').filter(known).map(str::to_owned);
            out.recent_functions = names.take(MOST_RECENT_FUNCTIONS).collect();
        }
        out.guides_at_center = editing("guides-at-center", out.guides_at_center);
        out.guides_at_edges = editing("guides-at-edges", out.guides_at_edges);
        out.guides_relative_sizing = editing("guides-relative-sizing", out.guides_relative_sizing);
        out.guides_relative_spacing =
            editing("guides-relative-spacing", out.guides_relative_spacing);
        out.move_objects_aside = editing("move-objects-aside", out.move_objects_aside);
        let correct = &mut out.autocorrect;
        correct.capitalization = editing("fix-capitalization", correct.capitalization);
        correct.ordinals = editing("superscript-ordinals", correct.ordinals);
        correct.fractions = editing("format-fractions", correct.fractions);
        correct.replace = editing("replace-text", correct.replace);
        if let Ok(list) = file.string(EDITING, "replacements") {
            correct.replacements = list
                .lines()
                .filter_map(|entry| {
                    let mut parts = entry.splitn(3, '\t');
                    let enabled = parts.next()? == "1";
                    let from = parts.next()?;
                    let to = parts.next()?;
                    Some(Replacement {
                        enabled,
                        ..Replacement::new(from, to)
                    })
                })
                .collect();
        }
        out
    }

    fn write(&self, file: &glib::KeyFile) {
        file.set_string(RULERS, "units", self.units.key());
        file.set_boolean(RULERS, "percent", self.percent);
        file.set_boolean(RULERS, "center-origin", self.center_origin);
        file.set_boolean(RULERS, "vertical-ruler", self.vertical_ruler);
        file.set_boolean(EDITING, "automatic-lists", self.automatic_lists);
        file.set_boolean(EDITING, "smart-quotes", self.smart_quotes);
        file.set_boolean(EDITING, "smart-dashes", self.smart_dashes);
        file.set_string(EDITING, "double-quotes", &self.quotes.double.sample());
        file.set_string(EDITING, "single-quotes", &self.quotes.single.sample());
        file.set_boolean(EDITING, "check-spelling", self.check_spelling);
        file.set_boolean(EDITING, "proofread", self.proofread);
        let language = self.spelling_language.as_deref().unwrap_or_default();
        file.set_string(EDITING, "spelling-language", language);
        file.set_boolean(
            EDITING,
            "accept-single-suggestion",
            self.accept_single_suggestion,
        );
        file.set_boolean(EDITING, "detect-links", self.detect_links);
        file.set_boolean(EDITING, "detect-phones", self.detect_phones);
        file.set_boolean(EDITING, "link-style", self.link_style);
        file.set_integer(RULERS, "zoom", self.zoom as i32);
        file.set_string(
            WINDOW,
            "invisibles-color",
            &color_key(self.invisibles_color),
        );
        file.set_boolean(WINDOW, "show-counts", self.show_counts);
        file.set_string(WINDOW, "count", &self.count);
        match self.open_links {
            Some(choice) => file.set_string(WINDOW, "open-links", choice.word()),
            None => {
                let _ = file.remove_key(WINDOW, "open-links");
            }
        }
        if self.author.is_empty() {
            let _ = file.remove_key(EDITING, "author");
        } else {
            file.set_string(EDITING, "author", &self.author);
        }
        if self.former_authors.is_empty() {
            let _ = file.remove_key(EDITING, "former-authors");
        } else {
            file.set_string(EDITING, "former-authors", &self.former_authors.join("\n"));
        }
        file.set_integer(EDITING, "comment-size", self.comment_size as i32);
        file.set_boolean(WINDOW, "show-warnings", self.show_warnings);
        file.set_boolean(WINDOW, "screen-view", self.screen_view);
        // As a list of the key file: names, each ended by a semicolon.
        let favorites: String = self
            .font_favorites
            .iter()
            .map(|n| format!("{};", n.replace(';', "")))
            .collect();
        file.set_string(FONTS, "favorites", &favorites);
        file.set_boolean(SAVING, "include-preview", self.include_preview);
        file.set_boolean(SAVING, "optimize-media", self.optimize_media);
        let kept = &self.reduction;
        file.set_boolean(SAVING, "reduce-images", kept.images);
        file.set_boolean(SAVING, "reduce-trimmed", kept.trimmed);
        if let Some((word, _)) = MOVIE_FORMATS.iter().find(|(_, f)| *f == kept.format) {
            file.set_string(SAVING, "reduce-format", word);
        }
        file.set_integer(SAVING, "reduce-quality", kept.quality as i32);
        for (extension, name) in NEW_DOCUMENTS {
            if let Some(key) = self.new_documents.get(extension) {
                file.set_string(WINDOW, name, key);
            }
        }
        file.set_boolean(EDITING, "set-default-font", self.set_default_font);
        file.set_string(EDITING, "default-font", &self.default_font);
        file.set_double(EDITING, "default-font-size", self.default_font_size.to_pt());
        file.set_string(EDITING, "guide-color", &color_key(self.guide_color));
        file.set_string(
            EDITING,
            "template-guide-color",
            &color_key(self.template_guide_color),
        );
        file.set_boolean(EDITING, "scale-placed-images", self.scale_placed_images);
        file.set_boolean(EDITING, "guides-at-center", self.guides_at_center);
        file.set_boolean(
            EDITING,
            "curves-default-to-bezier",
            self.curves_default_to_bezier,
        );
        file.set_boolean(EDITING, "use-header-names-as-labels", self.header_labels);
        file.set_boolean(EDITING, "show-cell-suggestions", self.cell_suggestions);
        file.set_string(
            EDITING,
            "instant-calculations",
            &self.calculations.join(","),
        );
        file.set_string(
            EDITING,
            "recent-functions",
            &self.recent_functions.join(","),
        );
        file.set_boolean(EDITING, "guides-at-edges", self.guides_at_edges);
        file.set_boolean(
            EDITING,
            "guides-relative-sizing",
            self.guides_relative_sizing,
        );
        file.set_boolean(
            EDITING,
            "guides-relative-spacing",
            self.guides_relative_spacing,
        );
        file.set_boolean(EDITING, "move-objects-aside", self.move_objects_aside);
        file.set_boolean(
            EDITING,
            "show-size-and-position",
            self.show_size_and_position,
        );
        let correct = &self.autocorrect;
        file.set_boolean(EDITING, "fix-capitalization", correct.capitalization);
        file.set_boolean(EDITING, "superscript-ordinals", correct.ordinals);
        file.set_boolean(EDITING, "format-fractions", correct.fractions);
        file.set_boolean(EDITING, "replace-text", correct.replace);
        let list: Vec<String> = correct
            .replacements
            .iter()
            .map(|r| format!("{}\t{}\t{}", u8::from(r.enabled), r.from, r.to))
            .collect();
        // One replacement on each line, which the key file escapes.
        file.set_string(EDITING, "replacements", &list.join("\n"));
    }
}

fn path() -> PathBuf {
    glib::user_config_dir().join("desk").join("preferences.ini")
}

/// Something to call when the preferences change.
type Listener = Box<dyn Fn(&Preferences)>;

struct Store {
    preferences: Preferences,
    /// Whether the last change could not be written: the file is then
    /// older than the preferences, which last until the app closes.
    unwritten: bool,
    listeners: Vec<Listener>,
}

thread_local! {
    static STORE: RefCell<Option<Store>> = const { RefCell::new(None) };
}

fn with_store<T>(f: impl FnOnce(&mut Store) -> T) -> T {
    STORE.with(|store| {
        let mut store = store.borrow_mut();
        let store = store.get_or_insert_with(|| Store {
            preferences: from_file().unwrap_or_default(),
            unwritten: false,
            listeners: Vec::new(),
        });
        f(store)
    })
}

/// The language that every text is checked in, which each paragraph asks.
pub fn spelling_language() -> Option<String> {
    with_store(|s| s.preferences.spelling_language.clone())
}

/// The preferences as they are now.
pub fn get() -> Preferences {
    with_store(|s| s.preferences.clone())
}

/// The names of the instant calculations that show, in the order of
/// [`CALCULATIONS`].
pub fn calculations() -> Vec<String> {
    with_store(|s| s.preferences.calculations.clone())
}

/// Shows an instant calculation, or leaves it out, from now on (NS-0618).
pub fn show_calculation(name: &str, on: bool) {
    change(|p| {
        let shows = |known: &&str| match *known == name {
            true => on,
            false => p.calculations.iter().any(|shown| shown == known),
        };
        p.calculations = CALCULATIONS
            .into_iter()
            .filter(shows)
            .map(str::to_owned)
            .collect();
    });
}

/// Keeps a function among the last ones put in a formula.
pub(crate) fn used_function(name: &str) {
    change(|p| {
        p.recent_functions.retain(|known| known != name);
        p.recent_functions.insert(0, name.to_owned());
        p.recent_functions.truncate(MOST_RECENT_FUNCTIONS);
    });
}

/// Runs a test with other preferences, which leave the file as it is.
#[cfg(test)]
pub(crate) fn with_changed<T>(
    change: impl FnOnce(&mut Preferences),
    test: impl FnOnce() -> T,
) -> T {
    let before = get();
    with_store(|s| change(&mut s.preferences));
    let result = test();
    with_store(|s| s.preferences = before);
    result
}

/// The preferences of the file, or nothing when it cannot be read.
fn from_file() -> Option<Preferences> {
    let file = glib::KeyFile::new();
    file.load_from_file(path(), glib::KeyFileFlags::NONE).ok()?;
    Some(Preferences::read(&file))
}

/// Tells every listener, as when the preferences change.
fn notify(preferences: &Preferences) {
    // The listeners may read the preferences, so they run without the
    // borrow.
    let listeners = with_store(|s| std::mem::take(&mut s.listeners));
    for listener in &listeners {
        listener(preferences);
    }
    with_store(|s| {
        let added = std::mem::replace(&mut s.listeners, listeners);
        s.listeners.extend(added);
    });
}

/// Calls `f` whenever the preferences change.
pub fn connect_changed(f: impl Fn(&Preferences) + 'static) {
    with_store(|s| s.listeners.push(Box::new(f)));
}

/// Changes the preferences with `f`, saves them and tells every listener.
///
/// It starts from the file, as another of the three apps may have changed
/// it since this one read it.
pub(crate) fn change(f: impl FnOnce(&mut Preferences)) {
    let before = get();
    let unwritten = with_store(|s| s.unwritten);
    let kept = from_file()
        .filter(|_| !unwritten)
        .unwrap_or_else(|| before.clone());
    let mut preferences = kept.clone();
    f(&mut preferences);
    if preferences != kept {
        let file = glib::KeyFile::new();
        // Keep what other versions wrote.
        let _ = file.load_from_file(path(), glib::KeyFileFlags::KEEP_COMMENTS);
        preferences.write(&file);
        let path = path();
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let written = file.save_to_file(&path);
        if let Err(error) = &written {
            glib::g_warning!("desk", "Cannot save the preferences: {error}");
        }
        with_store(|s| s.unwritten = written.is_err());
    }
    if preferences != before {
        with_store(|s| s.preferences = preferences.clone());
        notify(&preferences);
    }
}

/// A switch of the preferences.
fn switch(
    title: &str,
    subtitle: &str,
    active: bool,
    f: impl Fn(&mut Preferences, bool) + 'static,
) -> adw::SwitchRow {
    let row = adw::SwitchRow::builder()
        .title(title)
        .active(active)
        .build();
    if !subtitle.is_empty() {
        row.set_subtitle(subtitle);
    }
    row.connect_active_notify(move |row| {
        let active = row.is_active();
        change(|p| f(p, active));
    });
    row
}

/// A row or a page of the Preferences that only some apps have: an app
/// lists them in its profile, and the dialog puts each in its place
/// (B-153 AC-1).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Setting {
    /// For New Documents: the template chooser or a template, for the
    /// templates of Desk Writer.
    NewDocuments,
    /// For New Spreadsheets, for those of Desk Tables.
    NewSpreadsheets,
    /// For New Presentations, for those of Desk Slides.
    NewPresentations,
    /// The font and size of new documents of the Blank templates.
    DefaultFont,
    /// The count at the bottom of the window.
    WordCount,
    /// Tables that push the objects beside and under them aside.
    MoveObjectsAside,
    /// Header names used as labels in formulas, off until C4.
    HeaderNamesAsLabels,
    /// Suggestions while a cell is edited, off until C4.
    CellSuggestions,
    /// Images made smaller to fit on the slide as they are placed.
    ScaleImages,
    /// The slide layouts offered by Add Slide, off until S1.
    SlideLayouts,
    /// The vertical ruler beside the horizontal one.
    VerticalRuler,
    /// The color of the guides of the page templates.
    TemplateGuides,
    /// The color of the invisible characters.
    InvisiblesColor,
    /// Screen View for new documents.
    ScreenView,
    /// The Slideshow page, off until S4.
    Slideshow,
}

/// A group of rows under `title`.
fn group(title: &str) -> adw::PreferencesGroup {
    adw::PreferencesGroup::builder().title(title).build()
}

/// A switch that shows what the mockup draws for a function Desk does
/// not have yet: off, and not to be changed (B-153 AC-7, D-082).
fn later(title: &str, active: bool) -> adw::SwitchRow {
    adw::SwitchRow::builder()
        .title(title)
        .active(active)
        .sensitive(false)
        .build()
}

/// A choice that shows what the mockup draws for a function Desk does not
/// have yet, with the first of `choices` chosen unless `selected` says
/// otherwise: off, and not to be changed (B-153 AC-7, D-082).
fn later_choice(title: &str, choices: &[String], selected: u32) -> adw::ComboRow {
    let row = choice_row(title, choices);
    row.set_selected(selected);
    row.set_sensitive(false);
    row
}

/// A button of a color, kept in the preferences by `set`.
fn color_row(
    title: &str,
    subtitle: &str,
    color: Rgba,
    set: impl Fn(&mut Preferences, Rgba) + 'static,
) -> adw::ActionRow {
    let button = gtk::ColorDialogButton::builder()
        .dialog(&gtk::ColorDialog::new())
        .rgba(&crate::formatting::to_gdk(color))
        .valign(gtk::Align::Center)
        .build();
    button.connect_rgba_notify(move |button| {
        let color = crate::formatting::from_gdk(&button.rgba());
        change(|p| set(p, color));
    });
    let row = adw::ActionRow::builder().title(title).build();
    if !subtitle.is_empty() {
        row.set_subtitle(subtitle);
    }
    row.add_suffix(&button);
    row.set_activatable_widget(Some(&button));
    row
}

/// Shows the Preferences over a window of the app of `profile`: the pages
/// General, Rulers and Auto-Correction of the mockups, with the rows and
/// the pages the profile adds (B-153, D-082).
pub fn show_for(parent: &impl IsA<gtk::Widget>, profile: &crate::Profile) {
    let has = |setting| profile.settings.contains(&setting);
    let current = get();
    let dialog = adw::PreferencesDialog::builder()
        .title(tr("Preferences"))
        .build();
    let format = profile.files.and_then(|o| o.template);
    dialog.add(&general_page(&dialog, &has, &current, format));
    if has(Setting::Slideshow) {
        dialog.add(&slideshow_page());
    }
    dialog.add(&rulers_page(&has, &current));
    dialog.add(&auto_correction_page(&dialog, &current));
    dialog.present(Some(parent));
}

/// General: what new documents start from, editing, comments and the
/// view (`*/81-settings-general`).
fn general_page(
    dialog: &adw::PreferencesDialog,
    has: &dyn Fn(Setting) -> bool,
    current: &Preferences,
    format: Option<TemplateFormat>,
) -> adw::PreferencesPage {
    let page = adw::PreferencesPage::builder()
        .title(tr("General"))
        .icon_name("emblem-system-symbolic")
        .name("general")
        .build();
    for (setting, title) in [
        (Setting::NewDocuments, tr("For New Documents")),
        (Setting::NewSpreadsheets, tr("For New Spreadsheets")),
        (Setting::NewPresentations, tr("For New Presentations")),
    ] {
        if has(setting)
            && let Some(format) = format
        {
            let new = new_documents_group(dialog, &title, format);
            if has(Setting::DefaultFont) {
                new.add(&default_font_row(current));
            }
            page.add(&new);
        }
    }
    let editing = group(&tr("Editing"));
    editing.add(&switch(
        &tr("Show Size and Position When Moving Objects"),
        "",
        current.show_size_and_position,
        |p, on| p.show_size_and_position = on,
    ));
    editing.add(&switch(
        &tr("Curves Default to Bézier"),
        "",
        current.curves_default_to_bezier,
        |p, on| p.curves_default_to_bezier = on,
    ));
    if has(Setting::WordCount) {
        editing.add(&switch(
            &tr("Show Word Count"),
            "",
            current.show_counts,
            |p, on| p.show_counts = on,
        ));
    }
    if has(Setting::HeaderNamesAsLabels) {
        editing.add(&switch(
            &tr("Use Header Names as Labels"),
            "",
            current.header_labels,
            |p, on| p.header_labels = on,
        ));
    }
    if has(Setting::CellSuggestions) {
        editing.add(&switch(
            &tr("Show Suggestions When Editing Cells"),
            "",
            current.cell_suggestions,
            |p, on| p.cell_suggestions = on,
        ));
    }
    if has(Setting::ScaleImages) {
        editing.add(&switch(
            &tr("Scale Placed Images to Fit on Slide"),
            "",
            current.scale_placed_images,
            |p, on| p.scale_placed_images = on,
        ));
    }
    if has(Setting::SlideLayouts) {
        // TODO(B-241): Add Slide offers a blank slide alone.
        editing.add(&later(&tr("Show Slide Layouts When Adding a Slide"), true));
    }
    if has(Setting::MoveObjectsAside) {
        editing.add(&switch(
            &tr("Move Objects Aside as Tables Grow"),
            &tr("Rows and columns added to a table push the objects beside and under it"),
            current.move_objects_aside,
            |p, on| p.move_objects_aside = on,
        ));
    }
    editing.add(&switch(
        &tr("Optimize Movies and Sounds"),
        &tr("Makes them smaller as they are inserted, as phones and tablets play them"),
        current.optimize_media,
        |p, on| p.optimize_media = on,
    ));
    page.add(&editing);
    let comments = author_group();
    comments.add(&comment_size_row(current));
    page.add(&comments);
    let view = group(&tr("View"));
    view.add(&zoom_row(current));
    if has(Setting::InvisiblesColor) {
        view.add(&color_row(
            &tr("Invisibles"),
            "",
            current.invisibles_color,
            |p, color| p.invisibles_color = color,
        ));
    }
    if has(Setting::ScreenView) {
        view.add(&switch(
            &tr("Open New Documents in Screen View"),
            &tr("The text flows to the width of the window, without pages"),
            current.screen_view,
            |p, on| p.screen_view = on,
        ));
    }
    view.add(&switch(
        &tr("Show Document Warnings"),
        &tr("When a document opens with problems"),
        current.show_warnings,
        |p, on| p.show_warnings = on,
    ));
    view.add(&open_links_row(current.open_links));
    view.add(&switch(
        &tr("Include Preview in Document"),
        &tr("A picture of the first page, which file managers show"),
        current.include_preview,
        |p, on| p.include_preview = on,
    ));
    page.add(&view);
    page
}

/// Default Zoom: the zoom of a new window.
fn zoom_row(current: &Preferences) -> adw::ComboRow {
    // Automatic first, then the levels, in percent.
    let zooms: Vec<u32> = std::iter::once(AUTOMATIC_ZOOM)
        .chain(
            crate::geometry::ZOOM_LEVELS
                .iter()
                .map(|z| (z * 100.0).round() as u32),
        )
        .collect();
    let names: Vec<String> = zooms
        .iter()
        .map(|&z| {
            if z == AUTOMATIC_ZOOM {
                tr("Automatic")
            } else {
                crate::geometry::zoom_label(f64::from(z) / 100.0)
            }
        })
        .collect();
    let row = choice_row(&tr("Default Zoom"), &names);
    // A zoom the list lacks, written by hand, shows as 100%, as before.
    let at = |zoom: u32| zooms.iter().position(|&z| z == zoom);
    row.set_selected(at(current.zoom).or_else(|| at(100)).unwrap_or(0) as u32);
    row.connect_selected_notify(move |row| {
        if let Some(&zoom) = zooms.get(row.selected() as usize) {
            change(|p| p.zoom = zoom);
        }
    });
    row
}

/// Text Size: the size of the text of the comments, in the sidebar and
/// on the page (REV-08).
fn comment_size_row(current: &Preferences) -> adw::ComboRow {
    let names: Vec<String> = COMMENT_SIZES
        .iter()
        .map(|size| format!("{size} {}", tr("pt")))
        .collect();
    let row = choice_row(&tr("Text Size"), &names);
    row.set_selected(
        COMMENT_SIZES
            .iter()
            .position(|&size| size == current.comment_size)
            .unwrap_or(0) as u32,
    );
    row.connect_selected_notify(|row| {
        if let Some(&size) = COMMENT_SIZES.get(row.selected() as usize) {
            change(|p| p.comment_size = size);
        }
    });
    row
}

/// A combo row of `choices`.
fn choice_row(title: &str, choices: &[String]) -> adw::ComboRow {
    let names: Vec<&str> = choices.iter().map(String::as_str).collect();
    adw::ComboRow::builder()
        .title(title)
        .model(&gtk::StringList::new(&names))
        .build()
}

/// Slideshow, in Desk Slides: how a presentation plays
/// (`slides/84-settings-slideshow`). Its rows are off until the
/// slideshow reads them.
fn slideshow_page() -> adw::PreferencesPage {
    // TODO(B-242): keep each setting, and let the slideshow read it.
    let page = adw::PreferencesPage::builder()
        .title(tr("Slideshow"))
        .icon_name("media-playback-start-symbolic")
        .name("slideshow")
        .build();
    let playing = group(&tr("Playing"));
    playing.add(&later(&tr("Scale Slideshow to Fit the Display"), true));
    playing.add(&later(&tr("Play Movies and Sounds Across Slides"), true));
    playing.add(&later(
        &tr("Show the Pointer Only on a Link or a Movie"),
        true,
    ));
    playing.add(&later_choice(
        &tr("Pointer"),
        &[tr("Hide When Idle"), tr("Always Show")],
        0,
    ));
    page.add(&playing);
    let exiting = group(&tr("Exiting"));
    exiting.add(&later(&tr("Require a Password to Exit"), false));
    exiting.add(&later(&tr("Exit After the Last Slide"), true));
    page.add(&exiting);
    let presenter = group(&tr("Presenter Display"));
    presenter.add(&later_choice(
        &tr("Show On"),
        &[tr("Second Display"), tr("This Display")],
        0,
    ));
    presenter.add(&later(&tr("Show the Presenter Notes"), true));
    page.add(&presenter);
    page
}

/// Rulers: the units and the alignment guides
/// (`*/82-settings-rulers`).
fn rulers_page(has: &dyn Fn(Setting) -> bool, current: &Preferences) -> adw::PreferencesPage {
    let page = adw::PreferencesPage::builder()
        .title(tr("Rulers"))
        .icon_name("desk-ruler-symbolic")
        .name("rulers")
        .build();
    let units = adw::ComboRow::builder()
        .title(tr("Ruler Units"))
        .model(&gtk::StringList::new(
            &Units::ALL
                .map(Units::name)
                .iter()
                .map(String::as_str)
                .collect::<Vec<_>>(),
        ))
        .selected(
            Units::ALL
                .iter()
                .position(|u| *u == current.units)
                .unwrap_or(0) as u32,
        )
        .build();
    units.connect_selected_notify(|row| {
        let units = Units::ALL
            .get(row.selected() as usize)
            .copied()
            .unwrap_or(Units::Centimeters);
        change(|p| p.units = units);
    });
    let rulers = group(&tr("Units"));
    rulers.add(&units);
    rulers.add(&switch(
        &tr("Show Units as Percentage"),
        "",
        current.percent,
        |p, on| p.percent = on,
    ));
    rulers.add(&switch(
        &tr("Place Origin at Center of Ruler"),
        "",
        current.center_origin,
        |p, on| p.center_origin = on,
    ));
    if has(Setting::VerticalRuler) {
        rulers.add(&switch(
            &tr("Show Vertical Ruler"),
            "",
            current.vertical_ruler,
            |p, on| p.vertical_ruler = on,
        ));
    }
    page.add(&rulers);
    let guides = group(&tr("Alignment Guides"));
    guides.add(&color_row(
        &tr("Color"),
        "",
        current.guide_color,
        |p, color| p.guide_color = color,
    ));
    if has(Setting::TemplateGuides) {
        guides.add(&color_row(
            &tr("Page Template Guides"),
            "",
            current.template_guide_color,
            |p, color| p.template_guide_color = color,
        ));
    }
    guides.add(&switch(
        &tr("Show Guides at Object Center"),
        "",
        current.guides_at_center,
        |p, on| p.guides_at_center = on,
    ));
    guides.add(&switch(
        &tr("Show Guides at Object Edges"),
        "",
        current.guides_at_edges,
        |p, on| p.guides_at_edges = on,
    ));
    guides.add(&switch(
        &tr("Show Guides for Relative Sizing"),
        "",
        current.guides_relative_sizing,
        |p, on| p.guides_relative_sizing = on,
    ));
    guides.add(&switch(
        &tr("Show Guides for Relative Spacing"),
        "",
        current.guides_relative_spacing,
        |p, on| p.guides_relative_spacing = on,
    ));
    page.add(&guides);
    page
}

/// Auto-Correction: spelling, formatting and the replacements
/// (`*/83-settings-auto`).
fn auto_correction_page(
    dialog: &adw::PreferencesDialog,
    current: &Preferences,
) -> adw::PreferencesPage {
    let page = adw::PreferencesPage::builder()
        .title(tr("Auto-Correction"))
        .icon_name("tools-check-spelling-symbolic")
        .name("auto-correction")
        .build();
    let spelling = group(&tr("Spelling"));
    spelling.add(&switch(
        &tr("Correct Spelling Automatically"),
        "",
        current.accept_single_suggestion,
        |p, on| p.accept_single_suggestion = on,
    ));
    spelling.add(&switch(
        &tr("Capitalize Words Automatically"),
        "",
        current.autocorrect.capitalization,
        |p, on| p.autocorrect.capitalization = on,
    ));
    spelling.add(&ignored_words_row(dialog));
    page.add(&spelling);
    let formatting = group(&tr("Formatting"));
    formatting.add(&switch(
        &tr("Use Smart Quotes"),
        "",
        current.smart_quotes,
        |p, on| p.smart_quotes = on,
    ));
    formatting.add(&switch(
        &tr("Use Smart Dashes"),
        "",
        current.smart_dashes,
        |p, on| p.smart_dashes = on,
    ));
    formatting.add(&quotes_row(
        &tr("Double Quotes"),
        &Quotes::DOUBLE,
        current.quotes.double,
        |p, q| p.quotes.double = q,
    ));
    formatting.add(&quotes_row(
        &tr("Single Quotes"),
        &Quotes::SINGLE,
        current.quotes.single,
        |p, q| p.quotes.single = q,
    ));
    formatting.add(&switch(
        &tr("Automatically Detect Lists"),
        "",
        current.automatic_lists,
        |p, on| p.automatic_lists = on,
    ));
    formatting.add(&switch(
        &tr("Make Links of Web Pages and Emails"),
        "",
        current.detect_links,
        |p, on| p.detect_links = on,
    ));
    formatting.add(&switch(
        &tr("Make Links of Phone Numbers"),
        "",
        current.detect_phones,
        |p, on| p.detect_phones = on,
    ));
    formatting.add(&switch(
        &tr("Apply Link Style"),
        "",
        current.link_style,
        |p, on| p.link_style = on,
    ));
    formatting.add(&switch(
        &tr("Superscript Numerical Suffixes"),
        "",
        current.autocorrect.ordinals,
        |p, on| p.autocorrect.ordinals = on,
    ));
    formatting.add(&switch(
        &tr("Format Fractions Automatically"),
        &tr("1/2 becomes ½, where there is such a character"),
        current.autocorrect.fractions,
        |p, on| p.autocorrect.fractions = on,
    ));
    page.add(&formatting);
    let replacement = group(&tr("Replacement"));
    replacement.add(&switch(
        &tr("Symbol and Text Substitution"),
        "",
        current.autocorrect.replace,
        |p, on| p.autocorrect.replace = on,
    ));
    replacement.add(&replacements_row(dialog));
    page.add(&replacement);
    page
}

/// The earlier names of the author once their name changes from `before`
/// to `now`: with `before`, and without `now`, which is theirs again.
pub(crate) fn renamed(former: &[String], before: &str, now: &str) -> Vec<String> {
    let mut out: Vec<String> = former.iter().filter(|n| *n != now).cloned().collect();
    if !before.is_empty() && before != now && !out.iter().any(|n| n == before) {
        out.push(before.to_owned());
    }
    out
}

/// Author: the name that comments and tracked changes are written under,
/// as Settings > General > Author of Pages 15.4 (W150, `pref.author`).
/// Left empty, it is the full name of the user of the computer.
fn author_group() -> adw::PreferencesGroup {
    let row = adw::EntryRow::builder()
        .title(tr("Author"))
        .text(get().author)
        .show_apply_button(true)
        .build();
    // Kept on Return or the apply button, and when the window closes, so
    // that a name typed is not lost, as the other settings take effect at
    // once.
    let keep = |row: &adw::EntryRow| {
        let name = row.text().trim().to_owned();
        if name != get().author {
            // What was written under the name before shows under the
            // new one (B-066).
            let before = crate::comments_page::author();
            change(|p| {
                p.author = name.clone();
                let now = crate::comments_page::author_of(p);
                p.former_authors = renamed(&p.former_authors, &before, &now);
            });
        }
    };
    row.connect_apply(keep);
    row.connect_unmap(keep);
    let group = group(&tr("Comments and Changes"));
    group.add(&row);
    group
}

/// For New Documents, called `title`: whether Ctrl+N shows the template
/// chooser or starts from a template of `format`, and which, as the
/// General settings of Pages, Numbers and Keynote 16.0 have it (W019,
/// DOC-02, SF-13 AC-14, `writer/81-settings-general`).
fn new_documents_group(
    dialog: &adw::PreferencesDialog,
    title: &str,
    format: TemplateFormat,
) -> adw::PreferencesGroup {
    use crate::templates::NewDocuments;
    let now = NewDocuments::of(&format);
    let when = adw::ComboRow::builder()
        .title(tr("When Creating One"))
        .model(&gtk::StringList::new(&[
            &tr("Show the Template Chooser"),
            &tr("Use a Template"),
        ]))
        .selected(u32::from(now != NewDocuments::Chooser))
        .build();
    let template = adw::ActionRow::builder()
        .title(tr("Template"))
        .css_classes(["property"])
        .activatable(true)
        .sensitive(now != NewDocuments::Chooser)
        .build();
    template.add_suffix(&gtk::Image::from_icon_name("go-next-symbolic"));
    // The template that Use a Template takes: the one chosen, or Blank.
    let chosen = Rc::new(RefCell::new(match now {
        NewDocuments::Chooser => NewDocuments::Basic("blank"),
        other => other,
    }));
    let name_of = |choice: &NewDocuments| {
        NewDocuments::choices(&format)
            .into_iter()
            .find(|(c, _)| c == choice)
            .map_or_else(|| tr("Blank"), |(_, name)| name)
    };
    template.set_subtitle(&name_of(&chosen.borrow()));
    when.connect_selected_notify(glib::clone!(
        #[weak]
        template,
        #[strong]
        chosen,
        move |row| {
            let use_template = row.selected() == 1;
            template.set_sensitive(use_template);
            let key = if use_template {
                chosen.borrow().key()
            } else {
                NewDocuments::Chooser.key()
            };
            change(|p| p.set_new_from(format.extension, key));
        }
    ));
    template.connect_activated(glib::clone!(
        #[weak]
        dialog,
        move |row| {
            let list = adw::PreferencesGroup::new();
            let page = subpage(&tr("Template"), &list);
            for (choice, name) in NewDocuments::choices(&format)
                .into_iter()
                .filter(|(c, _)| *c != NewDocuments::Chooser)
            {
                let item = adw::ActionRow::builder()
                    .title(&name)
                    .use_markup(false)
                    .activatable(true)
                    .build();
                if choice == *chosen.borrow() {
                    item.add_suffix(&gtk::Image::from_icon_name("object-select-symbolic"));
                }
                let (row, chosen, dialog) = (row.downgrade(), chosen.clone(), dialog.downgrade());
                item.connect_activated(move |_| {
                    let key = choice.key();
                    change(|p| p.set_new_from(format.extension, key));
                    if let Some(row) = row.upgrade() {
                        row.set_subtitle(&name);
                    }
                    *chosen.borrow_mut() = choice.clone();
                    if let Some(dialog) = dialog.upgrade() {
                        dialog.pop_subpage();
                    }
                });
                list.add(&item);
            }
            dialog.push_subpage(&page);
        }
    ));
    let group = group(title);
    group.add(&when);
    group.add(&template);
    group
}

/// A subpage of the dialog under `title`, with `content` in it.
fn subpage(title: &str, content: &adw::PreferencesGroup) -> adw::NavigationPage {
    let page = adw::PreferencesPage::new();
    page.add(content);
    let view = adw::ToolbarView::new();
    view.add_top_bar(&adw::HeaderBar::new());
    view.set_content(Some(&page));
    adw::NavigationPage::builder()
        .title(title)
        .child(&view)
        .build()
}

/// Default Font: whether new documents of the Blank templates take a font
/// and size of their own, as the General settings of Pages 15.4 have it
/// (PXV-03).
fn default_font_row(current: &Preferences) -> adw::ExpanderRow {
    let expander = adw::ExpanderRow::builder()
        .title(tr("Default Font"))
        .subtitle(tr("Of new documents from the Blank templates"))
        .show_enable_switch(true)
        .enable_expansion(current.set_default_font)
        .build();
    expander.connect_enable_expansion_notify(|row| {
        let on = row.enables_expansion();
        change(|p| p.set_default_font = on);
    });
    let font = gtk::FontDialogButton::builder()
        .dialog(&gtk::FontDialog::new())
        .level(gtk::FontLevel::Family)
        .font_desc(&gtk::pango::FontDescription::from_string(
            &current.default_font,
        ))
        .valign(gtk::Align::Center)
        .build();
    font.connect_font_desc_notify(|button| {
        if let Some(family) = button.font_desc().and_then(|d| d.family()) {
            let family = family.to_string();
            change(|p| p.default_font = family);
        }
    });
    let family = adw::ActionRow::builder().title(tr("Font")).build();
    family.add_suffix(&font);
    family.set_activatable_widget(Some(&font));
    expander.add_row(&family);
    let size = crate::spin_row(&tr("Font Size"), 1.0, 1638.0);
    size.set_digits(1);
    size.set_value(current.default_font_size.to_pt());
    size.connect_value_notify(|row| {
        let value = row.value();
        change(|p| p.default_font_size = desk_model::Length::from_pt(value));
    });
    expander.add_row(&size);
    expander
}

/// What a click on a link to the web does. Until it is chosen, here or
/// at the first such click, the row shows that it is not chosen yet: it
/// showed Ask First, which then could not be chosen (second review of RV
/// batch 5).
fn open_links_row(current: Option<OpenLinks>) -> adw::ComboRow {
    let choices = open_links_choices(current);
    let labels: Vec<String> = choices
        .iter()
        .map(|c| c.map_or_else(|| tr("Choose at the First Link"), OpenLinks::label))
        .collect();
    let row = adw::ComboRow::builder()
        .title(tr("Links to the Web"))
        .subtitle(tr(
            "What a click on a link of a document does. Links to other documents always open",
        ))
        .model(&gtk::StringList::new(
            &labels.iter().map(String::as_str).collect::<Vec<_>>(),
        ))
        .selected(choices.iter().position(|c| *c == current).unwrap_or(0) as u32)
        .build();
    row.connect_selected_notify(move |row| {
        if let Some(choice) = choices.get(row.selected() as usize) {
            change(|p| p.open_links = *choice);
        }
    });
    row
}

/// The choices of the row of links to the web: the three, after "not
/// chosen yet" while that is the preference.
fn open_links_choices(current: Option<OpenLinks>) -> Vec<Option<OpenLinks>> {
    current
        .is_none()
        .then_some(None)
        .into_iter()
        .chain(OpenLinks::ALL.map(Some))
        .collect()
}

/// A list of the quotes that smart quotes can make (PXV-08).
fn quotes_row(
    title: &str,
    choices: &'static [Quotes],
    current: Quotes,
    set: impl Fn(&mut Preferences, Quotes) + 'static,
) -> adw::ComboRow {
    let samples: Vec<String> = choices.iter().map(|q| q.sample()).collect();
    let row = adw::ComboRow::builder()
        .title(title)
        .model(&gtk::StringList::new(
            &samples.iter().map(String::as_str).collect::<Vec<_>>(),
        ))
        .selected(choices.iter().position(|q| *q == current).unwrap_or(0) as u32)
        .build();
    row.connect_selected_notify(move |row| {
        if let Some(quotes) = choices.get(row.selected() as usize) {
            change(|p| set(p, *quotes));
        }
    });
    row
}

/// Replacements: a row that opens the table of replacements on a
/// subpage, each with its own switch, which can be removed, and a row to
/// add one (TXT-07, `*/83-settings-auto`).
fn replacements_row(dialog: &adw::PreferencesDialog) -> adw::ActionRow {
    let row = adw::ActionRow::builder()
        .title(tr("Replacements"))
        .css_classes(["property"])
        .activatable(true)
        .build();
    row.add_suffix(&gtk::Image::from_icon_name("go-next-symbolic"));
    let summary = |row: &adw::ActionRow| {
        let table = get().autocorrect.replacements;
        let mut names: Vec<String> = table
            .iter()
            .take(2)
            .map(|r| format!("{} \u{2192} {}", r.from, r.to))
            .collect();
        if table.len() > 2 {
            names.push("…".into());
        }
        row.set_subtitle(&names.join(", "));
    };
    summary(&row);
    row.connect_activated(glib::clone!(
        #[weak]
        dialog,
        move |row| {
            let list = adw::PreferencesGroup::new();
            let rows = Rc::new(RefCell::new(Vec::new()));
            fill_replacements(&list, &rows);
            let page = subpage(&tr("Replacements"), &list);
            let row = row.downgrade();
            page.connect_hidden(move |_| {
                if let Some(row) = row.upgrade() {
                    summary(&row);
                }
            });
            dialog.push_subpage(&page);
        }
    ));
    row
}

/// Ignored Words: the words that Learn Spelling and Ignore Spelling
/// kept, on a subpage where a word is added or forgotten, as the sheet of
/// Pages 16.0 has them (TXT-10).
fn ignored_words_row(dialog: &adw::PreferencesDialog) -> adw::ActionRow {
    let row = adw::ActionRow::builder()
        .title(tr("Ignored Words"))
        .css_classes(["property"])
        .activatable(true)
        .build();
    row.add_suffix(&gtk::Image::from_icon_name("go-next-symbolic"));
    let count = |row: &adw::ActionRow| {
        let n = crate::spelling::kept().len();
        row.set_subtitle(
            &trn("{n} word", "{n} words", n as u64)
                .replace("{n}", &crate::document_controls::grouped(n)),
        );
    };
    count(&row);
    row.connect_activated(glib::clone!(
        #[weak]
        dialog,
        move |row| {
            let list = adw::PreferencesGroup::new();
            let rows = Rc::new(RefCell::new(Vec::new()));
            fill_ignored_words(&list, &rows);
            let page = subpage(&tr("Ignored Words"), &list);
            let row = row.downgrade();
            page.connect_hidden(move |_| {
                if let Some(row) = row.upgrade() {
                    count(&row);
                }
            });
            dialog.push_subpage(&page);
        }
    ));
    row
}

/// Shows the kept words as they are now, then the row that adds one.
fn fill_ignored_words(list: &adw::PreferencesGroup, rows: &Rc<RefCell<Vec<gtk::Widget>>>) {
    for row in rows.borrow_mut().drain(..) {
        list.remove(&row);
    }
    let again = |list: &adw::PreferencesGroup, rows: &Rc<RefCell<Vec<gtk::Widget>>>| {
        let (list, rows) = (list.downgrade(), Rc::downgrade(rows));
        move || {
            let (list, rows) = (list.clone(), rows.clone());
            glib::idle_add_local_once(move || {
                if let (Some(list), Some(rows)) = (list.upgrade(), rows.upgrade()) {
                    fill_ignored_words(&list, &rows);
                }
            });
            // The open documents mark the word again, or no more.
            notify(&get());
        }
    };
    for word in crate::spelling::kept() {
        let row = adw::ActionRow::builder()
            .title(&word)
            .use_markup(false)
            .build();
        let remove = gtk::Button::builder()
            .icon_name("user-trash-symbolic")
            .tooltip_text(tr("Remove"))
            .valign(gtk::Align::Center)
            .css_classes(["flat"])
            .build();
        crate::formatting::labelled(&remove, &tr("Remove"));
        let refill = again(list, rows);
        remove.connect_clicked(move |_| {
            crate::spelling::forget(&word);
            refill();
        });
        row.add_suffix(&remove);
        list.add(&row);
        rows.borrow_mut().push(row.upcast());
    }
    let add = adw::EntryRow::builder()
        .title(tr("Add a Word"))
        .show_apply_button(true)
        .build();
    let refill = again(list, rows);
    add.connect_apply(move |entry| {
        let word = entry.text();
        let word = word.trim();
        if !word.is_empty() && !word.contains(char::is_whitespace) {
            crate::spelling::learn(word);
            refill();
        }
    });
    list.add(&add);
    rows.borrow_mut().push(add.upcast());
}

/// Shows the replacements as the table has them now, then the row that
/// adds one.
fn fill_replacements(list: &adw::PreferencesGroup, rows: &Rc<RefCell<Vec<gtk::Widget>>>) {
    for row in rows.borrow_mut().drain(..) {
        list.remove(&row);
    }
    let again = |list: &adw::PreferencesGroup, rows: &Rc<RefCell<Vec<gtk::Widget>>>| {
        let (list, rows) = (list.downgrade(), Rc::downgrade(rows));
        move || {
            let (list, rows) = (list.clone(), rows.clone());
            glib::idle_add_local_once(move || {
                if let (Some(list), Some(rows)) = (list.upgrade(), rows.upgrade()) {
                    fill_replacements(&list, &rows);
                }
            });
        }
    };
    for (index, replacement) in get().autocorrect.replacements.iter().enumerate() {
        let row = adw::SwitchRow::builder()
            .title(format!("{} \u{2192} {}", replacement.from, replacement.to))
            .use_markup(false)
            .active(replacement.enabled)
            .build();
        row.connect_active_notify(move |row| {
            let on = row.is_active();
            change(|p| {
                if let Some(r) = p.autocorrect.replacements.get_mut(index) {
                    r.enabled = on;
                }
            });
        });
        let remove = gtk::Button::builder()
            .icon_name("user-trash-symbolic")
            .tooltip_text(tr("Remove"))
            .valign(gtk::Align::Center)
            .css_classes(["flat"])
            .build();
        crate::formatting::labelled(&remove, &tr("Remove"));
        let refill = again(list, rows);
        remove.connect_clicked(move |_| {
            change(|p| {
                if index < p.autocorrect.replacements.len() {
                    p.autocorrect.replacements.remove(index);
                }
            });
            refill();
        });
        row.add_prefix(&remove);
        list.add(&row);
        rows.borrow_mut().push(row.upcast());
    }
    let add = adw::EntryRow::builder()
        .title(tr("Add: text, a space and its replacement"))
        .show_apply_button(true)
        .build();
    let refill = again(list, rows);
    add.connect_apply(move |entry| {
        let text = entry.text();
        if let Some((from, to)) = text.trim().split_once(char::is_whitespace)
            && !to.trim().is_empty()
        {
            let replacement = Replacement::new(from, to.trim());
            change(|p| p.autocorrect.replacements.push(replacement));
            refill();
        }
    });
    list.add(&add);
    rows.borrow_mut().push(add.upcast());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rev_08_the_comments_keep_a_size_of_those_of_pages() {
        let file = glib::KeyFile::new();
        assert_eq!(Preferences::read(&file).comment_size, COMMENT_SIZE);
        file.set_integer(EDITING, "comment-size", 18);
        assert_eq!(Preferences::read(&file).comment_size, 18);
        // A size that Text Size does not offer keeps the default.
        for size in [17, 0, -12, 1000] {
            file.set_integer(EDITING, "comment-size", size);
            assert_eq!(Preferences::read(&file).comment_size, COMMENT_SIZE);
        }
    }

    #[test]
    fn int_07_default_zoom_lists_the_levels_of_iwork() {
        // Automatic of Pages, then the levels of the three apps (NS-0640).
        crate::with_gtk(|| {
            let row = zoom_row(&Preferences {
                zoom: 150,
                ..Preferences::default()
            });
            let model = row.model().unwrap();
            let names: Vec<String> = (0..model.n_items())
                .filter_map(|i| model.item(i).and_downcast::<gtk::StringObject>())
                .map(|name| name.string().replace(['\u{a0}', ' '], ""))
                .collect();
            let levels = ["25", "50", "75", "100", "125", "150", "200", "300", "400"];
            assert_eq!(names[0], "Automatic");
            assert_eq!(names[1..], levels.map(|z| format!("{z}%")));
            assert_eq!(row.selected(), 6);
        });
    }

    #[test]
    fn int_07_automatic_zoom_is_kept() {
        let file = glib::KeyFile::new();
        let automatic = Preferences {
            zoom: AUTOMATIC_ZOOM,
            ..Preferences::default()
        };
        automatic.write(&file);
        assert_eq!(Preferences::read(&file).zoom, AUTOMATIC_ZOOM);
        // A zoom below the smallest is still made the smallest.
        file.set_integer(RULERS, "zoom", 3);
        assert_eq!(Preferences::read(&file).zoom, 10);
    }

    #[test]
    fn fmt_17_a_change_keeps_what_another_app_changed() {
        crate::with_gtk(|| {
            let before = get();
            change(|p| p.percent = !before.percent);
            // Another of the three apps changes the author.
            let file = glib::KeyFile::new();
            file.load_from_file(path(), glib::KeyFileFlags::NONE)
                .unwrap();
            file.set_string(EDITING, "author", "Ana Souza");
            file.save_to_file(path()).unwrap();
            change(|p| p.percent = before.percent);
            assert_eq!(from_file().unwrap().author, "Ana Souza");
            assert_eq!(get().author, "Ana Souza");
            assert_eq!(get().percent, before.percent);
            change(|p| *p = before.clone());
            assert_eq!(from_file().unwrap(), before);
        });
    }

    #[test]
    fn fmt_17_return_adds_a_replacement() {
        crate::with_gtk(|| {
            let before = get();
            let (list, rows) = (adw::PreferencesGroup::new(), Rc::default());
            fill_replacements(&list, &rows);
            let last = rows.borrow().last().cloned();
            let add = last.and_downcast::<adw::EntryRow>().unwrap();
            crate::rows::type_and_return(&add, "gnm GNOME");
            let added = get().autocorrect.replacements.last().cloned().unwrap();
            assert_eq!((&*added.from, &*added.to), ("gnm", "GNOME"));
            change(|p| *p = before);
        });
    }

    #[test]
    fn fmt_17_preferences_go_to_a_key_file_and_back() {
        let preferences = Preferences {
            units: Units::Picas,
            percent: true,
            center_origin: true,
            vertical_ruler: true,
            automatic_lists: false,
            smart_quotes: false,
            smart_dashes: false,
            quotes: QuoteStyle {
                double: Quotes::DOUBLE[4],
                single: Quotes::SINGLE[5],
            },
            check_spelling: false,
            proofread: true,
            spelling_language: Some("pt-BR".into()),
            autocorrect: AutoCorrect {
                ordinals: false,
                fractions: true,
                replacements: vec![
                    Replacement::new("(c)", "©"),
                    Replacement {
                        enabled: false,
                        ..Replacement::new("a b", "tab\there")
                    },
                ],
                ..AutoCorrect::default()
            },
            accept_single_suggestion: true,
            detect_links: false,
            detect_phones: true,
            link_style: false,
            zoom: 150,
            invisibles_color: Rgba {
                r: 200,
                g: 10,
                b: 0,
                a: 128,
            },
            show_counts: false,
            count: "paragraphs".into(),
            show_warnings: false,
            screen_view: true,
            font_favorites: vec!["Liberation Serif".into(), "DejaVu Sans".into()],
            include_preview: false,
            optimize_media: true,
            scale_placed_images: false,
            reduction: Kept {
                images: false,
                trimmed: false,
                format: MovieFormat::Original,
                quality: 2,
            },
            new_documents: BTreeMap::from([
                ("ots".into(), "chooser".into()),
                ("ott".into(), "mine:Carta".into()),
            ]),
            set_default_font: true,
            default_font: "Georgia".into(),
            default_font_size: desk_model::Length::from_pt(13.5),
            guide_color: Rgba::rgb(10, 200, 30),
            template_guide_color: Rgba::rgb(200, 10, 30),
            guides_at_center: false,
            guides_at_edges: true,
            guides_relative_sizing: false,
            guides_relative_spacing: false,
            show_size_and_position: false,
            curves_default_to_bezier: true,
            header_labels: false,
            cell_suggestions: false,
            calculations: vec!["MEDIAN".into(), "GCD".into()],
            recent_functions: vec!["SUM".into(), "IF".into()],
            move_objects_aside: false,
            open_links: Some(OpenLinks::Never),
            author: "Ana Souza".into(),
            former_authors: vec!["Ana".into(), "Silva; Ana".into()],
            comment_size: 22,
        };
        let file = glib::KeyFile::new();
        preferences.write(&file);
        assert_eq!(Preferences::read(&file), preferences);
        // What a file lacks keeps its default.
        let empty = glib::KeyFile::new();
        assert!(!Preferences::read(&empty).percent);
        assert!(Preferences::read(&empty).automatic_lists);
        assert!(Preferences::read(&empty).show_counts);
        assert!(Preferences::read(&empty).show_warnings);
        assert!(!Preferences::read(&empty).screen_view);
        assert!(Preferences::read(&empty).detect_links);
        assert!(Preferences::read(&empty).include_preview);
        assert!(!Preferences::read(&empty).optimize_media);
        assert!(Preferences::read(&empty).scale_placed_images);
        assert!(Preferences::read(&empty).author.is_empty());
        assert!(Preferences::read(&empty).former_authors.is_empty());
        // B-066: a name changed is kept, and taken back it is the
        // current one again.
        let former = renamed(&[], "Ana", "Ana Souza");
        assert_eq!(former, ["Ana"]);
        assert_eq!(renamed(&former, "Ana Souza", "Ana"), ["Ana Souza"]);
        assert_eq!(renamed(&former, "Ana Souza", "Ana Souza"), ["Ana"]);
        assert_eq!(Preferences::read(&empty).zoom, 125);
        assert_eq!(Preferences::read(&empty).invisibles_color, INVISIBLES_COLOR);
        assert_eq!(Preferences::read(&empty).guide_color, GUIDE_COLOR);
        assert!(Preferences::read(&empty).guides_at_center);
        assert!(!Preferences::read(&empty).guides_at_edges);
        assert!(Preferences::read(&empty).guides_relative_sizing);
        assert!(Preferences::read(&empty).guides_relative_spacing);
        assert!(Preferences::read(&empty).show_size_and_position);
        assert!(!Preferences::read(&empty).curves_default_to_bezier);
        assert!(Preferences::read(&empty).header_labels);
        assert!(Preferences::read(&empty).cell_suggestions);
        assert!(Preferences::read(&empty).move_objects_aside);
        assert_eq!(Preferences::read(&empty).open_links, None);
        // Second review of RV batch 5: not chosen yet, the row showed Ask
        // First, which then could not be chosen.
        assert_eq!(open_links_choices(None)[0], None);
        assert_eq!(open_links_choices(None)[1], Some(OpenLinks::Ask));
        assert_eq!(
            open_links_choices(Some(OpenLinks::Ask)),
            OpenLinks::ALL.map(Some).to_vec()
        );
        assert_eq!(
            Preferences::read(&empty).autocorrect,
            AutoCorrect::default()
        );
    }

    #[test]
    fn fmt_17_units_measure_in_points() {
        assert_eq!(Units::Inches.points(), 72.0);
        assert_eq!(Units::Picas.points(), 12.0);
        assert!((Units::Centimeters.points() * 2.54 - 72.0).abs() < 1e-9);
        assert_eq!(Units::of_region("US"), Units::Inches);
        assert_eq!(Units::of_region("BR"), Units::Centimeters);
    }
}

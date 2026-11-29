// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The preferences of the apps, which hold for every document (FMT-17).
//!
//! They live in a key file in the configuration folder of the user,
//! `desk/preferences.ini`, which the three apps share. Every window
//! follows a change at once.

use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;

use adw::prelude::*;
use gtk::glib;

use desk_model::{AutoCorrect, QuoteStyle, Quotes, Replacement, Rgba};

use crate::i18n::tr;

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
    /// Whether straight quotes become curly ones, and two hyphens an em
    /// dash, as they are typed (TXT-06, PXV-08).
    pub smart_quotes: bool,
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
    /// Whether a misspelled word that the dictionary has one suggestion
    /// for is corrected as it is typed (TXT-07).
    pub accept_single_suggestion: bool,
    /// Whether email and web addresses become links as they are typed
    /// (TXT-07, EST-25). As in Pages, it belongs to the computer, not to
    /// the document.
    pub detect_links: bool,
    /// The zoom of a new window, in percent (INT-07): 125, as in Pages.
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
    /// What Ctrl+N starts a document from, as For New Documents of Pages
    /// 15.4 (W019, DOC-02): `chooser`, `blank`, `layout` or `mine:` and
    /// the name of one of My Templates.
    pub new_documents: String,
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
    /// Whether a drag of objects snaps their middles to the middles of the
    /// page and of other objects, with a guide (OBJ-27).
    pub guides_at_center: bool,
    /// Whether a drag of objects snaps their edges to the edges of the
    /// page, its margins and other objects, with a guide (OBJ-27).
    pub guides_at_edges: bool,
    /// Whether a drag of objects shows where they go, how big they get or
    /// how far they turn, next to the pointer (OBJ-23).
    pub show_size_and_position: bool,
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
}

/// The color of invisible characters until it is changed: the blue of
/// Pages, #2E88EB.
pub const INVISIBLES_COLOR: Rgba = Rgba::rgb(46, 136, 235);

/// The color of the alignment guides until it is changed: the yellow of
/// Alignment Guides in the Rulers settings of Pages 15.4, as seen on the
/// owner's Mac on 28 November 2026 (W124); Pages '09 drew them blue.
pub const GUIDE_COLOR: Rgba = Rgba::rgb(232, 203, 72);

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
            quotes: QuoteStyle::default(),
            autocorrect: AutoCorrect::default(),
            check_spelling: true,
            proofread: false,
            accept_single_suggestion: false,
            detect_links: true,
            zoom: 125,
            invisibles_color: INVISIBLES_COLOR,
            show_counts: true,
            count: "words".into(),
            show_warnings: true,
            screen_view: false,
            font_favorites: Vec::new(),
            include_preview: true,
            optimize_media: false,
            // Ctrl+N starts from Blank at once (INT-01, path E).
            new_documents: "blank".into(),
            // What the sheet of Pages 15.4 offers first.
            set_default_font: false,
            default_font: "Helvetica Neue".into(),
            default_font_size: desk_model::Length::from_pt(11.0),
            guide_color: GUIDE_COLOR,
            // As in Pages: at the middles, and not at the edges.
            guides_at_center: true,
            guides_at_edges: false,
            show_size_and_position: true,
            move_objects_aside: true,
            open_links: None,
            author: String::new(),
            former_authors: Vec::new(),
        }
    }
}

const RULERS: &str = "rulers";
const EDITING: &str = "editing";
const WINDOW: &str = "window";
const SAVING: &str = "saving";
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
        out.accept_single_suggestion =
            editing("accept-single-suggestion", out.accept_single_suggestion);
        out.detect_links = editing("detect-links", out.detect_links);
        if let Ok(zoom) = file.integer(RULERS, "zoom") {
            out.zoom = zoom.clamp(10, 1000) as u32;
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
        if let Ok(key) = file.string(WINDOW, "new-documents") {
            out.new_documents = key.to_string();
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
        if let Some(color) = file
            .string(EDITING, "guide-color")
            .ok()
            .and_then(|c| color_from_key(&c))
        {
            out.guide_color = color;
        }
        out.show_size_and_position = editing("show-size-and-position", out.show_size_and_position);
        out.guides_at_center = editing("guides-at-center", out.guides_at_center);
        out.guides_at_edges = editing("guides-at-edges", out.guides_at_edges);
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
        file.set_string(EDITING, "double-quotes", &self.quotes.double.sample());
        file.set_string(EDITING, "single-quotes", &self.quotes.single.sample());
        file.set_boolean(EDITING, "check-spelling", self.check_spelling);
        file.set_boolean(EDITING, "proofread", self.proofread);
        file.set_boolean(
            EDITING,
            "accept-single-suggestion",
            self.accept_single_suggestion,
        );
        file.set_boolean(EDITING, "detect-links", self.detect_links);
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
        file.set_string(WINDOW, "new-documents", &self.new_documents);
        file.set_boolean(EDITING, "set-default-font", self.set_default_font);
        file.set_string(EDITING, "default-font", &self.default_font);
        file.set_double(EDITING, "default-font-size", self.default_font_size.to_pt());
        file.set_string(EDITING, "guide-color", &color_key(self.guide_color));
        file.set_boolean(EDITING, "guides-at-center", self.guides_at_center);
        file.set_boolean(EDITING, "guides-at-edges", self.guides_at_edges);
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
    listeners: Vec<Listener>,
}

thread_local! {
    static STORE: RefCell<Option<Store>> = const { RefCell::new(None) };
}

fn with_store<T>(f: impl FnOnce(&mut Store) -> T) -> T {
    STORE.with(|store| {
        let mut store = store.borrow_mut();
        let store = store.get_or_insert_with(|| {
            let file = glib::KeyFile::new();
            let preferences = if file
                .load_from_file(path(), glib::KeyFileFlags::NONE)
                .is_ok()
            {
                Preferences::read(&file)
            } else {
                Preferences::default()
            };
            Store {
                preferences,
                listeners: Vec::new(),
            }
        });
        f(store)
    })
}

/// The preferences as they are now.
pub fn get() -> Preferences {
    with_store(|s| s.preferences.clone())
}

/// Changes the preferences, saves them and tells every listener.
pub fn set(preferences: Preferences) {
    if get() == preferences {
        return;
    }
    with_store(|s| s.preferences = preferences.clone());
    let file = glib::KeyFile::new();
    // Keep what other versions wrote.
    let _ = file.load_from_file(path(), glib::KeyFileFlags::KEEP_COMMENTS);
    preferences.write(&file);
    let path = path();
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    if let Err(error) = file.save_to_file(&path) {
        glib::g_warning!("desk", "Cannot save the preferences: {error}");
    }
    // The listeners may read the preferences, so they run without the
    // borrow.
    let listeners = with_store(|s| std::mem::take(&mut s.listeners));
    for listener in &listeners {
        listener(&preferences);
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

/// Changes the preferences with `f`.
pub(crate) fn change(f: impl FnOnce(&mut Preferences)) {
    let mut preferences = get();
    f(&mut preferences);
    set(preferences);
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

/// Shows the preferences over a window.
pub fn show(parent: &impl IsA<gtk::Widget>) {
    show_for(parent, false);
}

/// Shows the preferences over a window of Desk Tables, or, when `tables`
/// is false, of Desk Writer and Desk Slides. Desk Tables leaves out what
/// only text documents have: automatic lists, the word count and the
/// color of invisibles (T018, as the Settings of Numbers 15.4 have
/// General, Rulers and Auto-Correction).
pub fn show_for(parent: &impl IsA<gtk::Widget>, tables: bool) {
    let current = get();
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
    let rulers = adw::PreferencesGroup::builder()
        .title(tr("Rulers"))
        .description(tr("For every document"))
        .build();
    rulers.add(&units);
    rulers.add(&switch(
        &tr("Show Units as Percentage"),
        &tr("Rulers count in percentages of the width of the text"),
        current.percent,
        |p, on| p.percent = on,
    ));
    rulers.add(&switch(
        &tr("Place Origin at Center"),
        &tr("Rulers count from the middle of the text"),
        current.center_origin,
        |p, on| p.center_origin = on,
    ));
    rulers.add(&switch(
        &tr("Show Vertical Ruler"),
        &tr("Along with the horizontal ruler"),
        current.vertical_ruler,
        |p, on| p.vertical_ruler = on,
    ));
    let zooms: Vec<String> = crate::geometry::ZOOM_LEVELS
        .iter()
        .map(|z| crate::geometry::zoom_label(*z))
        .collect();
    let zoom = adw::ComboRow::builder()
        .title(tr("Default Zoom"))
        .subtitle(tr("Of new windows"))
        .model(&gtk::StringList::new(
            &zooms.iter().map(String::as_str).collect::<Vec<_>>(),
        ))
        .selected(
            crate::geometry::ZOOM_LEVELS
                .iter()
                .position(|z| (z * 100.0).round() as u32 == current.zoom)
                .unwrap_or(3) as u32,
        )
        .build();
    zoom.connect_selected_notify(|row| {
        if let Some(level) = crate::geometry::ZOOM_LEVELS.get(row.selected() as usize) {
            change(|p| p.zoom = (level * 100.0).round() as u32);
        }
    });
    rulers.add(&zoom);
    let editing = adw::PreferencesGroup::builder()
        .title(tr("Editing"))
        .build();
    editing.add(&switch(
        &tr("Automatically Detect Lists"),
        &tr("“1.”, “a.”, “I.”, “•”, “-” or “*” and a space start a list on Return"),
        current.automatic_lists,
        |p, on| p.automatic_lists = on,
    ));
    if !tables {
        editing.add(&new_documents_row(&current));
        editing.add(&default_font_row(&current));
    }
    let correction = adw::PreferencesGroup::builder()
        .title(tr("Auto-Correction"))
        .description(tr("While typing, in every document"))
        .build();
    correction.add(&switch(
        &tr("Use Smart Quotes and Dashes"),
        &tr("Straight quotes become curly quotes, and two hyphens a dash"),
        current.smart_quotes,
        |p, on| p.smart_quotes = on,
    ));
    correction.add(&quotes_row(
        &tr("Double Quotes"),
        &Quotes::DOUBLE,
        current.quotes.double,
        |p, q| p.quotes.double = q,
    ));
    correction.add(&quotes_row(
        &tr("Single Quotes"),
        &Quotes::SINGLE,
        current.quotes.single,
        |p, q| p.quotes.single = q,
    ));
    correction.add(&switch(
        &tr("Fix Capitalization"),
        &tr("Sentences start with a capital"),
        current.autocorrect.capitalization,
        |p, on| p.autocorrect.capitalization = on,
    ));
    correction.add(&switch(
        &tr("Superscript Numerical Suffixes"),
        &tr("As in 1st and 2nd"),
        current.autocorrect.ordinals,
        |p, on| p.autocorrect.ordinals = on,
    ));
    correction.add(&switch(
        &tr("Format Fractions Automatically"),
        &tr("1/2 becomes ½, where there is such a character"),
        current.autocorrect.fractions,
        |p, on| p.autocorrect.fractions = on,
    ));
    correction.add(&switch(
        &tr("Detect Email and Web Addresses"),
        &tr("They become links as they are typed"),
        current.detect_links,
        |p, on| p.detect_links = on,
    ));
    correction.add(&switch(
        &tr("Use Spelling Suggestion"),
        &tr("A misspelled word with one suggestion is corrected"),
        current.accept_single_suggestion,
        |p, on| p.accept_single_suggestion = on,
    ));
    correction.add(&replacements_row(&current.autocorrect));
    let window = adw::PreferencesGroup::builder().title(tr("Window")).build();
    if !tables {
        window.add(&switch(
            &tr("Show Word and Page Count"),
            &tr("At the bottom of the window"),
            current.show_counts,
            |p, on| p.show_counts = on,
        ));
    }
    window.add(&switch(
        &tr("Show Document Warnings"),
        &tr("When a document opens with problems"),
        current.show_warnings,
        |p, on| p.show_warnings = on,
    ));
    if !tables {
        window.add(&switch(
            &tr("Open New Documents in Screen View"),
            &tr("The text flows to the width of the window, without pages"),
            current.screen_view,
            |p, on| p.screen_view = on,
        ));
    }
    let color = gtk::ColorDialogButton::builder()
        .dialog(&gtk::ColorDialog::new())
        .rgba(&crate::formatting::to_gdk(current.invisibles_color))
        .valign(gtk::Align::Center)
        .build();
    color.connect_rgba_notify(|button| {
        let color = crate::formatting::from_gdk(&button.rgba());
        change(|p| p.invisibles_color = color);
    });
    let invisibles = adw::ActionRow::builder()
        .title(tr("Invisibles Color"))
        .subtitle(tr("Of spaces, tabs and breaks when they are shown"))
        .build();
    invisibles.add_suffix(&color);
    invisibles.set_activatable_widget(Some(&color));
    if !tables {
        window.add(&invisibles);
    }
    window.add(&open_links_row(current.open_links));
    window.add(&switch(
        &tr("Include Preview in Document"),
        &tr("A picture of the first page, which file managers show"),
        current.include_preview,
        |p, on| p.include_preview = on,
    ));
    // As the General pane of Pages lays out its alignment guides.
    let objects = adw::PreferencesGroup::builder()
        .title(tr("Objects"))
        .build();
    let guide_button = gtk::ColorDialogButton::builder()
        .dialog(&gtk::ColorDialog::new())
        .rgba(&crate::formatting::to_gdk(current.guide_color))
        .valign(gtk::Align::Center)
        .build();
    guide_button.connect_rgba_notify(|button| {
        let color = crate::formatting::from_gdk(&button.rgba());
        change(|p| p.guide_color = color);
    });
    let guides = adw::ActionRow::builder()
        .title(tr("Alignment Guides Color"))
        .subtitle(tr("Of the guides that show while objects are dragged"))
        .build();
    guides.add_suffix(&guide_button);
    guides.set_activatable_widget(Some(&guide_button));
    objects.add(&guides);
    objects.add(&switch(
        &tr("Show Guides at Object Center"),
        &tr("A dragged object snaps to the middles of the page and of other objects"),
        current.guides_at_center,
        |p, on| p.guides_at_center = on,
    ));
    objects.add(&switch(
        &tr("Show Guides at Object Edges"),
        &tr("A dragged object snaps to the edges of the page, its margins and other objects"),
        current.guides_at_edges,
        |p, on| p.guides_at_edges = on,
    ));
    objects.add(&switch(
        &tr("Show Size and Position When Moving Objects"),
        &tr("Next to the pointer, while an object is dragged"),
        current.show_size_and_position,
        |p, on| p.show_size_and_position = on,
    ));
    objects.add(&switch(
        &tr("Optimize Movies and Sounds"),
        &tr("Makes them smaller as they are inserted, as phones and tablets play them"),
        current.optimize_media,
        |p, on| p.optimize_media = on,
    ));
    if !tables {
        objects.add(&switch(
            &tr("Move Objects Aside as Tables Grow"),
            &tr("Rows and columns added to a table push the objects beside and under it"),
            current.move_objects_aside,
            |p, on| p.move_objects_aside = on,
        ));
    }
    let page = adw::PreferencesPage::builder()
        .title(tr("General"))
        .icon_name("preferences-system-symbolic")
        .build();
    page.add(&author_group());
    page.add(&rulers);
    if !tables {
        page.add(&editing);
    }
    page.add(&correction);
    page.add(&objects);
    page.add(&window);
    let dialog = adw::PreferencesDialog::builder()
        .title(tr("Preferences"))
        .build();
    dialog.add(&page);
    dialog.present(Some(parent));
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
    let group = adw::PreferencesGroup::builder()
        .title(tr("Comments and Changes"))
        .description(tr("The name used for comments and tracked changes"))
        .build();
    group.add(&row);
    group
}

/// For New Documents: what Ctrl+N starts a document from, the template
/// chooser or a template, as the General settings of Pages 15.4 have it
/// (W019, DOC-02).
fn new_documents_row(current: &Preferences) -> adw::ComboRow {
    use crate::templates::NewDocuments;
    let choices = NewDocuments::choices("ott");
    let now = NewDocuments::from_key(&current.new_documents);
    let names: Vec<&str> = choices.iter().map(|(_, name)| name.as_str()).collect();
    let row = adw::ComboRow::builder()
        .title(tr("For New Documents"))
        .subtitle(tr("What Ctrl+N starts from"))
        .model(&gtk::StringList::new(&names))
        .selected(
            choices
                .iter()
                .position(|(choice, _)| *choice == now)
                .unwrap_or(1) as u32,
        )
        .build();
    row.connect_selected_notify(move |row| {
        if let Some((choice, _)) = choices.get(row.selected() as usize) {
            let key = choice.key();
            change(|p| p.new_documents = key);
        }
    });
    row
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
    let size = adw::SpinRow::with_range(1.0, 1638.0, 1.0);
    size.set_title(&tr("Font Size"));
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

/// The table of replacements: a switch for the table, and each
/// replacement with its own switch, which can be removed, and a row to
/// add one (TXT-07).
fn replacements_row(current: &AutoCorrect) -> adw::ExpanderRow {
    let expander = adw::ExpanderRow::builder()
        .title(tr("Symbol and Text Substitution"))
        .subtitle(tr("Such as “(c)” for “©”, when typed as a word"))
        .show_enable_switch(true)
        .enable_expansion(current.replace)
        .build();
    expander.connect_enable_expansion_notify(|row| {
        let on = row.enables_expansion();
        change(|p| p.autocorrect.replace = on);
    });
    let rows = Rc::new(RefCell::new(Vec::new()));
    fill_replacements(&expander, &rows);
    expander
}

/// Shows the replacements as the table has them now, then the row that
/// adds one.
fn fill_replacements(expander: &adw::ExpanderRow, rows: &Rc<RefCell<Vec<gtk::Widget>>>) {
    for row in rows.borrow_mut().drain(..) {
        expander.remove(&row);
    }
    let again = |expander: &adw::ExpanderRow, rows: &Rc<RefCell<Vec<gtk::Widget>>>| {
        let (expander, rows) = (expander.downgrade(), Rc::downgrade(rows));
        move || {
            let (expander, rows) = (expander.clone(), rows.clone());
            glib::idle_add_local_once(move || {
                if let (Some(expander), Some(rows)) = (expander.upgrade(), rows.upgrade()) {
                    fill_replacements(&expander, &rows);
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
        let refill = again(expander, rows);
        remove.connect_clicked(move |_| {
            change(|p| {
                if index < p.autocorrect.replacements.len() {
                    p.autocorrect.replacements.remove(index);
                }
            });
            refill();
        });
        row.add_prefix(&remove);
        expander.add_row(&row);
        rows.borrow_mut().push(row.upcast());
    }
    let add = adw::EntryRow::builder()
        .title(tr("Add: text, a space and its replacement"))
        .show_apply_button(true)
        .build();
    let refill = again(expander, rows);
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
    expander.add_row(&add);
    rows.borrow_mut().push(add.upcast());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fmt_17_preferences_go_to_a_key_file_and_back() {
        let preferences = Preferences {
            units: Units::Picas,
            percent: true,
            center_origin: true,
            vertical_ruler: true,
            automatic_lists: false,
            smart_quotes: false,
            quotes: QuoteStyle {
                double: Quotes::DOUBLE[4],
                single: Quotes::SINGLE[5],
            },
            check_spelling: false,
            proofread: true,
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
            new_documents: "mine:Carta".into(),
            set_default_font: true,
            default_font: "Georgia".into(),
            default_font_size: desk_model::Length::from_pt(13.5),
            guide_color: Rgba::rgb(10, 200, 30),
            guides_at_center: false,
            guides_at_edges: true,
            show_size_and_position: false,
            move_objects_aside: false,
            open_links: Some(OpenLinks::Never),
            author: "Ana Souza".into(),
            former_authors: vec!["Ana".into(), "Silva; Ana".into()],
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
        assert!(Preferences::read(&empty).show_size_and_position);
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

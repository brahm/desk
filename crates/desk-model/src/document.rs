// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The document, its container and its metadata.

use std::collections::BTreeSet;

use unicode_segmentation::UnicodeSegmentation;

use crate::Picture;
use crate::comment::{Comment, Comments};
use crate::error::ModelError;
use crate::header::HeadersFooters;
use crate::id::{IdAllocator, NodeId};
use crate::link_style::{LINK_STYLE, link_look};
use crate::list::ListStyle;
use crate::note::{Note, NoteSettings, Notes};
use crate::object::{Object, Objects};
use crate::op::Op;
use crate::section::{Columns, Layout, Section, SectionStart};
use crate::style::{ParagraphStyle, Style, StyleFamily, StyleId, Styles};
use crate::text::{Paragraph, Position, TextFlow};
use crate::units::Length;

/// Information about the document (DOC-19).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Metadata {
    /// The title.
    pub title: String,
    /// The author.
    pub author: String,
    /// Comments about the document.
    pub comments: String,
    /// Keywords for searching.
    pub keywords: Vec<String>,
}

/// The zoom of a document window (INT-07, INT-08).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ViewZoom {
    /// A percentage.
    Percent(u16),
    /// The pages fill the width of the window.
    FitWidth,
    /// A whole page shows.
    FitPage,
}

/// How a document shows in its window, which it keeps when it is saved
/// (INT-08, DOC-16). It is not content: two documents that show
/// differently are equal.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ViewSettings {
    /// The zoom.
    pub zoom: ViewZoom,
    /// Whether two pages show side by side.
    pub two_pages: bool,
    /// Whether it shows as an outline (TXT-14).
    pub outline: bool,
    /// What the outline shows, which is also what prints while the
    /// document shows as an outline (TXT-14).
    pub outline_options: OutlineOptions,
    /// How tracked changes show (W148, REV-04).
    pub markup: Markup,
}

/// How the tracked changes of a document show, as View > Comments &
/// Changes of Pages 15.4 has it (W148, REV-04).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Markup {
    /// Text added and deleted shows in the colour of its author, with
    /// change bars in the margin.
    #[default]
    Markup,
    /// The same, without the text deleted.
    WithoutDeletions,
    /// The text as if every change were accepted, without marks.
    Final,
}

impl Markup {
    /// Every view, in the order of the menu.
    pub const ALL: [Self; 3] = [Self::Markup, Self::WithoutDeletions, Self::Final];

    /// Its name in the state of the action and in files.
    pub fn key(self) -> &'static str {
        match self {
            Self::Markup => "markup",
            Self::WithoutDeletions => "without-deletions",
            Self::Final => "final",
        }
    }

    /// The view with a name.
    pub fn from_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|m| m.key() == key)
    }

    /// Whether text deleted shows.
    pub fn shows_deletions(self) -> bool {
        self == Self::Markup
    }
}

/// What the outline of a document shows (TXT-14).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct OutlineOptions {
    /// How many levels of topics show, from 1 to 9, without the text
    /// under them; none for every topic and its text.
    pub levels: Option<u8>,
    /// Whether each paragraph shows only its first line.
    pub first_line: bool,
    /// Whether pictures and other objects show in miniature.
    pub thumbnails: bool,
}

/// Settings of the text of the whole document: whether words are
/// hyphenated and ligatures used at all (TXT-09, FMT-09), and the words
/// that are never hyphenated.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TextSettings {
    /// Whether the paragraphs that allow it are hyphenated. When off, no
    /// word is, whatever its paragraph says.
    pub hyphenation: bool,
    /// Whether text uses ligatures. When off, none is formed, whatever the
    /// text asks for.
    pub ligatures: bool,
    /// The words that are never hyphenated, anywhere in the document
    /// ("Never Hyphenate"), in lower case and in order.
    pub never_hyphenate: std::collections::BTreeSet<String>,
    /// How the space after a paragraph and the space before the next one
    /// make the space between them.
    pub spacing: ParagraphSpacing,
    /// Where the notes go and how they are numbered (EST-13).
    pub notes: NoteSettings,
    /// What tables of contents list (EST-22).
    pub toc: crate::toc::TocSettings,
    /// Whether links do nothing when clicked, so that their text is edited
    /// as any other (EST-25).
    pub links_inactive: bool,
    /// The paragraph styles whose paragraphs a link to a bookmark
    /// suggests, as Manage Bookmark Suggestions of Pages 15.4 chooses
    /// them (W101); none until chosen, for Heading 2 and Heading 3.
    pub bookmark_suggestions: Option<Vec<crate::StyleId>>,
    /// The guides fixed on the pages, which objects snap to (OBJ-28).
    pub guides: Vec<FixedGuide>,
    /// The styles of drop caps, in the order of their menu (PXV-06).
    pub drop_cap_styles: Vec<crate::DropCapStyle>,
    /// The chart styles, in the order of their pictures (W080).
    pub chart_styles: Vec<crate::ChartStyle>,
    /// The custom formats of the cells of tables, in the order of the
    /// Data Format menu (PXV-18, TAB-31).
    pub custom_formats: Vec<crate::table::CustomFormat>,
    /// The colours that authors of comments and changes chose for the
    /// document, by name (W150).
    pub author_colors: Vec<(String, crate::AuthorColor)>,
    /// Whether the changes made to the text are tracked (W148, REV-03).
    pub tracking: Tracking,
    /// Where the data of the merge fields come from, once a source is
    /// chosen (W105, MAL-04).
    pub merge_source: Option<crate::MergeSource>,
    /// The field of the source that fills each merge field of a recipient
    /// whose own name is not the one to look up, as Populate With of
    /// Pages 15.4 chooses it (B-080): the name of the merge field, then
    /// that of the field or column, in the order of the names.
    pub merge_populate: Vec<(String, String)>,
    /// Whether a merge field whose field has no datum takes that of the
    /// closest field, as the work address for the home one:
    /// Substitute closest match of Pages 15.4 (MAL-04, B-080).
    pub merge_closest: bool,
}

/// Whether the changes made to a document are tracked (W148, REV-03).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Tracking {
    /// Changes are made as they are.
    #[default]
    Off,
    /// Each change is kept, with its author and date, until it is
    /// accepted or rejected.
    On,
    /// The changes kept stay, and new ones are made as they are.
    Paused,
}

/// A guide fixed on a page, dragged out of a ruler, that objects snap to
/// (OBJ-28). As in Pages, a guide belongs to the page it was dragged onto.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct FixedGuide {
    /// The page it is on, from 0; none for a guide on every page, as
    /// documents saved before guides had pages have them.
    pub page: Option<u32>,
    /// Whether it runs down the page, at a distance from its left edge,
    /// rather than across it, at a distance from its top.
    pub vertical: bool,
    /// How far it is from the left or the top edge of the paper.
    pub at: Length,
}

impl FixedGuide {
    /// Whether the guide is on a page, counted from 0.
    pub fn is_on(&self, page: usize) -> bool {
        self.page.is_none_or(|p| p as usize == page)
    }
}

/// How the space after a paragraph and the space before the next make the
/// space between them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ParagraphSpacing {
    /// The larger of the two, as in Pages (FMT-15).
    #[default]
    Larger,
    /// The sum of the two, as in LibreOffice and Word.
    Sum,
}

impl Default for TextSettings {
    fn default() -> Self {
        Self {
            hyphenation: true,
            ligatures: true,
            never_hyphenate: std::collections::BTreeSet::new(),
            spacing: ParagraphSpacing::Larger,
            notes: NoteSettings::default(),
            toc: crate::toc::TocSettings::default(),
            links_inactive: false,
            bookmark_suggestions: None,
            guides: Vec::new(),
            drop_cap_styles: crate::DropCapStyle::library().to_vec(),
            chart_styles: crate::ChartStyle::library().to_vec(),
            custom_formats: Vec::new(),
            author_colors: Vec::new(),
            tracking: Tracking::Off,
            merge_source: None,
            merge_populate: Vec::new(),
            merge_closest: true,
        }
    }
}

impl TextSettings {
    /// The field of the source that fills the merge field of a recipient
    /// of a name: the one Populate With chose for it, or its own name
    /// (B-080).
    pub fn populated<'a>(&'a self, name: &'a str) -> &'a str {
        self.merge_populate
            .iter()
            .find(|(field, _)| field == name.trim())
            .map_or(name, |(_, source)| source.as_str())
    }

    /// Whether a word may be hyphenated, by the list of words never
    /// hyphenated.
    pub fn may_hyphenate(&self, word: &str) -> bool {
        self.never_hyphenate.is_empty() || !self.never_hyphenate.contains(&word.to_lowercase())
    }
}

/// The size and margins of the pages (EST-02, EST-03).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PageSetup {
    /// The width of the paper.
    pub width: Length,
    /// The height of the paper.
    pub height: Length,
    /// The top margin.
    pub margin_top: Length,
    /// The bottom margin.
    pub margin_bottom: Length,
    /// The left margin.
    pub margin_left: Length,
    /// The right margin.
    pub margin_right: Length,
    /// Whether pages face each other, as in a book: the left margin is
    /// then the inside one, on the right of left pages (EST-11).
    pub facing_pages: bool,
    /// The first section of the body (EST-16).
    pub section: Section,
    /// The first layout of the body (EST-07, EST-10).
    pub layout: Layout,
    /// Whether pages show their header (EST-01, EST-12).
    pub headers: bool,
    /// Whether pages show their footer (EST-01, EST-12).
    pub footers: bool,
    /// How far the top of the header is from the top of the paper.
    pub header_margin: Length,
    /// How far the bottom of the footer is from the bottom of the paper.
    pub footer_margin: Length,
    /// How many pages a page layout document has (INT-03), or none for a
    /// word processing document. A page layout document has no body text:
    /// its text is in text boxes, and all its objects float on its pages.
    pub layout_pages: Option<u32>,
    /// Whether the text runs from top to bottom, its lines from the right
    /// of the page to the left, as Chinese, Japanese and Korean are
    /// written (W071).
    pub vertical: bool,
}

impl PageSetup {
    /// The margin of the blank templates of Pages: one inch on each side.
    pub const DEFAULT_MARGIN: Length = Length::from_points(72);

    /// The default distance of the header and of the footer from the edge
    /// of the paper: half an inch.
    pub const DEFAULT_HEADER_MARGIN: Length = Length::from_points(36);

    /// The distance of the footer from the bottom of the paper in the
    /// Blank template of Pages: 0.6 inch (EST-01).
    pub const BLANK_FOOTER_MARGIN: Length = Length::from_millipoints(43_200);

    /// A page of the given size with the default margins.
    pub const fn with_size(width: Length, height: Length) -> Self {
        Self {
            width,
            height,
            margin_top: Self::DEFAULT_MARGIN,
            margin_bottom: Self::DEFAULT_MARGIN,
            margin_left: Self::DEFAULT_MARGIN,
            margin_right: Self::DEFAULT_MARGIN,
            facing_pages: false,
            section: Section {
                first_number: None,
                first_page_different: false,
                left_right_different: false,
                start: SectionStart::AnyPage,
                own_margins: false,
                number_format: crate::NumberFormat::Decimal,
                hide_first: false,
            },
            layout: Layout {
                columns: Columns::ONE,
                before: Length::ZERO,
                after: Length::ZERO,
                left: Length::ZERO,
                right: Length::ZERO,
                new_page: false,
                balanced: false,
            },
            headers: true,
            footers: true,
            header_margin: Self::DEFAULT_HEADER_MARGIN,
            footer_margin: Self::DEFAULT_HEADER_MARGIN,
            layout_pages: None,
            vertical: false,
        }
    }

    /// Whether the pages are those of a page layout document (INT-03).
    pub fn is_page_layout(&self) -> bool {
        self.layout_pages.is_some()
    }

    /// A4 in portrait, 210 by 297 mm rounded to whole points as Pages and
    /// macOS keep it: 595 by 842 pt. Where the last line of a page falls
    /// depends on that rounding (INT-02).
    pub const fn a4() -> Self {
        Self::with_size(Length::from_points(595), Length::from_points(842))
    }

    /// US Letter in portrait, 8.5 by 11 inches.
    pub const fn letter() -> Self {
        Self::with_size(Length::from_points(612), Length::from_points(792))
    }

    /// Whether the page is wider than it is tall.
    pub fn is_landscape(&self) -> bool {
        self.width > self.height
    }

    /// The same page turned to the other orientation. The margins turn
    /// with the paper.
    pub fn rotated(&self) -> Self {
        Self {
            width: self.height,
            height: self.width,
            margin_top: self.margin_left,
            margin_bottom: self.margin_right,
            margin_left: self.margin_bottom,
            margin_right: self.margin_top,
            ..*self
        }
    }

    /// Whether the text of the body runs from top to bottom: a page layout
    /// document, whose text is in text boxes, has none (W071).
    pub fn turns_text(&self) -> bool {
        self.vertical && !self.is_page_layout()
    }

    /// The columns of a layout as they stand: those of text that runs from
    /// top to bottom are one below the other, and have one order (PXV-60).
    pub fn columns_of(&self, layout: &Layout) -> Columns {
        if self.turns_text() {
            layout.columns.from_left()
        } else {
            layout.columns
        }
    }

    /// The page that the text is laid out on: the paper itself, or for
    /// vertical text the paper turned a quarter turn counterclockwise, so
    /// that lines laid out from left to right and from top to bottom,
    /// turned back clockwise, run from top to bottom and from right to
    /// left (W071). Its top margin is the right one of the paper.
    pub fn text_frame(&self) -> Self {
        if !self.turns_text() {
            return *self;
        }
        Self {
            width: self.height,
            height: self.width,
            margin_top: self.margin_right,
            margin_bottom: self.margin_left,
            margin_left: self.margin_top,
            margin_right: self.margin_bottom,
            // The inside margin of facing pages is on the left or right of
            // the paper, which the page laid out has at its foot and top:
            // vertical text keeps its margins on every page (B-100).
            facing_pages: false,
            ..*self
        }
    }

    /// The width of the area inside the margins.
    pub fn body_width(&self) -> Length {
        self.width - self.margin_left - self.margin_right
    }

    /// The height of the area inside the margins.
    pub fn body_height(&self) -> Length {
        self.height - self.margin_top - self.margin_bottom
    }
}

impl Default for PageSetup {
    fn default() -> Self {
        Self::a4()
    }
}

/// The text of a word processing document, flowing from page to page
/// (INT-02).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PagedFlow {
    /// The size and margins of the pages.
    pub page: PageSetup,
    /// The body text.
    pub body: TextFlow,
    /// The headers and footers of the first section (EST-12, EST-19).
    pub margins: HeadersFooters,
    /// The headers and footers of the later sections that have their own,
    /// by the paragraph that starts each (EST-16).
    pub section_margins: imbl::OrdMap<NodeId, HeadersFooters>,
    /// What fills the pages of each section that has a background, by
    /// the paragraph that starts it, or none for the first (W098).
    pub backgrounds: imbl::OrdMap<Option<NodeId>, crate::Fill>,
    /// The pages captured to insert again, in the order they were first
    /// captured (EST-20).
    pub captures: imbl::Vector<crate::CapturedPages>,
    /// The page templates of a page layout document, and the template
    /// of each page (W095).
    pub page_templates: crate::PageTemplates,
    /// The footnotes or endnotes (EST-13).
    pub notes: Notes,
    /// The comments on the text (W149).
    pub comments: Comments,
    /// The tracked changes of the text (W148).
    pub changes: crate::Changes,
    /// The objects on the pages, from back to front (OBJ-01).
    pub objects: Objects,
}

/// Where the content of a document lives. Each app has its own container
/// and shares everything inside it: text flows, styles and, later,
/// objects, tables and charts.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Container {
    /// Desk Writer: a paged flow of text, with objects on its pages. Page
    /// layout documents come later in this phase.
    Pages(PagedFlow),
    /// Desk Slides: the slides of a presentation (KAPR-04).
    Slides(crate::Presentation),
    /// Desk Tables: sheets, with their tables, charts and other objects
    /// (NTAB-01).
    Sheets(crate::Sheets),
}

/// Counts of the text of a document or a selection (DOC-20). Pages and
/// lines need the layout, so they are counted there.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Statistics {
    /// Paragraphs, empty ones included.
    pub paragraphs: usize,
    /// Words, by the Unicode word boundaries.
    pub words: usize,
    /// Characters as the user sees them (grapheme clusters).
    pub characters: usize,
    /// Characters that are not white space.
    pub characters_without_spaces: usize,
    /// Sections that the text is in (DOC-20, EST-16).
    pub sections: usize,
    /// Graphics: the objects of the document, floating or in the text, a
    /// group counting once (DOC-20).
    pub graphics: usize,
}

impl Statistics {
    fn add_text(&mut self, text: &str) {
        self.paragraphs += 1;
        self.words += text.unicode_words().count();
        for grapheme in text.graphemes(true) {
            self.characters += 1;
            if !grapheme.chars().all(char::is_whitespace) {
                self.characters_without_spaces += 1;
            }
        }
    }
}

/// A document: metadata, styles and the content in the container of its
/// app.
///
/// Cloning a document is cheap, because the content lives in persistent
/// structures that share their unchanged parts. A clone is a snapshot:
/// layout, saving and versions can work on it in another thread while the
/// editing goes on.
///
/// Every change goes through an [`Op`], so that it can be undone.
#[derive(Clone, Debug)]
pub struct Document {
    ids: IdAllocator,
    metadata: Metadata,
    pub(crate) text_settings: TextSettings,
    view: Option<ViewSettings>,
    /// Whether the document is locked against editing (W027, DOC-17).
    locked: bool,
    pub(crate) styles: Styles,
    pub(crate) object_styles: crate::ObjectStyles,
    pub(crate) table_styles: crate::TableStyles,
    pub(crate) container: Container,
    /// The look of the letters of the cell whose text is the body, in the copy
    /// that edits it: what is typed where nothing is left has it.
    pub(crate) cell_letter: Option<crate::Run>,
}

impl PartialEq for Document {
    /// Two documents are equal when their content is. The identifiers
    /// that a document has yet to hand out are not content.
    fn eq(&self, other: &Self) -> bool {
        self.metadata == other.metadata
            && self.text_settings == other.text_settings
            && self.styles == other.styles
            && self.object_styles == other.object_styles
            && self.table_styles == other.table_styles
            && self.container == other.container
    }
}

impl Eq for Document {}

impl Document {
    /// Makes an empty word processing document, with a default paragraph
    /// style named "Body", one empty paragraph and A4 pages.
    pub fn new_word_processing() -> Self {
        let mut ids = IdAllocator::default();
        let body_style = ids.allocate();
        let first = ids.allocate();
        let object_styles = crate::ObjectStyles::library(|| ids.allocate());
        let table_styles = crate::TableStyles::library(|| ids.allocate());
        Self {
            ids,
            metadata: Metadata::default(),
            // As the Blank template of Pages: words are not hyphenated
            // until the document says so (EST-01).
            text_settings: TextSettings {
                hyphenation: false,
                ..TextSettings::default()
            },
            view: None,
            locked: false,
            styles: Styles::new(ParagraphStyle::new(body_style, "Body")),
            object_styles,
            table_styles,
            container: Container::Pages(PagedFlow {
                // The footer of the Blank template is 0.6 inch from the
                // bottom of the paper, the header half an inch from the top.
                page: PageSetup {
                    footer_margin: PageSetup::BLANK_FOOTER_MARGIN,
                    ..PageSetup::default()
                },
                body: TextFlow::new(Paragraph::new(first, body_style)),
                margins: HeadersFooters::default(),
                section_margins: imbl::OrdMap::new(),
                backgrounds: imbl::OrdMap::new(),
                captures: imbl::Vector::new(),
                page_templates: crate::PageTemplates::default(),
                notes: Notes::default(),
                comments: Comments::default(),
                changes: crate::Changes::default(),
                objects: Objects::default(),
            }),
            cell_letter: None,
        }
    }

    /// Makes an empty page layout document, of one page with no body text
    /// (INT-03).
    pub fn new_page_layout() -> Self {
        let mut document = Self::new_word_processing();
        if let Ok(flow) = document.flow_mut() {
            flow.page.layout_pages = Some(1);
        }
        document
    }

    /// Gives a new document of the Blank templates the paragraph styles
    /// of the Blank template of Pages 15.4, for the user to start from
    /// (MOD-03, W073): Body at 11 points, as there, and Title, Subtitle,
    /// Heading, Heading 2, Heading 3, Caption, Header & Footer and
    /// Footnote, with its sizes, weights and spacing. Each inherits the
    /// font of Body, so that the Default Font of the preferences reaches
    /// them (PXV-03), and a title or a heading is followed by Body. It is
    /// not a step of the history: it is for a document that is just made.
    ///
    /// A spreadsheet and a presentation keep the size of their Body and
    /// have no footnotes, and a presentation, which has no headers either,
    /// has the sizes of text read from across a room (D-186).
    pub fn add_basic_styles(&mut self) {
        use crate::{Capitalization, FontWeight, LineSpacing};
        let body = self.styles.default_paragraph();
        let pages = matches!(self.container, Container::Pages(_));
        let slides = self.is_presentation();
        if pages && let Some(Style::Paragraph(mut style)) = self.styles.get(body).cloned() {
            style.character.font_size = Some(Length::from_pt(11.0));
            // On in the Blank template of Pages 16.0 (D-206).
            style.paragraph.widow_control = Some(true);
            self.styles.insert(Style::Paragraph(style));
        }
        // Name, size in points, and on a slide, bold, and whether Body
        // follows it.
        let basic = [
            ("Title", 30.0, Some(84.0), true, true),
            ("Subtitle", 20.0, Some(54.0), false, true),
            ("Heading", 18.0, Some(48.0), true, true),
            ("Heading 2", 16.0, Some(42.0), true, true),
            ("Heading 3", 14.0, Some(36.0), false, true),
            ("Caption", 10.0, Some(24.0), true, false),
            ("Header & Footer", 12.0, None, false, false),
            ("Footnote", 11.0, None, false, false),
        ];
        for (name, size, on_slide, bold, then_body) in basic {
            let size = match on_slide {
                Some(size) if slides => size,
                None if slides => continue,
                _ if name == "Footnote" && !pages => continue,
                _ => size,
            };
            let mut style = ParagraphStyle::new(self.ids.allocate(), name);
            style.parent = Some(body);
            style.next = then_body.then_some(body);
            style.character.font_size = Some(Length::from_pt(size));
            style.character.weight = bold.then_some(FontWeight::BOLD);
            match name {
                "Heading 3" => {
                    style.paragraph.line_spacing = Some(LineSpacing::Multiple { percent: 120 });
                    style.paragraph.space_before = Some(Length::from_pt(18.0));
                    style.paragraph.space_after = Some(Length::from_pt(2.0));
                }
                "Caption" => style.character.capitalization = Some(Capitalization::AllCaps),
                _ => {}
            }
            self.styles.insert(Style::from(style));
        }
    }

    /// Gives a new document the character styles that a blank document of
    /// Pages 16.0 has (PS-1396): Emphasis, Italic, Link, Red Bold,
    /// Strikethrough, Underline and White. It is not a step of the
    /// history, as [`Document::add_basic_styles`] is not.
    pub fn add_character_styles(&mut self) {
        use crate::{CharAttrs, FontWeight, LineStyle, Rgba};
        let bold = Some(FontWeight::BOLD);
        let line = Some(LineStyle::Single);
        let color = |r, g, b| Some(Rgba::rgb(r, g, b));
        let plain = CharAttrs::default;
        #[rustfmt::skip]
        let ready = [
            ("Emphasis", CharAttrs { weight: bold, ..plain() }),
            ("Italic", CharAttrs { italic: Some(true), ..plain() }),
            (LINK_STYLE, link_look()),
            ("Red Bold", CharAttrs { weight: bold, color: color(192, 28, 40), ..plain() }),
            ("Strikethrough", CharAttrs { strikethrough: line, ..plain() }),
            ("Underline", CharAttrs { underline: line, ..plain() }),
            ("White", CharAttrs { color: color(255, 255, 255), ..plain() }),
        ];
        for (name, character) in ready {
            let mut style = crate::CharacterStyle::new(self.ids.allocate(), name);
            style.character = character;
            self.styles.insert(Style::from(style));
        }
    }

    /// Gives a new document the list styles that a blank document of Pages
    /// 16.0 has (LST-05): Bullet, Big Bullet, Dash, Image, of the picture
    /// given, Numbered, Lettered, Harvard and Note Taking. It is not a
    /// step of the history, as [`Document::add_basic_styles`] is not.
    pub fn add_list_styles(&mut self, picture: Option<&Picture>) {
        let mut id = || self.ids.allocate();
        let mut lists = vec![
            ListStyle::bullet(id(), "Bullet"),
            ListStyle::big_bullet(id(), "Big Bullet"),
            ListStyle::dash(id(), "Dash"),
        ];
        lists.extend(picture.map(|picture| ListStyle::image(id(), "Image", picture)));
        lists.extend([
            ListStyle::numbered(id(), "Numbered"),
            ListStyle::lettered(id(), "Lettered"),
            ListStyle::harvard(id(), "Harvard"),
            ListStyle::note_taking(id(), "Note Taking"),
        ]);
        for list in lists {
            self.styles.insert(Style::List(list));
        }
    }

    /// Returns a new identifier, never used before in this document.
    pub fn new_id(&mut self) -> NodeId {
        self.ids.allocate()
    }

    /// Never hands out an identifier that a copy of the document did.
    pub(crate) fn follow_ids(&mut self, copy: &Document) {
        self.ids.follow(&copy.ids);
    }

    /// The metadata.
    pub fn metadata(&self) -> &Metadata {
        &self.metadata
    }

    /// How the document was shown when it was saved, if it says.
    pub fn view(&self) -> Option<ViewSettings> {
        self.view
    }

    /// Sets how the document shows, to save with it. It is not content,
    /// and has no place in the history.
    pub fn set_view(&mut self, view: Option<ViewSettings>) {
        self.view = view;
    }

    /// Whether the document is locked against editing, until it is
    /// unlocked (W027, DOC-17). It is not content, and has no place in
    /// the history.
    pub fn is_locked(&self) -> bool {
        self.locked
    }

    /// Locks the document against editing, or unlocks it (W027).
    pub fn set_locked(&mut self, locked: bool) {
        self.locked = locked;
    }

    /// Whether a run is text of a tracked deletion (W148).
    pub fn is_deleted(&self, run: &crate::Run) -> bool {
        run.attrs
            .change
            .flatten()
            .and_then(|id| self.changes().get(id))
            .is_some_and(|c| c.kind == crate::ChangeKind::Deletion)
    }

    /// How the tracked changes show (W148, REV-04).
    pub fn markup(&self) -> Markup {
        self.view.map(|v| v.markup).unwrap_or_default()
    }

    /// Sets how the tracked changes show. It is not content, and has no
    /// place in the history.
    pub fn set_markup(&mut self, markup: Markup) {
        match &mut self.view {
            Some(view) => view.markup = markup,
            None if markup != Markup::default() => {
                self.view = Some(ViewSettings {
                    zoom: ViewZoom::Percent(100),
                    two_pages: false,
                    outline: false,
                    outline_options: OutlineOptions::default(),
                    markup,
                });
            }
            None => {}
        }
    }

    /// The settings of the text of the whole document.
    pub fn text_settings(&self) -> &TextSettings {
        &self.text_settings
    }

    /// The styles.
    pub fn styles(&self) -> &Styles {
        &self.styles
    }

    /// Makes the styles resolve formatting as Screen View shows it at a
    /// Text Size of `zoom`, or as the pages do: for the copy of a document
    /// that Screen View lays out (PXV-01).
    pub fn set_screen_styles(&mut self, zoom: Option<f64>) {
        self.styles.set_screen(zoom);
    }

    /// Gives a new document the font and size of the Default Font of the
    /// preferences, as Pages 15.4 does for new documents of its Basic
    /// templates (PXV-03): the default paragraph style takes them, and
    /// every other paragraph style that sets a size keeps it in
    /// proportion. It is not a step of the history: it is for a document
    /// that is just made.
    pub fn set_default_font(&mut self, family: &str, size: Length) {
        let body = self.styles.default_paragraph();
        let before = self
            .styles
            .paragraph(body)
            .and_then(|s| s.character.font_size)
            .unwrap_or(crate::CharFormat::default().font_size);
        let ratio = size.to_pt() / before.to_pt();
        let styles: Vec<Style> = self.styles.iter().cloned().collect();
        for style in styles {
            let Style::Paragraph(mut paragraph) = style else {
                continue;
            };
            if paragraph.id == body {
                paragraph.character.font_family = Some(family.into());
                paragraph.character.font_size = Some(size);
            } else if let Some(own) = paragraph.character.font_size {
                paragraph.character.font_size =
                    Some(Length::from_pt((own.to_pt() * ratio * 2.0).round() / 2.0));
            }
            self.styles.insert(Style::Paragraph(paragraph));
        }
    }

    /// The container.
    pub fn container(&self) -> &Container {
        &self.container
    }

    /// The flow of the pages: those of a document of Desk Writer, or the
    /// pages that the slides of a presentation are drawn on.
    pub(crate) fn flow(&self) -> &PagedFlow {
        // A document of sheets has no pages and no body text: what reads
        // them sees an empty flow, of one empty paragraph and no objects.
        static NO_PAGES: std::sync::LazyLock<PagedFlow> = std::sync::LazyLock::new(|| {
            let id = NodeId::new(u64::MAX).expect("not zero");
            let style = StyleId::new(u64::MAX).expect("not zero");
            PagedFlow {
                page: PageSetup {
                    layout_pages: Some(0),
                    ..PageSetup::default()
                },
                body: TextFlow::new(Paragraph::new(id, style)),
                margins: HeadersFooters::default(),
                section_margins: imbl::OrdMap::new(),
                backgrounds: imbl::OrdMap::new(),
                captures: imbl::Vector::new(),
                page_templates: crate::PageTemplates::default(),
                notes: Notes::default(),
                comments: Comments::default(),
                changes: crate::Changes::default(),
                objects: Objects::default(),
            }
        });
        match &self.container {
            Container::Pages(flow) => flow,
            Container::Slides(presentation) => &presentation.pages,
            Container::Sheets(_) => &NO_PAGES,
        }
    }

    pub(crate) fn flow_mut(&mut self) -> Result<&mut PagedFlow, ModelError> {
        match &mut self.container {
            Container::Pages(flow) => Ok(flow),
            Container::Slides(presentation) => Ok(&mut presentation.pages),
            Container::Sheets(_) => Err(ModelError::NoPages),
        }
    }

    /// The body text.
    pub fn body(&self) -> &TextFlow {
        &self.flow().body
    }

    pub(crate) fn body_mut(&mut self) -> Result<&mut TextFlow, ModelError> {
        Ok(&mut self.flow_mut()?.body)
    }

    /// The page setup.
    pub fn page_setup(&self) -> &PageSetup {
        &self.flow().page
    }

    /// The headers and footers of the first section.
    pub fn headers_footers(&self) -> &HeadersFooters {
        &self.flow().margins
    }

    /// The headers and footers of a section, by the paragraph that starts
    /// it, or of the first section with none. A section that has none yet
    /// has empty ones.
    pub fn section_headers_footers(&self, section: Option<NodeId>) -> &HeadersFooters {
        static EMPTY: std::sync::LazyLock<HeadersFooters> =
            std::sync::LazyLock::new(HeadersFooters::default);
        let flow = self.flow();
        match section {
            None => &flow.margins,
            Some(id) => flow.section_margins.get(&id).unwrap_or(&EMPTY),
        }
    }

    /// What fills the pages of a section, by the paragraph that starts
    /// it, or of the first section with none; none for no fill (W098).
    pub fn section_background(&self, section: Option<NodeId>) -> Option<&crate::Fill> {
        let flow = self.flow();
        flow.backgrounds.get(&section)
    }

    /// The pages captured to insert again, in the order they were first
    /// captured (EST-20).
    pub fn captured_pages(&self) -> &imbl::Vector<crate::CapturedPages> {
        let flow = self.flow();
        &flow.captures
    }

    /// Every section that has a background, the first one as none, with
    /// what fills its pages.
    pub fn section_backgrounds(&self) -> Vec<(Option<NodeId>, &crate::Fill)> {
        let flow = self.flow();
        flow.backgrounds.iter().map(|(id, f)| (*id, f)).collect()
    }

    /// The section that paragraph `index` of the body is in, by the
    /// paragraph that starts it, or none for the first (W098).
    pub fn section_key(&self, index: usize) -> Option<NodeId> {
        let (start, _) = self.section_at(index);
        start.and_then(|i| self.body().get(i)).map(Paragraph::id)
    }

    /// Every section that has headers and footers of its own, the first
    /// one as none, with them.
    pub fn all_headers_footers(&self) -> Vec<(Option<NodeId>, &HeadersFooters)> {
        let flow = self.flow();
        std::iter::once((None, &flow.margins))
            .chain(flow.section_margins.iter().map(|(id, m)| (Some(*id), m)))
            .collect()
    }

    /// Every paragraph of the document: those of the body, of the headers and
    /// the footers, of the notes and of the objects.
    fn every_paragraph(&self) -> impl Iterator<Item = &Paragraph> {
        let margins = self.all_headers_footers().into_iter();
        let objects = self.objects().iter();
        self.body()
            .iter()
            .chain(margins.flat_map(|(_, margins)| margins.paragraphs()))
            .chain(self.notes().paragraphs())
            .chain(objects.flat_map(|object| object.every_paragraph()))
    }

    /// The styles of the paragraphs, the letters and the lists of the
    /// document, for a list of those in use alone (W079).
    pub fn styles_in_use(&self) -> BTreeSet<StyleId> {
        let mut used = BTreeSet::new();
        // Those of the paragraphs that take the list of their style.
        let mut listing = BTreeSet::new();
        for paragraph in self.every_paragraph() {
            used.insert(paragraph.style());
            used.extend(paragraph.runs().filter_map(|run| run.style));
            match paragraph.attrs().list_style {
                Some(own) => used.extend(own),
                None => drop(listing.insert(paragraph.style())),
            }
        }
        let none = crate::ParaAttrs::default();
        let list = |style| self.styles.resolve_paragraph(style, &none).list_style;
        used.extend(listing.into_iter().filter_map(list));
        used.remove(&crate::CELL_STYLE);
        used
    }

    /// The section whose headers and footers the paragraph at an index of
    /// the body shows: the paragraph that starts the nearest section at or
    /// before it with its own, or none for those of the first section
    /// (EST-12, EST-16).
    pub fn headers_section(&self, index: usize) -> Option<NodeId> {
        let body = self.body();
        for i in (0..=index.min(body.len().saturating_sub(1))).rev() {
            let paragraph = body.get(i)?;
            if let Some(Some(start)) = &paragraph.attrs().start
                && let crate::Start::Section(section, _) = &**start
                && section.own_margins
            {
                return Some(paragraph.id());
            }
        }
        None
    }

    /// Whether the body holds a mark of a note.
    pub fn has_note_mark(&self, note: NodeId) -> bool {
        self.body().iter().any(|p| {
            p.runs().any(|r| {
                matches!(
                    r.attrs.field,
                    Some(Some(crate::Field::NoteMark { note: n })) if n == note
                )
            })
        })
    }

    /// The notes.
    pub fn notes(&self) -> &Notes {
        &self.flow().notes
    }

    /// The comments on the text (W149).
    pub fn comments(&self) -> &Comments {
        match &self.container {
            Container::Sheets(sheets) => &sheets.comments,
            _ => &self.flow().comments,
        }
    }

    pub(crate) fn comments_mut(&mut self) -> &mut Comments {
        match &mut self.container {
            Container::Pages(pages) => &mut pages.comments,
            Container::Slides(presentation) => &mut presentation.pages.comments,
            Container::Sheets(sheets) => &mut sheets.comments,
        }
    }

    /// The tracked changes of the text (W148).
    pub fn changes(&self) -> &crate::Changes {
        &self.flow().changes
    }

    /// The pieces of the body that tracked changes cover, in its order
    /// (W148): one for each run of text of one change in a paragraph, with
    /// the break of the paragraph when the change covers it too. Pieces
    /// whose change is not among those of the document are left out.
    pub fn change_spans(&self) -> Vec<crate::ChangeSpan> {
        let mut spans = crate::change::change_spans_in(self.body().iter());
        spans.retain(|s| self.changes().get(s.id).is_some());
        spans
    }

    /// The pieces of every text of the document that tracked changes
    /// cover (W148): those of the body, and then those of each of its
    /// stories, in the order of [`Document::stories`], each with the story
    /// it is in.
    pub fn change_places(&self) -> Vec<(Option<crate::Story>, crate::ChangeSpan)> {
        let mut places: Vec<(Option<crate::Story>, crate::ChangeSpan)> =
            self.change_spans().into_iter().map(|s| (None, s)).collect();
        for story in self.stories() {
            let paragraphs = self.story_paragraphs(story);
            places.extend(
                crate::change::change_spans_in(paragraphs.iter())
                    .into_iter()
                    .filter(|s| self.changes().get(s.id).is_some())
                    .map(|s| (Some(story), s)),
            );
        }
        places
    }

    /// Where each comment of the body is, in the order of the body: the
    /// comment and the positions where the first piece of text it is on
    /// starts and where its last ends. A comment on pieces apart is on
    /// everything between them.
    pub fn comment_ranges(&self) -> Vec<(NodeId, Position, Position)> {
        comment_ranges_in(self.body().iter())
    }

    /// Where every comment of the document is: those of the body, in its
    /// order, and then those of each of its stories, in the order of
    /// [`Document::stories`]. A comment is on one text; a comment
    /// whose text is gone, as that of a note deleted, is not listed.
    pub fn comment_places(&self) -> Vec<crate::CommentPlace> {
        let mut places: Vec<crate::CommentPlace> = Vec::new();
        let mut placed = std::collections::HashSet::new();
        let mut add = |story: Option<crate::Story>, ranges: Vec<(NodeId, Position, Position)>| {
            for (id, start, end) in ranges {
                // A comment is on one text: the first that has it.
                if placed.insert(id) {
                    places.push(crate::CommentPlace {
                        id,
                        story,
                        start,
                        end,
                    });
                }
            }
        };
        add(None, self.comment_ranges());
        for story in self.stories() {
            let paragraphs = self.story_paragraphs(story);
            add(Some(story), comment_ranges_in(paragraphs.iter()));
        }
        places.retain(|p| self.comments().get(p.id).is_some());
        places
    }

    /// The comments on objects, each with the object it is on, from back
    /// to front and in groups after their group (W149). A comment whose
    /// object is gone is not listed.
    pub fn object_comments(&self) -> Vec<(NodeId, NodeId)> {
        fn visit(object: &Object, out: &mut Vec<(NodeId, NodeId)>) {
            for &id in object.comments.ids() {
                if !out.iter().any(|(c, _)| *c == id) {
                    out.push((id, object.id));
                }
            }
            if let crate::ObjectKind::Group(members) = &object.kind {
                for member in members.iter() {
                    visit(member, out);
                }
            }
        }
        let mut out = Vec::new();
        for object in self.objects().iter() {
            visit(object, &mut out);
        }
        out.retain(|(c, _)| self.comments().get(*c).is_some());
        out
    }

    /// The cells of the tables that tracked changes changed (REV-05), in
    /// the order of the objects and then of the cells, row by row.
    pub fn cell_changes(&self) -> Vec<crate::CellChange> {
        let mut out = Vec::new();
        for object in self.objects().iter() {
            if let crate::ObjectKind::Table(table) = &object.kind {
                for ((row, col), id) in table.tracked_cells() {
                    let id = NodeId::new(id.get()).expect("not zero");
                    out.push(crate::CellChange {
                        id,
                        table: object.id,
                        row,
                        col,
                    });
                }
            }
        }
        out.retain(|c| self.changes().get(c.id).is_some());
        out
    }

    /// The comments on cells of tables, table by table as
    /// [`Document::object_comments`] lists objects, and row by row in each
    /// (W149, TAB-27). A comment is on one cell, the first that has it; a
    /// comment that is gone is not listed.
    pub fn cell_comments(&self) -> Vec<crate::CellComment> {
        fn visit(object: &Object, out: &mut Vec<crate::CellComment>) {
            match &object.kind {
                crate::ObjectKind::Table(table) => {
                    for ((row, col), id) in table.comments() {
                        let id = NodeId::new(id.get()).expect("not zero");
                        if !out.iter().any(|c| c.id == id) {
                            out.push(crate::CellComment {
                                id,
                                table: object.id,
                                row,
                                col,
                            });
                        }
                    }
                }
                crate::ObjectKind::Group(members) => {
                    for member in members.iter() {
                        visit(member, out);
                    }
                }
                _ => {}
            }
        }
        let mut out = Vec::new();
        for object in self.objects().iter() {
            visit(object, &mut out);
        }
        out.retain(|c| self.comments().get(c.id).is_some());
        out
    }

    /// The comments on the sheets or the slides themselves (T174, S158),
    /// each with the place of its sheet or slide, in their order and on
    /// each from the top. One whose sheet or slide is gone is not listed.
    pub fn surface_comments(&self) -> Vec<(NodeId, usize)> {
        let ids = (0..).map_while(|i| self.surface_at(i));
        let places: std::collections::HashMap<NodeId, usize> =
            ids.enumerate().map(|(i, id)| (id, i)).collect();
        let mut found: Vec<_> = self
            .comments()
            .iter()
            .filter_map(|c| {
                let on = c.surface?;
                let index = *places.get(&on.id)?;
                Some((index, on.frame.y, on.frame.x, c.id))
            })
            .collect();
        found.sort_unstable();
        found.into_iter().map(|(i, _, _, id)| (id, i)).collect()
    }

    /// The place of a sheet or a slide among those of the document, by
    /// identifier.
    pub fn surface_index(&self, id: NodeId) -> Option<usize> {
        self.sheet_index(id).or_else(|_| self.slide_index(id)).ok()
    }

    /// The identifier of the sheet or the slide at a place; none in a
    /// document that has neither.
    pub fn surface_at(&self, index: usize) -> Option<NodeId> {
        match (self.sheets(), self.slides()) {
            (Some(sheets), _) => sheets.get(index).map(|s| s.id),
            (_, Some(slides)) => slides.get(index).map(|s| s.id),
            _ => None,
        }
    }

    /// The word at a point of the body, which a comment made there is on,
    /// as Pages 15.4 puts a comment made at the cursor: the letters and
    /// digits around it, or the character after it, or before it, when
    /// there are none. None in an empty paragraph.
    pub fn word_at(&self, at: Position) -> Option<(Position, Position)> {
        let paragraph = self.paragraph(at.paragraph).ok()?;
        let text = paragraph.text();
        let mut offset = at.offset.min(text.len());
        while !text.is_char_boundary(offset) {
            offset -= 1;
        }
        let word = |c: char| c.is_alphanumeric();
        let start = text[..offset]
            .char_indices()
            .rev()
            .take_while(|(_, c)| word(*c))
            .last()
            .map_or(offset, |(i, _)| i);
        let end = offset
            + text[offset..]
                .char_indices()
                .find(|(_, c)| !word(*c))
                .map_or(text.len() - offset, |(i, _)| i);
        let (start, end) = if start < end {
            (start, end)
        } else if let Some(c) = text[offset..].chars().next() {
            (offset, offset + c.len_utf8())
        } else {
            let c = text[..offset].chars().next_back()?;
            (offset - c.len_utf8(), offset)
        };
        Some((
            Position::new(at.paragraph, start),
            Position::new(at.paragraph, end),
        ))
    }

    /// Whether some text of the body is under a comment. A comment is
    /// on one text, so one on the body whose text is deleted goes.
    pub fn has_comment_anchor(&self, comment: NodeId) -> bool {
        self.body().iter().any(|p| {
            p.runs().any(|r| {
                r.attrs
                    .comments
                    .as_ref()
                    .is_some_and(|ids| ids.contains(comment))
            })
        })
    }

    /// The objects on the pages, from back to front.
    pub fn objects(&self) -> &Objects {
        match &self.container {
            Container::Sheets(sheets) => &sheets.objects,
            _ => &self.flow().objects,
        }
    }

    fn objects_mut(&mut self) -> Result<&mut Objects, ModelError> {
        match &mut self.container {
            Container::Pages(flow) => Ok(&mut flow.objects),
            Container::Slides(presentation) => Ok(&mut presentation.pages.objects),
            Container::Sheets(sheets) => Ok(&mut sheets.objects),
        }
    }

    /// Checks the styles of an object's text and that none of its
    /// identifiers is in use elsewhere than in `replacing`.
    fn check_object(&self, object: &Object, replacing: Option<&Object>) -> Result<(), ModelError> {
        for paragraph in object.every_paragraph() {
            // That of a cell is in no document (B-317).
            if paragraph.style() != crate::CELL_STYLE {
                self.styles
                    .check_family(paragraph.style(), StyleFamily::Paragraph)?;
            }
            self.check_list_style(paragraph.attrs())?;
            self.check_runs_styles(paragraph.runs())?;
        }
        self.check_anchor(object)?;
        let ids = object.ids();
        let mut seen = std::collections::HashSet::new();
        let kept: std::collections::HashSet<NodeId> = replacing
            .map(Object::ids)
            .unwrap_or_default()
            .into_iter()
            .collect();
        for id in ids {
            let elsewhere =
                !kept.contains(&id) && (self.objects().holds_id(id) || self.body().contains(id));
            if !seen.insert(id) || elsewhere {
                return Err(ModelError::DuplicateId(id));
            }
        }
        Ok(())
    }

    /// A paragraph by identifier.
    pub fn paragraph(&self, id: NodeId) -> Result<&Paragraph, ModelError> {
        self.body()
            .paragraph(id)
            .ok_or(ModelError::UnknownParagraph(id))
    }

    /// The position at the start of the document.
    pub fn start(&self) -> Position {
        let first = self.body().get(0).expect("a flow has a paragraph");
        Position::new(first.id(), 0)
    }

    /// The position at the end of the document.
    pub fn end(&self) -> Position {
        let body = self.body();
        let last = body.get(body.len() - 1).expect("a flow has a paragraph");
        Position::new(last.id(), last.len())
    }

    /// Counts the whole document: the text of its body, and that of its
    /// text boxes and shapes, as Pages counts it (DOC-20).
    pub fn statistics(&self) -> Statistics {
        let mut statistics = Statistics::default();
        for paragraph in self.body().iter() {
            statistics.add_text(&paragraph.text());
        }
        let continued: std::collections::HashSet<NodeId> = self
            .objects()
            .iter()
            .filter_map(|o| o.text_box()?.next)
            .collect();
        for object in self.objects().iter() {
            statistics.graphics += 1;
            // The boxes after the first of linked ones hold no text.
            if continued.contains(&object.id) {
                continue;
            }
            for paragraph in object.paragraphs() {
                statistics.add_text(&paragraph.text());
            }
        }
        statistics.sections = self.sections_between(0, self.body().len().saturating_sub(1));
        statistics
    }

    /// The colors that the document uses, each once, in the order they
    /// first appear: those of its text, of the backgrounds and the rules
    /// of its paragraphs, in the body and then in its objects, and the
    /// fills and lines of its objects. The Colors popover shows them under
    /// the palette, as the scene of window M+ draws it (INT-16, B-019).
    /// Transparent colors are left out, since a swatch would not show them.
    pub fn colors(&self) -> Vec<crate::Rgba> {
        let mut colors = Vec::new();
        let mut add = |color: crate::Rgba| {
            if color.a > 0 && !colors.contains(&color) {
                colors.push(color);
            }
        };
        let styles = self.styles();
        let paragraphs = self
            .body()
            .iter()
            .chain(self.objects().iter().flat_map(Object::paragraphs));
        for paragraph in paragraphs {
            for run in paragraph.runs() {
                let character = styles.resolve_character(paragraph.style(), run.style, &run.attrs);
                add(character.color);
                if let Some(color) = character.background {
                    add(color);
                }
                for (line, color) in [
                    (character.underline, character.underline_color),
                    (character.strikethrough, character.strikethrough_color),
                ] {
                    if let (true, crate::LineColor::Custom(color)) =
                        (line != crate::LineStyle::None, color)
                    {
                        add(color);
                    }
                }
            }
            let format = styles.resolve_paragraph(paragraph.style(), paragraph.attrs());
            if let Some(color) = format.background {
                add(color);
            }
            if format.border.sides.any() {
                add(format.border.color);
            }
        }
        for object in self.objects().iter() {
            object_colors(object, &mut add);
        }
        colors
    }

    /// Counts the text between two positions, such as a selection.
    pub fn statistics_between(
        &self,
        start: Position,
        end: Position,
    ) -> Result<Statistics, ModelError> {
        let mut statistics = Statistics::default();
        for (id, range) in self.paragraph_ranges(start, end)? {
            let text: String = self
                .paragraph(id)?
                .slice(range)?
                .iter()
                .map(|run| run.text())
                .collect();
            statistics.add_text(&text);
        }
        let body = self.body();
        let index = |id| body.index_of(id).ok_or(ModelError::UnknownParagraph(id));
        statistics.sections = self.sections_between(index(start.paragraph)?, index(end.paragraph)?);
        Ok(statistics)
    }

    /// Splits the text between two positions into a range in each
    /// paragraph, in order.
    pub fn paragraph_ranges(
        &self,
        start: Position,
        end: Position,
    ) -> Result<Vec<(NodeId, std::ops::Range<usize>)>, ModelError> {
        let body = self.body();
        let first = body
            .index_of(start.paragraph)
            .ok_or(ModelError::UnknownParagraph(start.paragraph))?;
        let last = body
            .index_of(end.paragraph)
            .ok_or(ModelError::UnknownParagraph(end.paragraph))?;
        if first > last || (first == last && start.offset > end.offset) {
            return Err(ModelError::BackwardRange);
        }
        let mut ranges = Vec::with_capacity(last - first + 1);
        for index in first..=last {
            let paragraph = body.get(index).expect("index is in the flow");
            let a = if index == first { start.offset } else { 0 };
            let b = if index == last {
                end.offset
            } else {
                paragraph.len()
            };
            if !paragraph.is_boundary(a) || !paragraph.is_boundary(b) {
                return Err(ModelError::InvalidRange {
                    paragraph: paragraph.id(),
                    range: a..b,
                });
            }
            ranges.push((paragraph.id(), a..b));
        }
        Ok(ranges)
    }

    fn check_list_style(&self, attrs: &crate::format::ParaAttrs) -> Result<(), ModelError> {
        match attrs.list_style {
            Some(Some(list)) => self.styles.check_family(list, StyleFamily::List),
            _ => Ok(()),
        }
    }

    fn check_runs_styles<'a>(
        &self,
        runs: impl IntoIterator<Item = &'a crate::text::Run>,
    ) -> Result<(), ModelError> {
        for run in runs {
            if let Some(style) = run.style {
                self.styles.check_family(style, StyleFamily::Character)?;
            }
        }
        Ok(())
    }

    /// Applies one operation and returns its inverse: the operation that
    /// undoes it. On error, the document is unchanged.
    pub fn apply(&mut self, op: Op) -> Result<Op, ModelError> {
        match op {
            Op::ReplaceText {
                paragraph,
                range,
                runs,
            } => {
                self.check_runs_styles(&runs)?;
                let inserted = runs.iter().map(|run| run.len()).sum::<usize>();
                let start = range.start;
                let removed = self
                    .body_mut()?
                    .paragraph_mut(paragraph)?
                    .replace(range, runs)?;
                Ok(Op::ReplaceText {
                    paragraph,
                    range: start..start + inserted,
                    runs: removed,
                })
            }
            Op::InsertParagraph { index, paragraph } => {
                self.styles
                    .check_family(paragraph.style(), StyleFamily::Paragraph)?;
                self.check_list_style(paragraph.attrs())?;
                self.check_runs_styles(paragraph.runs())?;
                let id = paragraph.id();
                self.body_mut()?.insert(index, paragraph)?;
                self.ids.observe(id);
                Ok(Op::RemoveParagraph { paragraph: id })
            }
            Op::RemoveParagraph { paragraph } => {
                let (index, paragraph) = self.body_mut()?.remove(paragraph)?;
                Ok(Op::InsertParagraph { index, paragraph })
            }
            Op::SetParagraphFormat {
                paragraph,
                style,
                attrs,
            } => {
                self.styles.check_family(style, StyleFamily::Paragraph)?;
                self.check_list_style(&attrs)?;
                let (style, attrs) = self
                    .body_mut()?
                    .paragraph_mut(paragraph)?
                    .set_format(style, attrs);
                Ok(Op::SetParagraphFormat {
                    paragraph,
                    style,
                    attrs,
                })
            }
            Op::PutStyle { style } => {
                self.styles.check_put(&style)?;
                let id = style.id();
                self.ids.observe(id);
                Ok(match self.styles.insert(style) {
                    Some(old) => Op::PutStyle { style: old },
                    None => Op::RemoveStyle { style: id },
                })
            }
            Op::SetObjectStyles { styles } => {
                for style in styles.iter() {
                    self.ids.observe(style.id);
                }
                let old = std::mem::replace(&mut self.object_styles, styles);
                Ok(Op::SetObjectStyles { styles: old })
            }
            Op::SetTableStyles { styles } => {
                for style in styles.iter() {
                    self.ids.observe(style.id);
                }
                let old = std::mem::replace(&mut self.table_styles, styles);
                Ok(Op::SetTableStyles { styles: old })
            }
            Op::RemoveStyle { style } => {
                if style == self.styles.default_paragraph() {
                    return Err(ModelError::DefaultStyle);
                }
                if self.styles.get(style).is_none() {
                    return Err(ModelError::UnknownStyle(style));
                }
                if self.styles.is_referenced(style)
                    || self.every_paragraph().any(|p| p.uses_style(style))
                    || self.text_settings().toc.uses(style)
                    || self
                        .captured_pages()
                        .iter()
                        .any(|c| c.pages.uses_style(style))
                {
                    return Err(ModelError::StyleInUse(style));
                }
                let old = self.styles.remove(style).expect("the style exists");
                Ok(Op::PutStyle { style: old })
            }
            Op::SetPageSetup { page } => {
                let flow = self.flow_mut()?;
                let old = std::mem::replace(&mut flow.page, page);
                Ok(Op::SetPageSetup { page: old })
            }
            Op::SetHeaderFooter {
                section,
                place,
                paragraphs,
            } => {
                for paragraph in &paragraphs {
                    self.styles
                        .check_family(paragraph.style(), StyleFamily::Paragraph)?;
                    self.check_list_style(paragraph.attrs())?;
                    self.check_runs_styles(paragraph.runs())?;
                }
                for paragraph in &paragraphs {
                    self.ids.observe(paragraph.id());
                }
                let flow = self.flow_mut()?;
                let old = match section {
                    None => flow.margins.replace(place, paragraphs),
                    Some(id) => {
                        let mut margins =
                            flow.section_margins.get(&id).cloned().unwrap_or_default();
                        let old = margins.replace(place, paragraphs);
                        if margins.is_empty() {
                            flow.section_margins.remove(&id);
                        } else {
                            flow.section_margins.insert(id, margins);
                        }
                        old
                    }
                };
                Ok(Op::SetHeaderFooter {
                    section,
                    place,
                    paragraphs: old,
                })
            }
            Op::SetPageTemplates { templates } => {
                let flow = self.flow_mut()?;
                let old = std::mem::replace(&mut flow.page_templates, templates);
                Ok(Op::SetPageTemplates { templates: old })
            }
            Op::SetCapturedPages { captures } => {
                let flow = self.flow_mut()?;
                let old = std::mem::replace(&mut flow.captures, captures);
                Ok(Op::SetCapturedPages { captures: old })
            }
            Op::SetSectionBackground { section, fill } => {
                if let Some(id) = section
                    && !self.body().iter().any(|p| p.id() == id)
                {
                    return Err(ModelError::UnknownParagraph(id));
                }
                let flow = self.flow_mut()?;
                let old = match fill {
                    Some(fill) => flow.backgrounds.insert(section, fill),
                    None => flow.backgrounds.remove(&section),
                };
                Ok(Op::SetSectionBackground { section, fill: old })
            }
            Op::SetNote { id, note } => {
                if let Some(note) = &note {
                    if note.id != id {
                        return Err(ModelError::DuplicateId(id));
                    }
                    for paragraph in note.paragraphs.iter() {
                        self.styles
                            .check_family(paragraph.style(), StyleFamily::Paragraph)?;
                        self.check_list_style(paragraph.attrs())?;
                        self.check_runs_styles(paragraph.runs())?;
                    }
                    self.ids.observe(id);
                    for paragraph in note.paragraphs.iter() {
                        self.ids.observe(paragraph.id());
                    }
                }
                let flow = self.flow_mut()?;
                let old: Option<Note> = flow.notes.replace(id, note);
                Ok(Op::SetNote { id, note: old })
            }
            Op::SetComment { id, comment } => {
                if let Some(comment) = &comment {
                    if comment.id != id {
                        return Err(ModelError::DuplicateId(id));
                    }
                    self.ids.observe(id);
                }
                let old: Option<Comment> = self.comments_mut().replace(id, comment);
                Ok(Op::SetComment { id, comment: old })
            }
            Op::SetChange { id, change } => {
                if let Some(change) = &change {
                    if change.id != id {
                        return Err(ModelError::DuplicateId(id));
                    }
                    self.ids.observe(id);
                }
                let flow = self.flow_mut()?;
                let old = flow.changes.replace(id, change);
                Ok(Op::SetChange { id, change: old })
            }
            Op::InsertObject { index, object } => {
                let len = self.objects().len();
                if index > len {
                    return Err(ModelError::IndexOutOfBounds { index, len });
                }
                self.check_object(&object, None)?;
                for id in object.ids() {
                    self.ids.observe(id);
                }
                let id = object.id;
                let object = crate::references::apart(object);
                self.objects_mut()?.insert(index, object);
                Ok(Op::RemoveObject { object: id })
            }
            Op::RemoveObject { object } => {
                let index = self
                    .objects()
                    .index_of(object)
                    .ok_or(ModelError::UnknownObject(object))?;
                let object = self.objects_mut()?.remove(index);
                Ok(Op::InsertObject { index, object })
            }
            Op::ReplaceObject { object } => {
                let index = self
                    .objects()
                    .index_of(object.id)
                    .ok_or(ModelError::UnknownObject(object.id))?;
                let old = self.objects().get(object.id).cloned();
                self.check_object(&object, old.as_ref())?;
                for id in object.ids() {
                    self.ids.observe(id);
                }
                let old = self.objects_mut()?.set(index, object);
                Ok(Op::ReplaceObject { object: old })
            }
            Op::SetMetadata { metadata } => {
                let old = std::mem::replace(&mut self.metadata, metadata);
                Ok(Op::SetMetadata { metadata: old })
            }
            Op::SetTextSettings { settings } => {
                let old = std::mem::replace(&mut self.text_settings, settings);
                Ok(Op::SetTextSettings { settings: old })
            }
            Op::InsertSheet { index, sheet } => {
                let len = self.sheets().ok_or(ModelError::NotASpreadsheet)?.len();
                if index > len {
                    return Err(ModelError::IndexOutOfBounds { index, len });
                }
                if self.sheet_index(sheet.id).is_ok() {
                    return Err(ModelError::DuplicateId(sheet.id));
                }
                self.check_sheet(&sheet)?;
                self.ids.observe(sheet.id);
                let id = sheet.id;
                self.sheets_mut()?.insert(index, sheet);
                Ok(Op::RemoveSheet { sheet: id })
            }
            Op::RemoveSheet { sheet } => {
                let index = self.sheet_index(sheet)?;
                if self.sheets().map_or(0, imbl::Vector::len) == 1 {
                    return Err(ModelError::LastSheet);
                }
                if !self.sheet_objects(sheet).is_empty() {
                    return Err(ModelError::SheetNotEmpty(sheet));
                }
                let sheet = self.sheets_mut()?.remove(index);
                Ok(Op::InsertSheet { index, sheet })
            }
            Op::ReplaceSheet { sheet } => {
                let index = self.sheet_index(sheet.id)?;
                self.check_sheet(&sheet)?;
                let old = self.sheets_mut()?.set(index, sheet);
                Ok(Op::ReplaceSheet { sheet: old })
            }
            Op::MoveSheet { sheet, to } => {
                let from = self.sheet_index(sheet)?;
                let len = self.sheets().map_or(0, imbl::Vector::len);
                if to >= len {
                    return Err(ModelError::IndexOutOfBounds { index: to, len });
                }
                let sheets = self.sheets_mut()?;
                let moved = sheets.remove(from);
                sheets.insert(to, moved);
                Ok(Op::MoveSheet { sheet, to: from })
            }
            Op::InsertSlide { index, slide } => {
                let len = self.slides().ok_or(ModelError::NotAPresentation)?.len();
                if index > len {
                    return Err(ModelError::IndexOutOfBounds { index, len });
                }
                if self
                    .slides()
                    .is_some_and(|s| s.iter().any(|s| s.id == slide.id))
                {
                    return Err(ModelError::DuplicateId(slide.id));
                }
                self.ids.observe(slide.id);
                let id = slide.id;
                self.slides_mut()?.insert(index, slide);
                Ok(Op::RemoveSlide { slide: id })
            }
            Op::RemoveSlide { slide } => {
                let index = self.slide_index(slide)?;
                let slide = self.slides_mut()?.remove(index);
                Ok(Op::InsertSlide { index, slide })
            }
            Op::ReplaceSlide { slide } => {
                let index = self.slide_index(slide.id)?;
                let old = self.slides_mut()?.set(index, slide);
                Ok(Op::ReplaceSlide { slide: old })
            }
        }
    }

    /// The paragraph style of a new paragraph that Return starts at the
    /// end of a paragraph with this style.
    pub(crate) fn next_style(&self, style: StyleId) -> StyleId {
        self.styles
            .paragraph(style)
            .and_then(|s| s.next)
            .unwrap_or(style)
    }

    /// Adds a style or replaces the style with the same identifier,
    /// without undo. For building documents, as readers of files do.
    pub fn put_style(&mut self, style: impl Into<Style>) -> Result<(), ModelError> {
        self.apply(Op::PutStyle {
            style: style.into(),
        })
        .map(drop)
    }
}

impl Default for Document {
    fn default() -> Self {
        Self::new_word_processing()
    }
}

/// Adds the colors of the fill and the line of an object, and of the
/// objects of a group, to the colors of a document.
fn object_colors(object: &Object, add: &mut impl FnMut(crate::Rgba)) {
    use crate::Fill;
    use crate::object::ObjectKind;
    match &object.style.fill {
        Some(Fill::Color(color)) => add(*color),
        Some(Fill::Gradient { from, to, .. }) => {
            add(*from);
            add(*to);
        }
        Some(Fill::Advanced(gradient)) => {
            for stop in &gradient.stops {
                add(stop.color);
            }
        }
        Some(Fill::Image {
            tint: Some(tint), ..
        }) => add(*tint),
        Some(Fill::Image { .. }) | None => {}
    }
    if let Some(stroke) = &object.style.stroke {
        add(stroke.color);
    }
    if let ObjectKind::Group(objects) = &object.kind {
        for object in objects.iter() {
            object_colors(object, add);
        }
    }
}

/// Where each comment of some paragraphs is, in their order: the
/// comment and the positions where the first piece of text it is on
/// starts and where its last ends.
fn comment_ranges_in<'a>(
    paragraphs: impl Iterator<Item = &'a Paragraph>,
) -> Vec<(NodeId, Position, Position)> {
    let mut ranges: Vec<(NodeId, Position, Position)> = Vec::new();
    for paragraph in paragraphs {
        let mut offset = 0;
        for run in paragraph.runs() {
            let end = offset + run.len();
            if let Some(ids) = &run.attrs.comments {
                for &id in ids.ids() {
                    let to = Position::new(paragraph.id(), end);
                    match ranges.iter_mut().find(|(c, _, _)| *c == id) {
                        Some(range) => range.2 = to,
                        None => ranges.push((id, Position::new(paragraph.id(), offset), to)),
                    }
                }
            }
            offset = end;
        }
    }
    ranges
}

#[cfg(test)]
mod basic_styles_tests {
    use super::*;
    use crate::outline::heading_level;

    /// The size and weight that a style prints with.
    fn printed(document: &Document, name: &str) -> (f64, crate::FontWeight) {
        let styles = document.styles();
        let id = styles.by_name(StyleFamily::Paragraph, name).unwrap().id();
        let format = styles.printed_character(id);
        (format.font_size.to_pt(), format.weight)
    }

    #[test]
    fn mod_03_a_blank_document_starts_with_basic_styles() {
        let mut document = Document::new_word_processing();
        assert_eq!(document.styles().len(), 1);
        document.add_basic_styles();
        let styles = document.styles();
        let body = styles.default_paragraph();
        let names: Vec<_> = styles.iter().map(|s| s.name().to_owned()).collect();
        assert_eq!(
            names,
            [
                "Body",
                "Title",
                "Subtitle",
                "Heading",
                "Heading 2",
                "Heading 3",
                "Caption",
                "Header & Footer",
                "Footnote"
            ]
        );
        // As the Blank template of Pages 15.4 prints them.
        use crate::FontWeight as W;
        for (name, size, weight) in [
            ("Body", 11.0, W::NORMAL),
            ("Title", 30.0, W::BOLD),
            ("Subtitle", 20.0, W::NORMAL),
            ("Heading", 18.0, W::BOLD),
            ("Heading 2", 16.0, W::BOLD),
            ("Heading 3", 14.0, W::NORMAL),
            ("Caption", 10.0, W::BOLD),
            ("Header & Footer", 12.0, W::NORMAL),
            ("Footnote", 11.0, W::NORMAL),
        ] {
            assert_eq!(printed(&document, name), (size, weight), "{name}");
        }
        for style in styles.iter().filter(|s| s.id() != body) {
            let paragraph = styles.paragraph(style.id()).unwrap();
            // Each takes the font of Body.
            assert_eq!(paragraph.parent, Some(body));
            assert_eq!(paragraph.character.font_family, None);
            // A title or a heading is followed by Body.
            let titled =
                matches!(style.name(), "Title" | "Subtitle") || style.name().starts_with("Heading");
            assert_eq!(paragraph.next.is_some(), titled, "{}", style.name());
        }
        // The headings are the first three levels of the outline.
        assert_eq!(heading_level("Heading"), Some(1));
        // New identifiers never meet those of the styles.
        let next = document.new_id();
        assert!(document.styles().get(next).is_none());
    }

    /// D-186 (T139, S081): a sheet and a slide start with the styles that
    /// they have a use for, in sizes of their own.
    #[test]
    fn t139_s081_a_sheet_and_a_slide_start_with_basic_styles() {
        let started = |mut document: Document| {
            let body = document.styles().default_paragraph();
            let before = document.styles().printed_character(body).font_size;
            document.add_basic_styles();
            assert_eq!(
                document.styles().printed_character(body).font_size,
                before,
                "Body keeps its size"
            );
            document
        };
        let names = |document: &Document| -> Vec<String> {
            let styles = document.styles().iter();
            styles.skip(1).map(|s| s.name().to_owned()).collect()
        };
        let sheet = started(Document::new_spreadsheet("Sheet", "Table"));
        let headings = [
            "Title",
            "Subtitle",
            "Heading",
            "Heading 2",
            "Heading 3",
            "Caption",
        ];
        assert_eq!(names(&sheet)[..6], headings);
        assert_eq!(names(&sheet)[6..], ["Header & Footer"]);
        assert_eq!(printed(&sheet, "Title").0, 30.0);
        let slide = started(Document::new_presentation());
        assert_eq!(names(&slide), headings);
        assert_eq!(printed(&slide, "Title").0, 84.0);
        assert_eq!(printed(&slide, "Caption").0, 24.0);
    }

    /// PS-1396 (T139, S082): the character styles of a new document, each
    /// with what its name says and nothing else.
    #[test]
    fn t139_s082_a_new_document_has_the_ready_character_styles() {
        let mut document = Document::new_word_processing();
        document.add_character_styles();
        let styles = document.styles();
        let look = |name: &str| {
            let style = styles.by_name(StyleFamily::Character, name).expect(name);
            styles.resolve_character(
                styles.default_paragraph(),
                Some(style.id()),
                &crate::CharAttrs::default(),
            )
        };
        let plain = look("Italic");
        assert!(plain.italic && !plain.weight.is_bold());
        assert!(look("Emphasis").weight.is_bold() && !look("Emphasis").italic);
        assert_eq!(look("Link").underline, crate::LineStyle::Single);
        assert_eq!(look("Underline").color, plain.color);
        assert_eq!(
            look("Strikethrough").strikethrough,
            crate::LineStyle::Single
        );
        assert!(look("Red Bold").weight.is_bold() && look("Red Bold").color != plain.color);
        assert_eq!(look("White").color, crate::Rgba::WHITE);
        assert_eq!(styles.len(), 8);
    }

    #[test]
    fn mod_03_the_default_font_reaches_the_basic_styles() {
        let mut document = Document::new_word_processing();
        document.add_basic_styles();
        document.set_default_font("Cantarell", Length::from_pt(12.0));
        let styles = document.styles();
        let title = styles
            .by_name(StyleFamily::Paragraph, "Title")
            .unwrap()
            .id();
        let format = styles.printed_character(title);
        assert_eq!(&*format.font_family, "Cantarell");
        // 30 pt of 11 pt become 32.5 pt of 12 pt, to the half point.
        assert_eq!(format.font_size, Length::from_pt(32.5));
    }
}

#[cfg(test)]
mod default_font_tests {
    use super::*;

    #[test]
    fn pxv_03_a_new_document_takes_the_default_font() {
        let mut document = Document::new_word_processing();
        let title = document.new_id();
        let mut style = ParagraphStyle::new(title, "Title");
        style.character.font_size = Some(Length::from_pt(24.0));
        document.styles.insert(Style::from(style));
        document.set_default_font("Helvetica Neue", Length::from_pt(11.0));
        // The other styles keep their size in proportion: 24 pt of 12 pt
        // become 22 pt of 11 pt.
        let title = document.styles().paragraph(title).unwrap();
        assert_eq!(title.character.font_size, Some(Length::from_pt(22.0)));
        assert_eq!(title.character.font_family, None);
        let body = document
            .styles()
            .paragraph(document.styles().default_paragraph())
            .unwrap();
        assert_eq!(
            body.character.font_family.as_deref(),
            Some("Helvetica Neue")
        );
        assert_eq!(body.character.font_size, Some(Length::from_pt(11.0)));
    }
}

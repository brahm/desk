// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: MPL-2.0

//! A text document (ODT) as typed values, close to the XML.
//!
//! This covers what Desk reads and writes so far: paragraphs and spans of
//! text, paragraph and text styles with their properties, the page layout
//! and the document information. What else a file holds is dropped when
//! it is read: lists and tables are read as their paragraphs, and frames,
//! notes and fields are left out.

use crate::units::{Color, Length};

/// The line break inside a paragraph, which `text:line-break` holds. It is
/// U+2028 LINE SEPARATOR, as in the Desk model.
pub const LINE_BREAK: char = '\u{2028}';

/// The master page that a document starts in, unless it says another.
pub(crate) const STANDARD: &str = "Standard";

/// A text document.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TextDocument {
    /// The document information, from `meta.xml`.
    pub meta: Meta,
    /// The defaults of every paragraph style (`style:default-style`).
    pub default_style: Properties,
    /// The common styles, which the user sees by name.
    pub styles: Vec<Style>,
    /// The automatic styles, which hold the formatting set directly on
    /// paragraphs and text.
    pub automatic_styles: Vec<Style>,
    /// The automatic data styles, which the styles of cells name.
    pub data_styles: Vec<crate::DataStyle>,
    /// The automatic data styles of `styles.xml`, which the styles of cells
    /// there name.
    pub master_data_styles: Vec<crate::DataStyle>,
    /// The common data styles, which other programs write and Desk only
    /// reads.
    pub common_data_styles: Vec<crate::DataStyle>,
    /// The size and margins of the pages.
    pub page_layout: PageLayout,
    /// The paragraphs of the body.
    pub body: Vec<Paragraph>,
    /// The `TabsRelativeToIndent` setting of `settings.xml`: whether the
    /// positions of tab stops are measured from the indent of the
    /// paragraph. LibreOffice takes it as set when it is missing.
    pub tabs_relative_to_indent: Option<bool>,
    /// The `LoadReadonly` setting of `settings.xml`: whether the document
    /// opens locked against editing (W027), as LibreOffice opens it
    /// read-only.
    pub load_readonly: Option<bool>,
    /// The function keys that apply styles, which Desk keeps in
    /// `settings.xml` because ODF has no attribute for them.
    pub style_shortcuts: Vec<StyleShortcut>,
    /// The common list styles (`text:list-style` in `office:styles`).
    pub list_styles: Vec<ListStyle>,
    /// The table templates of `office:styles`, which hold the table
    /// styles of the document; their cell styles are among `styles`.
    pub table_templates: Vec<crate::table::TableTemplate>,
    /// The automatic list styles, which other programs write for lists
    /// formatted directly.
    pub automatic_list_styles: Vec<ListStyle>,
    /// The settings of the text that Desk keeps in `settings.xml`.
    pub text_settings: TextSettings,
    /// How the document showed when it was saved, from the view settings
    /// of `settings.xml`.
    pub view: ViewSettings,
    /// The pictures of the package that the document links to, by path,
    /// as `Pictures/bullet1.png`, with their bytes, which
    /// the document made of it shares.
    pub pictures: Vec<(String, std::sync::Arc<[u8]>)>,
    /// The charts of the package that the document's objects link to, by
    /// the path of their folder, as `./Object 1`.
    pub charts: Vec<(String, crate::chart::ChartDocument)>,
    /// The formulas of the package that the document's objects link to,
    /// by the folder of each, as `./Object 2`: their MathML, as
    /// [`crate::read_formula`] gives it (W104).
    pub formulas: Vec<(String, String)>,
    /// The pages captured to insert again (EST-20), each a text document
    /// of its own in the package, at `Desk/Captures/n.odt`, whose title
    /// is their name.
    pub captures: Vec<Vec<u8>>,
    /// The section styles, common and automatic, which the sections of
    /// the body name.
    pub section_styles: Vec<SectionStyle>,
    /// The headers and footers of the master page.
    pub master: MasterPage,
    /// Its name, when it is not "Standard".
    pub master_name: Option<String>,
    /// The other master pages, by name, with the same page layout: the
    /// headers and footers of later sections.
    pub masters: Vec<(String, MasterPage)>,
    /// The automatic styles of `styles.xml`, which the paragraphs of the
    /// headers and footers name.
    pub master_styles: Vec<Style>,
    /// The automatic list styles of `styles.xml`, which those paragraphs
    /// name.
    pub master_list_styles: Vec<ListStyle>,
    /// What the tables of contents list (`text:table-of-content-source`),
    /// level by level: those of the first table, written in each.
    pub toc_levels: Vec<TocLevel>,
    /// How footnotes and endnotes are numbered and where they go
    /// (`text:notes-configuration`), as other apps read them.
    pub notes_configuration: Vec<NotesConfiguration>,
    /// The drawing objects outside any paragraph, as those anchored to
    /// pages, written before the first paragraph.
    pub page_objects: Vec<crate::draw::DrawObject>,
    /// The sheets of a spreadsheet (ODS), in order, which its body holds
    /// in place of text; none for a text document.
    pub sheets: Option<Vec<crate::sheet::SheetBody>>,
    /// The named ranges of a spreadsheet, of its
    /// `table:named-expressions`.
    pub named_ranges: Vec<crate::sheet::NamedRange>,
    /// What the cells of a spreadsheet can take, of its
    /// `table:content-validations`.
    pub validations: Vec<crate::validation::Validation>,
    /// The slides of a presentation (ODP), in order, which its body holds
    /// in place of text; none for another document.
    pub slides: Option<Vec<crate::slides::SlideBody>>,
    /// The page templates of a page layout document, in
    /// `desk:page-templates` (W095, odf-extensions.md).
    pub page_templates: Vec<PageTemplate>,
    /// The gradients that graphic styles fill with, by name.
    pub gradients: Vec<crate::draw::Gradient>,
    /// The markers at the ends of lines, by name.
    pub markers: Vec<crate::draw::Marker>,
    /// The patterns of dashed lines, by name.
    pub stroke_dashes: Vec<crate::draw::StrokeDash>,
    /// The pictures that graphic styles fill with, by name.
    pub fill_images: Vec<crate::draw::FillImage>,
    /// The tracked changes of the body (`text:tracked-changes`): the
    /// insertions and deletions that its text marks (W148).
    pub tracked_changes: Vec<ChangedRegion>,
    /// `text:track-changes` of `text:tracked-changes`: whether changes
    /// are being tracked.
    pub track_changes: bool,
    /// What the reader left out of the body and of the headers and
    /// footers, by the name of its element, with how many times: tables
    /// (`table`, whose text is read as paragraphs), comments
    /// (`annotation`), tracked changes of formatting (`changed-region`)
    /// and drawing
    /// objects that Desk does not read, as charts and embedded objects
    /// (`object`). The pages captured that cannot be read are `capture`.
    pub skipped: Vec<(String, usize)>,
    /// The links to pictures, movies and sounds that the reader got no
    /// file for, in the order of the links, each with the reason.
    pub unread: Vec<(String, Unread)>,
}

/// Why the reader has no file for a link of the document.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unread {
    /// The package has no such file.
    Missing,
    /// The file is larger than [`crate::package::MAX_STREAM`], or the
    /// files before it took all that they may ([`crate::most_files`]).
    TooLarge,
    /// The link leaves the package, which is never followed.
    Outside,
}

/// The configuration of the footnotes or the endnotes of a document
/// (`text:notes-configuration`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NotesConfiguration {
    /// `text:note-class`: `footnote` or `endnote`.
    pub class: String,
    /// `style:num-format`, such as `1` or `i`.
    pub num_format: Option<String>,
    /// `text:start-numbering-at`: `document`, `chapter` or `page`.
    pub start_numbering_at: Option<String>,
    /// `text:footnotes-position`: `text`, `page`, `section` or `document`.
    pub footnotes_position: Option<String>,
}

/// A level of a table of contents: the paragraphs of a style
/// (`text:index-source-style`) and the template of their entries
/// (`text:table-of-content-entry-template`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TocLevel {
    /// The paragraph style listed.
    pub style: String,
    /// `text:style-name` of the entries.
    pub entry: String,
    /// Whether the entries show a page number (`text:index-entry-page-number`).
    pub page_number: bool,
    /// Whether the page number is a link to the heading
    /// (`text:index-entry-link-start` and `text:index-entry-link-end`).
    pub link: bool,
}

/// The headers and footers of a master page (`style:master-page`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MasterPage {
    /// `style:header`: the header of every page that has no other.
    pub header: Option<HeaderFooter>,
    /// `style:header-first`: the header of the first page.
    pub header_first: Option<HeaderFooter>,
    /// `style:header-left`: the header of left pages.
    pub header_left: Option<HeaderFooter>,
    /// `style:footer`.
    pub footer: Option<HeaderFooter>,
    /// `style:footer-first`.
    pub footer_first: Option<HeaderFooter>,
    /// `style:footer-left`.
    pub footer_left: Option<HeaderFooter>,
    /// The drawing objects of the master page, which show on every page
    /// that uses it, behind the text.
    pub objects: Vec<crate::draw::DrawObject>,
    /// What fills its pages: the `draw:fill` of the
    /// `style:page-layout-properties` of its page layout (W098). A master
    /// page with one has a page layout of its own.
    pub background: Option<PageFill>,
    /// `desk:match-previous`: whether the master page is there only for
    /// the background of its section, whose headers, footers and master
    /// objects are those of the section before, copied (W098).
    pub match_previous: bool,
    /// The `style:num-format` of its page layout: how the numbers of its
    /// pages are written (W094).
    pub num_format: Option<String>,
    /// How many bytes a copy of it for another section weighs, with the
    /// cells of its tables, as it was read; 0 for one that was not read.
    pub weight: Weight,
}

/// How many bytes something read weighs. It tells what a copy costs, not
/// what the thing is: two of any weight are equal.
#[derive(Clone, Copy, Debug, Default, Eq)]
pub struct Weight(pub usize);

impl PartialEq for Weight {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

/// What fills the pages of a page layout, in its
/// `style:page-layout-properties` (W098).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PageFill {
    /// `draw:fill`: `solid`, `gradient` or `bitmap`.
    pub fill: String,
    /// `draw:fill-color`, and `fo:background-color` for older readers.
    pub color: Option<Color>,
    /// `draw:fill-gradient-name`.
    pub gradient_name: Option<String>,
    /// `draw:fill-image-name`.
    pub image_name: Option<String>,
    /// `style:repeat`: `no-repeat`, `repeat` or `stretch`.
    pub repeat: Option<String>,
    /// `desk:fill-image-mode`: how Pages sizes the picture.
    pub image_mode: Option<String>,
    /// `draw:fill-image-width`: how wide the picture is when it repeats,
    /// when it is given as a length.
    pub image_width: Option<Length>,
    /// `draw:fill-image-height`.
    pub image_height: Option<Length>,
    /// `desk:fill-tint`: a color laid over the picture.
    pub tint: Option<Color>,
    /// `desk:fill-tint-opacity`, in percent.
    pub tint_opacity: Option<f64>,
}

/// A header or a footer.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct HeaderFooter {
    /// `style:display`: whether pages show it; false keeps its text
    /// hidden.
    pub display: bool,
    /// Its paragraphs: those of its left field, which alone is the whole
    /// header.
    pub paragraphs: Vec<Paragraph>,
    /// The paragraphs of its centre field (W096), written after the left
    /// ones with `desk:header-field="center"`.
    pub centre: Vec<Paragraph>,
    /// The paragraphs of its right field (W096), written last with
    /// `desk:header-field="right"`.
    pub right: Vec<Paragraph>,
}

/// The size of the header or the footer of a page layout
/// (`style:header-footer-properties`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct HeaderFooterStyle {
    /// `fo:min-height`: the height it takes at least.
    pub min_height: Option<Length>,
    /// The space between it and the body: `fo:margin-bottom` of a
    /// header, `fo:margin-top` of a footer.
    pub spacing: Option<Length>,
}

/// The columns of a section or of the pages (`style:columns`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Columns {
    /// `fo:column-count`.
    pub count: u8,
    /// `fo:column-gap`, between columns as wide as each other, when the
    /// columns are not given one by one.
    pub gap: Option<Length>,
    /// The columns one by one (`style:column`), when given.
    pub columns: Vec<Column>,
}

/// One column (`style:column`): its part of the width, with the space on
/// either side of it, which is half of the gap to its neighbor.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Column {
    /// `style:rel-width`: its part of the width, out of the sum of the
    /// parts of every column, gaps included.
    pub rel_width: u32,
    /// `fo:start-indent`.
    pub start_indent: Length,
    /// `fo:end-indent`.
    pub end_indent: Length,
}

/// The page a section starts on (`desk:section-start`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SectionStart {
    /// `any`: the next page.
    Any,
    /// `left`: the next left page.
    Left,
    /// `right`: the next right page.
    Right,
}

/// A section style (`style:family="section"`), which sets the columns
/// and margins of the text of a section.
///
/// A section of Pages, which starts on a new page and numbers its pages,
/// has the `desk:` attributes of one; the first paragraph of it also
/// breaks the page and sets its number, for other programs.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SectionStyle {
    /// `style:name`.
    pub name: String,
    /// `fo:margin-left`.
    pub margin_left: Option<Length>,
    /// `fo:margin-right`.
    pub margin_right: Option<Length>,
    /// `style:columns`.
    pub columns: Option<Columns>,
    /// `style:writing-mode`: with `rl-tb` the first column is at the right.
    pub writing_mode: Option<WritingMode>,
    /// `desk:space-before`: the space above the section.
    pub space_before: Option<Length>,
    /// `desk:space-after`: the space below the section.
    pub space_after: Option<Length>,
    /// `desk:new-page`: whether the section starts on a new page.
    pub new_page: Option<bool>,
    /// `text:dont-balance-text-columns`: whether the columns fill down
    /// the page rather than end at the same height.
    pub dont_balance: Option<bool>,
    /// `desk:section-start`: the page that a section of Pages starts on,
    /// when the section is one.
    pub section_start: Option<SectionStart>,
    /// `desk:first-page-different`.
    pub first_page_different: Option<bool>,
    /// `desk:left-right-different`.
    pub left_right_different: Option<bool>,
    /// `desk:page-number-format`: how the numbers of the pages of the
    /// section are written, as `style:num-format` (W094).
    pub page_number_format: Option<String>,
    /// `desk:hide-first-page`: whether the first page of the section
    /// shows no header and footer (W094).
    pub hide_first_page: Option<bool>,
}

/// How a document shows, as the first view of `ooo:view-settings` in
/// `settings.xml` says, with the items that LibreOffice writes.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ViewSettings {
    /// `ZoomType`: 0 for a percentage, 2 for a whole page, 3 for the
    /// width of the page.
    pub zoom_type: Option<i16>,
    /// `ZoomFactor`, the percentage.
    pub zoom_factor: Option<i16>,
    /// `ViewLayoutColumns`: how many pages show side by side.
    pub columns: Option<i16>,
    /// `DeskOutlineView`: whether Desk shows the document as an outline.
    pub outline: Option<bool>,
    /// `DeskOutlineLevels`: how many levels of topics the outline shows,
    /// without the text under them.
    pub outline_levels: Option<i16>,
    /// `DeskOutlineFirstLine`: whether the outline shows only the first
    /// line of each paragraph.
    pub outline_first_line: Option<bool>,
    /// `DeskOutlineThumbnails`: whether the outline shows objects in
    /// miniature.
    pub outline_thumbnails: Option<bool>,
    /// `DeskMarkupView`: how tracked changes show: `markup`,
    /// `without-deletions` or `final` (W148).
    pub markup: Option<String>,
}

impl ViewSettings {
    /// Whether it says nothing.
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

/// The settings of the text of a document, which ODF has no place for and
/// Desk keeps in `settings.xml`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TextSettings {
    /// Whether the document is hyphenated, when it says.
    pub hyphenation: Option<bool>,
    /// Whether the document uses ligatures, when it says.
    pub ligatures: Option<bool>,
    /// The words never hyphenated.
    pub never_hyphenate: Vec<String>,
    /// Whether the space between two paragraphs is the larger of the space
    /// below the first and the space above the second, as in Pages, rather
    /// than their sum, as in other programs. Desk writes it as true.
    pub larger_spacing: Option<bool>,
    /// Where the notes go: `footnotes`, `document` or `section` for
    /// endnotes.
    pub note_kind: Option<String>,
    /// How notes are numbered: `arabic`, `roman` or `symbols`.
    pub note_format: Option<String>,
    /// Where their numbers start again: `continuous`, `page` or
    /// `section`.
    pub note_numbering: Option<String>,
    /// The space between notes, as `10pt`.
    pub note_gap: Option<String>,
    /// Whether links do nothing when clicked.
    pub links_inactive: Option<bool>,
    /// The names of the paragraph styles whose paragraphs a link to a
    /// bookmark suggests (W101), one a line; none until chosen.
    pub bookmark_suggestions: Option<Vec<String>>,
    /// Whether the tracking of changes is paused (W148): changes are
    /// made as they are, while those kept stay. `text:track-changes`
    /// says false then, as other programs track none.
    pub tracking_paused: bool,
    /// How far the header is from the top of the paper, as `36pt`, while
    /// the pages show none, which ODF has no place for.
    pub header_margin: Option<String>,
    /// How far the footer is from the bottom of the paper, while the pages
    /// show none.
    pub footer_margin: Option<String>,
    /// How many pages a page layout document has, which marks it as one:
    /// its body is only the empty paragraphs that give other programs its
    /// pages.
    pub layout_pages: Option<u32>,
    /// The guides fixed on the pages (OBJ-28), each `h` for one across
    /// the page or `v` for one down it, and its distance from the top or
    /// the left edge of the paper: `h 72pt`.
    pub guides: Vec<String>,
    /// The styles of drop caps (PXV-06), one a line, as the filter writes
    /// them; none when the document has those of a new one.
    pub drop_cap_styles: Option<Vec<String>>,
    /// The chart styles (W080), one a line, as the filter writes them;
    /// none when the document has those of a new one.
    pub chart_styles: Option<Vec<String>>,
    /// The custom formats of cells (PXV-18), one a line, as the filter
    /// writes them.
    pub custom_formats: Vec<String>,
    /// The colours that authors chose for the document (W150), one a
    /// line, as the filter writes them.
    pub author_colors: Vec<String>,
    /// The source of the mail merge (W105): `CurrentDatabaseDataSource`,
    /// as LibreOffice names it, the file of the data or the group of
    /// contacts.
    pub merge_source: Option<String>,
    /// `CurrentDatabaseCommand`: the table of the source.
    pub merge_table: Option<String>,
    /// `MergeSourceKind`: `contacts`, `vcard` or `spreadsheet`.
    pub merge_kind: Option<String>,
    /// `MergePopulateWith`: the field of the source that fills a merge
    /// field, one per line, the name of the merge field and that of the
    /// field of the source with a tab between them (B-080).
    pub merge_populate: Vec<(String, String)>,
    /// `MergeClosestMatch`: `false` when a merge field without a datum
    /// takes none of another field (B-080).
    pub merge_closest: Option<bool>,
}

/// A list style (`text:list-style`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ListStyle {
    /// `style:name`.
    pub name: String,
    /// `style:display-name`, the name shown, when it differs.
    pub display_name: Option<String>,
    /// The levels it sets, in any order.
    pub levels: Vec<ListLevelStyle>,
}

impl ListStyle {
    /// The name shown to the user.
    pub fn shown_name(&self) -> &str {
        self.display_name.as_deref().unwrap_or(&self.name)
    }
}

/// What starts the items of a level.
#[derive(Clone, Debug, PartialEq)]
pub enum ListLabel {
    /// `text:list-level-style-bullet`, with its `text:bullet-char`.
    Bullet(char),
    /// `text:list-level-style-number`.
    Number {
        /// `style:num-format`: `1`, `I`, `i`, `A`, `a`, or empty for no
        /// number, when only the prefix and the suffix show.
        format: String,
        /// `style:num-prefix`.
        prefix: String,
        /// `style:num-suffix`.
        suffix: String,
        /// `text:display-levels`: how many levels the label shows, as 3
        /// for 1.1.1.
        display_levels: u8,
        /// `text:start-value`.
        start: u32,
    },
    /// `text:list-level-style-image`: a picture of the package.
    Image {
        /// `xlink:href`: the path of the picture in the package, as
        /// `Pictures/bullet1.png`.
        href: String,
        /// `fo:width` of `style:list-level-properties`.
        width: Option<Length>,
        /// `fo:height` of `style:list-level-properties`.
        height: Option<Length>,
        /// `desk:raise`: how far the picture is raised from where it
        /// stands, lowered when negative, which ODF has no attribute for.
        raise: Option<Length>,
    },
}

/// A level of a list style.
#[derive(Clone, Debug, PartialEq)]
pub struct ListLevelStyle {
    /// `text:level`, from 1.
    pub level: u8,
    /// The label.
    pub label: ListLabel,
    /// `text:space-before` of `style:list-level-properties`: from the
    /// indent of the paragraph to the label. With the label alignment
    /// mode of LibreOffice, from its margin and text indent.
    pub space_before: Option<Length>,
    /// `text:min-label-width`: from the label to the text, or the width
    /// of the label when it is wider.
    pub min_label_width: Option<Length>,
    /// `text:label-followed-by` of the label alignment mode: `listtab`,
    /// `space` or `nothing`. Written in that mode when it is not a tab.
    pub followed_by: Option<String>,
    /// `text:bullet-relative-size`, in percent; for a picture,
    /// `desk:relative-size`, its height in percent of the size of the text,
    /// which ODF has no attribute for.
    pub relative_size: Option<f64>,
    /// `style:text-properties` of the label.
    pub text: TextProperties,
}

/// A function key that applies a style.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StyleShortcut {
    /// The function key, from 1 for F1 to 8 for F8.
    pub key: u8,
    /// The family of the style.
    pub family: Family,
    /// The `style:name` of the style.
    pub style: String,
}

impl TextDocument {
    /// A style by family and name, among the automatic styles first.
    pub fn style(&self, family: Family, name: &str) -> Option<&Style> {
        self.automatic_styles
            .iter()
            .chain(&self.styles)
            .find(|s| s.family == family && s.name == name)
    }

    /// The name of the master page of the document.
    pub fn master_name(&self) -> &str {
        self.master_name.as_deref().unwrap_or(STANDARD)
    }
}

/// The master page that a paragraph style of ODF starts, or those it comes
/// from, found by `style`.
pub fn master_page_of<'a>(
    name: &str,
    style: impl Fn(&str) -> Option<&'a Style>,
) -> Option<&'a str> {
    let mut style_of = style(name);
    // shortcut: the 32 nearest styles, when a file nests more of them
    for _ in 0..32 {
        let own = style_of?;
        if let Some(master) = &own.master_page {
            return Some(master.as_str()).filter(|name| !name.is_empty());
        }
        style_of = own.parent.as_deref().and_then(&style);
    }
    None
}

/// The document information.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Meta {
    /// `dc:title`.
    pub title: Option<String>,
    /// `dc:subject`.
    pub subject: Option<String>,
    /// `dc:description`, the comments.
    pub description: Option<String>,
    /// `meta:keyword`, one per keyword.
    pub keywords: Vec<String>,
    /// `meta:initial-creator`, who made the document.
    pub initial_creator: Option<String>,
    /// `dc:creator`, who saved it last.
    pub creator: Option<String>,
    /// `meta:generator`, the program that saved it.
    pub generator: Option<String>,
}

/// The family of a style.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Family {
    /// A paragraph style, which may also set text properties.
    #[default]
    Paragraph,
    /// A text style, for spans.
    Text,
    /// A list style (`text:list-style`), which is not a `style:style`.
    List,
    /// A graphic style, for drawing objects.
    Graphic,
    /// A table style (`table`).
    Table,
    /// A style of table columns (`table-column`).
    TableColumn,
    /// A style of table rows (`table-row`).
    TableRow,
    /// A style of table cells (`table-cell`), which may also set
    /// paragraph and text properties for the text of the cells.
    TableCell,
}

/// A style.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Style {
    /// `style:name`, the name that the content refers to.
    pub name: String,
    /// `style:display-name`, the name shown, when it differs.
    pub display_name: Option<String>,
    /// `style:family`.
    pub family: Family,
    /// `style:parent-style-name`.
    pub parent: Option<String>,
    /// `style:next-style-name`.
    pub next: Option<String>,
    /// `style:list-style-name`, of a paragraph style: empty for no list.
    pub list_style: Option<String>,
    /// `style:master-page-name`, of a paragraph style: the master page
    /// that a paragraph of it starts, on a new page. An empty name says
    /// that it starts none, whatever the style it comes from.
    pub master_page: Option<String>,
    /// Properties of the properties elements.
    pub properties: Properties,
}

impl Style {
    /// The name shown to the user.
    pub fn shown_name(&self) -> &str {
        self.display_name.as_deref().unwrap_or(&self.name)
    }
}

/// The paragraph and text properties of a style.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Properties {
    /// `style:paragraph-properties`.
    pub paragraph: ParagraphProperties,
    /// `style:text-properties`.
    pub text: TextProperties,
    /// `style:graphic-properties`, of a graphic style.
    pub graphic: crate::draw::GraphicProperties,
    /// `style:table-properties`, `style:table-column-properties`,
    /// `style:table-row-properties` and `style:table-cell-properties`, of
    /// the styles of tables.
    pub table: crate::table::TableProperties,
}

/// A line under or through text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Line {
    /// No line.
    None,
    /// One line.
    Single,
    /// Two lines.
    Double,
}

/// The color of a line through text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LineColor {
    /// The color of the text (`font-color`).
    FontColor,
    /// A color of its own.
    Color(Color),
}

/// `style:text-position`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum TextPosition {
    /// `super`, raised as the application sees fit.
    Super,
    /// `sub`, lowered as the application sees fit.
    Sub,
    /// Raised by a percentage of the font size, lowered when negative.
    Percent(f64),
}

/// The text properties Desk reads.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TextProperties {
    /// The font family, from `style:font-name` through the font face
    /// declarations, or from `fo:font-family`.
    pub font_family: Option<String>,
    /// `fo:font-size`, when it is a length.
    pub font_size: Option<Length>,
    /// `fo:font-size`, when it is a percentage of the parent style.
    pub font_size_percent: Option<f64>,
    /// `fo:font-weight` as a number, 400 for `normal` and 700 for `bold`.
    pub font_weight: Option<u16>,
    /// `fo:font-style`: true for italic or oblique.
    pub italic: Option<bool>,
    /// `style:text-underline-style` and `style:text-underline-type`.
    pub underline: Option<Line>,
    /// `style:text-underline-color`.
    pub underline_color: Option<LineColor>,
    /// `style:text-line-through-style` and `style:text-line-through-type`.
    pub line_through: Option<Line>,
    /// `style:text-line-through-color`.
    pub line_through_color: Option<LineColor>,
    /// `fo:color`.
    pub color: Option<Color>,
    /// `style:text-position`.
    pub position: Option<TextPosition>,
    /// The size of raised or lowered text, as a percentage, from the second
    /// value of `style:text-position`.
    pub position_scale: Option<f64>,
    /// `fo:text-transform`.
    pub transform: Option<TextTransform>,
    /// `fo:font-variant`: true for small capitals.
    pub small_caps: Option<bool>,
    /// `fo:language`.
    pub language: Option<String>,
    /// `fo:country`.
    pub country: Option<String>,
    /// `fo:script`.
    pub script: Option<String>,
    /// `fo:letter-spacing`, zero for `normal`.
    pub letter_spacing: Option<Length>,
    /// `style:text-outline`.
    pub outline: Option<bool>,
    /// `desk:text-outline`: the line of an outline that is not the fine
    /// one of ODF, as its width, its style, its color and whether the
    /// letters are filled.
    pub outline_line: Option<String>,
    /// `fo:text-shadow`.
    pub shadow: Option<TextShadow>,
    /// `style:text-emphasize`: `none`, or a mark and its side, as
    /// `dot above` (W071).
    pub emphasis: Option<String>,
    /// `fo:background-color`.
    pub background: Option<Background>,
    /// `fo:hyphenate`: whether words break with hyphens at the ends of
    /// lines.
    pub hyphenate: Option<bool>,
    /// `desk:hyphenate`: whether the paragraph allows hyphens when its
    /// document hyphenates, written when the document does not, which
    /// then writes `fo:hyphenate` false for other programs.
    pub desk_hyphenate: Option<bool>,
    /// `desk:shadow-opacity`: the opacity of `fo:text-shadow`, in percent,
    /// which ODF has no field for.
    pub shadow_opacity: Option<f64>,
    /// `desk:tracking`: the spacing of letters in thousandths of the font
    /// size, as Pages measures it, beside the length of
    /// `fo:letter-spacing` that other programs read.
    pub tracking: Option<i32>,
    /// `desk:title-case`: whether `fo:text-transform="capitalize"` leaves
    /// the short words that join others in lower case, as Title Case of
    /// Pages does, rather than capitalizing every word (FMT-07, W054).
    pub title_case: Option<bool>,
    /// `desk:text-fill`: `gradient` or `bitmap` when a gradient or a
    /// picture fills the letters in place of `fo:color` (PXV-04).
    pub fill: Option<String>,
    /// `desk:text-fill-gradient-name`: the `draw:gradient` of
    /// `office:styles` that fills the letters.
    pub fill_gradient_name: Option<String>,
    /// `desk:text-fill-image-name`: the `draw:fill-image` of
    /// `office:styles` that fills the letters.
    pub fill_image_name: Option<String>,
    /// `desk:text-fill-image-mode`: how the picture is sized to the
    /// letters, `scale-to-fill`, `scale-to-fit`, `stretch`,
    /// `original-size` or `tile`.
    pub fill_image_mode: Option<String>,
    /// `desk:text-fill-image-scale`: the size of the picture that repeats,
    /// in percent of its own.
    pub fill_image_scale: Option<f64>,
    /// `desk:text-fill-tint`: a color laid over the picture.
    pub fill_tint: Option<Color>,
    /// `desk:text-fill-tint-opacity`, in percent.
    pub fill_tint_opacity: Option<f64>,
    /// `desk:text-fill-page`: whether the gradient runs across the whole
    /// page rather than the text that has it (W052).
    pub fill_page: Option<bool>,
    /// `text:display="none"`: the text is hidden.
    pub hidden: bool,
}

/// `fo:text-shadow`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum TextShadow {
    /// `none`.
    None,
    /// A shadow, written as in CSS: the offsets right and down, then the
    /// blur and the color when there are.
    Shadow {
        /// The offset to the right.
        dx: Length,
        /// The offset down.
        dy: Length,
        /// The radius of the blur.
        blur: Option<Length>,
        /// The color, the color of the text when missing.
        color: Option<Color>,
    },
}

/// `fo:background-color`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Background {
    /// `transparent`.
    Transparent,
    /// A color.
    Color(Color),
}

/// The style of a border line, from `fo:border` and its sides.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BorderLine {
    /// `solid`, and the styles Desk draws as solid, as `double`.
    Solid,
    /// `dashed`.
    Dashed,
    /// `dotted`.
    Dotted,
}

/// A side of `fo:border`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Border {
    /// `none`, or a hidden line.
    None,
    /// A line.
    Line {
        /// The width.
        width: Length,
        /// The style.
        style: BorderLine,
        /// The color.
        color: Color,
    },
}

/// `fo:text-transform`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextTransform {
    /// `none`.
    None,
    /// `uppercase`.
    Uppercase,
    /// `lowercase`.
    Lowercase,
    /// `capitalize`.
    Capitalize,
}

/// `style:writing-mode`: the direction of the lines and of the text in
/// them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WritingMode {
    /// `lr-tb` or `lr`: from left to right, lines from top to bottom.
    LrTb,
    /// `rl-tb` or `rl`: from right to left, lines from top to bottom.
    RlTb,
    /// `tb-rl` or `tb`: from top to bottom, lines from right to left.
    TbRl,
    /// `tb-lr`: from top to bottom, lines from left to right.
    TbLr,
    /// `page`: that of the page.
    Page,
}

impl WritingMode {
    /// The mode named by the value of the attribute.
    pub fn parse(value: &str) -> Option<Self> {
        match value.trim() {
            "lr-tb" | "lr" => Some(Self::LrTb),
            "rl-tb" | "rl" => Some(Self::RlTb),
            "tb-rl" | "tb" => Some(Self::TbRl),
            "tb-lr" => Some(Self::TbLr),
            "page" => Some(Self::Page),
            _ => None,
        }
    }

    /// The value of the attribute.
    pub fn name(self) -> &'static str {
        match self {
            Self::LrTb => "lr-tb",
            Self::RlTb => "rl-tb",
            Self::TbRl => "tb-rl",
            Self::TbLr => "tb-lr",
            Self::Page => "page",
        }
    }
}

/// `fo:text-align`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextAlign {
    /// `start`.
    Start,
    /// `left`.
    Left,
    /// `center`.
    Center,
    /// `end`.
    End,
    /// `right`.
    Right,
    /// `justify`.
    Justify,
}

/// `fo:line-height`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum LineHeight {
    /// `normal`.
    Normal,
    /// A percentage of the normal height.
    Percent(f64),
    /// An exact height.
    Exactly(Length),
}

/// `fo:break-before`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Break {
    /// `auto`: no break.
    Auto,
    /// `page`.
    Page,
    /// `column`.
    Column,
}

/// The paragraph properties Desk reads.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ParagraphProperties {
    /// `fo:text-align`.
    pub align: Option<TextAlign>,
    /// `desk:text-align` as `auto`: the text sits by its kind and its
    /// direction, and `align` is what other programs show.
    pub align_auto: bool,
    /// `style:writing-mode`.
    pub writing_mode: Option<WritingMode>,
    /// `fo:line-height`.
    pub line_height: Option<LineHeight>,
    /// `style:line-height-at-least`.
    pub line_height_at_least: Option<Length>,
    /// `style:line-spacing`, the space added between lines.
    pub line_spacing: Option<Length>,
    /// `fo:margin-top`, the space above.
    pub margin_top: Option<Length>,
    /// `fo:margin-bottom`, the space below.
    pub margin_bottom: Option<Length>,
    /// `fo:margin-left`.
    pub margin_left: Option<Length>,
    /// `fo:margin-right`.
    pub margin_right: Option<Length>,
    /// `fo:text-indent`, the indent of the first line.
    pub text_indent: Option<Length>,
    /// `fo:break-before`.
    pub break_before: Option<Break>,
    /// `style:page-number`: the number of the page that a paragraph
    /// starting a page has, or `Some(None)` for `auto`, which counts on.
    pub page_number: Option<Option<u32>>,
    /// `fo:keep-with-next`: true for `always`.
    pub keep_with_next: Option<bool>,
    /// `fo:keep-together`: true for `always`.
    pub keep_together: Option<bool>,
    /// `fo:widows`.
    pub widows: Option<u32>,
    /// `fo:orphans`.
    pub orphans: Option<u32>,
    /// `style:tab-stops`: the stops, empty when the element is there with
    /// none, which takes away those of the parent style.
    pub tab_stops: Option<Vec<TabStop>>,
    /// `style:tab-stop-distance`, the distance between default stops.
    pub tab_stop_distance: Option<Length>,
    /// `fo:background-color`.
    pub background: Option<Background>,
    /// `fo:border-top`, or `fo:border`.
    pub border_top: Option<Border>,
    /// `fo:border-bottom`, or `fo:border`.
    pub border_bottom: Option<Border>,
    /// `fo:border-left`, or `fo:border`.
    pub border_left: Option<Border>,
    /// `fo:border-right`, or `fo:border`.
    pub border_right: Option<Border>,
    /// `fo:padding-top`, or `fo:padding`: the distance between the text
    /// and its top border.
    pub padding_top: Option<Length>,
    /// `fo:padding-bottom`, or `fo:padding`.
    pub padding_bottom: Option<Length>,
    /// `fo:padding-left`, or `fo:padding`.
    pub padding_left: Option<Length>,
    /// `fo:padding-right`, or `fo:padding`.
    pub padding_right: Option<Length>,
    /// `desk:border-rounded`: whether the corners of a border all around
    /// are rounded.
    pub border_rounded: Option<bool>,
    /// `style:drop-cap`.
    pub drop_cap: Option<DropCap>,
}

/// `style:drop-cap`: the first characters of a paragraph made as tall as
/// some of its lines.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DropCap {
    /// `style:length`: how many characters, or 0 for `word`, the first
    /// word.
    pub length: u32,
    /// `style:lines`: how many lines tall; 1 or less is no drop cap.
    pub lines: u32,
    /// `style:distance`: the space between the characters and the text.
    pub distance: Option<Length>,
    /// `desk:drop-cap-raised`: how many of the lines the characters rise
    /// above the first line (docs/odf-extensions.md).
    pub raised: Option<u32>,
    /// `desk:drop-cap-wrap`: true for `shape`, where the lines follow the
    /// shape of the characters, false for `rectangle`.
    pub follow_shape: Option<bool>,
    /// `desk:drop-cap-outdent`: how far the characters stand out into
    /// the margin, in percent of their width.
    pub outdent: Option<u32>,
    /// The shape behind the characters, with `desk:drop-cap-fill`.
    pub background: Option<DropCapBackground>,
}

/// The shape behind the characters of a drop cap, written with
/// `desk:drop-cap-fill` (docs/odf-extensions.md).
#[derive(Clone, Debug, PartialEq)]
pub struct DropCapBackground {
    /// `desk:drop-cap-fill`: the color inside.
    pub fill: Color,
    /// `desk:drop-cap-border-width`: the width of the line around it.
    pub border_width: Option<Length>,
    /// `desk:drop-cap-border-color`: the color of that line.
    pub border_color: Option<Color>,
    /// `desk:drop-cap-border-style`: how that line is drawn, as
    /// `fo:border` names it, `solid`, `dashed` or `dotted`, or as the
    /// artistic lines of Desk, as `desk:stroke-style` names them.
    pub border_style: Option<String>,
    /// `desk:drop-cap-scale`: how tall the characters are in it, in
    /// percent of their height without it.
    pub scale: Option<u32>,
    /// `desk:drop-cap-radius`: how round its corners are, in percent of
    /// half its shorter side.
    pub radius: Option<u32>,
}

/// `style:type` of a tab stop.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TabType {
    /// `left`.
    #[default]
    Left,
    /// `center`.
    Center,
    /// `right`.
    Right,
    /// `char`: aligned on `style:char`.
    Char,
}

/// `style:leader-style` of a tab stop.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LeaderStyle {
    /// `none`.
    #[default]
    None,
    /// `solid`.
    Solid,
    /// `dotted`.
    Dotted,
    /// `dash`, and the other dashed styles.
    Dash,
}

/// `style:tab-stop`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TabStop {
    /// `style:position`, from the left margin of the paragraph, or from
    /// its indent when [`TextDocument::tabs_relative_to_indent`] is set.
    pub position: Length,
    /// `style:type`.
    pub kind: TabType,
    /// `style:char`, for a `char` stop.
    pub char: Option<char>,
    /// `style:leader-style`.
    pub leader_style: LeaderStyle,
    /// `style:leader-text`.
    pub leader_text: Option<char>,
}

/// The size and margins of the pages.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PageLayout {
    /// `fo:page-width`.
    pub width: Option<Length>,
    /// `fo:page-height`.
    pub height: Option<Length>,
    /// `fo:margin-top`.
    pub margin_top: Option<Length>,
    /// `fo:margin-bottom`.
    pub margin_bottom: Option<Length>,
    /// `fo:margin-left`.
    pub margin_left: Option<Length>,
    /// `fo:margin-right`.
    pub margin_right: Option<Length>,
    /// `style:page-usage="mirrored"`: whether left and right pages swap
    /// their margins, as pages facing each other.
    pub mirrored: Option<bool>,
    /// `style:columns`: the columns of every page.
    pub columns: Option<Columns>,
    /// `style:header-style`, when the pages have a header.
    pub header: Option<HeaderFooterStyle>,
    /// `style:footer-style`, when the pages have a footer.
    pub footer: Option<HeaderFooterStyle>,
    /// `style:writing-mode`: `tb-rl` for text that runs from top to
    /// bottom, its lines from right to left (W071).
    pub writing_mode: Option<String>,
}

/// A paragraph or heading of the body.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Paragraph {
    /// `text:style-name`.
    pub style: Option<String>,
    /// `text:outline-level`, for a heading (`text:h`).
    pub outline_level: Option<u8>,
    /// The list the paragraph is an item of, when it is in a `text:list`.
    pub list: Option<ListMember>,
    /// The section style of the `text:section` that starts at the
    /// paragraph, which goes on to the next one that starts. An empty
    /// name, when read, is the end of a section, after which the text
    /// takes the columns of the pages again.
    pub section: Option<String>,
    /// The names of the bookmarks of one point (`text:bookmark`) at the
    /// start of the paragraph, as the page references of a table of
    /// contents name it.
    pub marks: Vec<String>,
    /// Whether the paragraph is an entry of a `text:table-of-content`, in
    /// its `text:index-body`. Neighbors are one table.
    pub toc: bool,
    /// `desk:toc-scope` of that table: `document`, `section` or `next`,
    /// for the paragraphs of the whole document, of its section or those
    /// up to the next table (W100).
    pub toc_scope: Option<String>,
    /// The text, in spans of one style each.
    pub spans: Vec<Span>,
    /// The drawing objects anchored to the paragraph or in its text,
    /// written at its start.
    pub frames: Vec<crate::draw::DrawObject>,
}

impl Paragraph {
    /// Adds the list it is in, and those of the notes and the objects in
    /// its text.
    pub(crate) fn list_members<'a>(&'a self, found: &mut Vec<&'a ListMember>) {
        found.extend(&self.list);
        for span in &self.spans {
            if let Some(Field::Note(note)) = &span.field {
                for paragraph in &note.body {
                    paragraph.list_members(found);
                }
            }
        }
        for object in self.objects() {
            object.list_members(found);
        }
    }

    /// Its drawing objects: those anchored to it, and those in its text.
    pub fn objects(&self) -> impl Iterator<Item = &crate::draw::DrawObject> {
        self.frames
            .iter()
            .chain(self.spans.iter().filter_map(|s| match &s.field {
                Some(Field::Object(object)) => Some(&**object),
                _ => None,
            }))
    }

    /// Its drawing objects and those of the notes in its text.
    pub fn all_objects(&self) -> Vec<&crate::draw::DrawObject> {
        let mut all: Vec<_> = self.objects().collect();
        for span in &self.spans {
            if let Some(Field::Note(note)) = &span.field {
                all.extend(note.body.iter().flat_map(Self::all_objects));
            }
        }
        all
    }
}

impl TextDocument {
    /// The lists that the paragraphs name with the styles of
    /// `content.xml`: those of the body, of the text that deletions took,
    /// of notes and of objects.
    pub fn list_members(&self) -> Vec<&ListMember> {
        let mut found = Vec::new();
        for paragraph in self
            .body
            .iter()
            .chain(self.tracked_changes.iter().flat_map(|r| &r.deleted))
            .chain(self.slides.iter().flatten().flat_map(|s| &s.notes))
        {
            paragraph.list_members(&mut found);
        }
        for object in self
            .page_objects
            .iter()
            .chain(self.page_templates.iter().flat_map(|t| &t.objects))
            .chain(self.sheets.iter().flatten().flat_map(|s| &s.shapes))
            .chain(self.slides.iter().flatten().flat_map(|s| &s.shapes))
        {
            object.list_members(&mut found);
        }
        found
    }

    /// The lists that the headers, the footers and the objects of the
    /// master pages name with the styles of `styles.xml`.
    pub fn master_list_members(&self) -> Vec<&ListMember> {
        let mut found = Vec::new();
        for page in std::iter::once(&self.master).chain(self.masters.iter().map(|(_, m)| m)) {
            for paragraph in page.paragraphs() {
                paragraph.list_members(&mut found);
            }
            for object in &page.objects {
                object.list_members(&mut found);
            }
        }
        found
    }
}

impl MasterPage {
    /// This page for the first page of a section, with `next` for those
    /// after it (`style:next-style-name`), whose objects are those of all.
    pub(crate) fn followed_by(&self, next: &MasterPage) -> MasterPage {
        // A first page without a header of its own shows none.
        let first = |own: &Option<HeaderFooter>, always: &Option<HeaderFooter>| {
            let shown = own.iter().chain(always).find(|part| part.display);
            Some(HeaderFooter {
                display: true,
                ..shown.cloned().unwrap_or_default()
            })
        };
        MasterPage {
            header_first: first(&self.header_first, &self.header),
            footer_first: first(&self.footer_first, &self.footer),
            weight: Weight(self.weight.0.saturating_add(next.weight.0)),
            ..next.clone()
        }
    }

    /// Whether the first page of a section, and whether its left pages,
    /// have a header or a footer of their own.
    pub fn varies(&self) -> (bool, bool) {
        let shown = |a: &Option<HeaderFooter>, b: &Option<HeaderFooter>| {
            a.iter().chain(b).any(|part| part.display)
        };
        (
            shown(&self.header_first, &self.footer_first),
            shown(&self.header_left, &self.footer_left),
        )
    }

    /// The paragraphs of its headers and footers.
    pub fn paragraphs(&self) -> impl Iterator<Item = &Paragraph> {
        [
            &self.header,
            &self.header_first,
            &self.header_left,
            &self.footer,
            &self.footer_first,
            &self.footer_left,
        ]
        .into_iter()
        .flatten()
        .flat_map(|part| {
            part.paragraphs
                .iter()
                .chain(&part.centre)
                .chain(&part.right)
        })
    }
}

/// Where a paragraph is in a list.
///
/// Neighbors with the same list style are written in one `text:list`, with
/// the deeper levels nested in it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ListMember {
    /// `text:style-name` of the list: its list style.
    pub style: String,
    /// The level, from 0 for the outermost list.
    pub level: u8,
    /// `text:start-value` of the list item.
    pub start: Option<u32>,
    /// `text:style-override` of the list item: a list style whose level
    /// the item has instead of the one of its list.
    pub style_override: Option<String>,
    /// Whether it is the first item of its outermost `text:list`.
    pub first: bool,
    /// `text:continue-numbering` of its outermost `text:list`: whether
    /// the numbers go on from the list before it with the same style.
    pub continues: bool,
    /// Whether it is in a `text:list-header`: in the list, without a
    /// label, and not counted.
    pub header: bool,
}

impl Paragraph {
    /// The text of the paragraph.
    pub fn text(&self) -> String {
        self.spans.iter().map(|s| s.text.as_str()).collect()
    }

    /// The family and the name of the style that says which page starts at
    /// the paragraph: its own, or that of the table that is a line of the text
    /// by itself.
    pub fn starting_style(&self) -> Option<(Family, &str)> {
        if let Some(style) = &self.style {
            return Some((Family::Paragraph, style));
        }
        let [span] = self.spans.as_slice() else {
            return None;
        };
        let Some(Field::Object(object)) = &span.field else {
            return None;
        };
        match &object.kind {
            crate::draw::DrawKind::Table(table) => Some((Family::Table, table.style.as_deref()?)),
            _ => None,
        }
    }
}

/// A piece of a paragraph with one text style, or none.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Span {
    /// `text:style-name` of the span, a text style.
    pub style: Option<String>,
    /// The text, with spaces as they are shown, tabs as U+0009 and line
    /// breaks as [`LINE_BREAK`]. For a field, the text it shows.
    pub text: String,
    /// The field that the span is, when it is one.
    pub field: Option<Field>,
    /// `xlink:href` of the `text:a` that the span is in.
    pub link: Option<String>,
    /// The name of the bookmark (`text:bookmark-start` to
    /// `text:bookmark-end`) that the span is in.
    pub bookmark: Option<String>,
    /// The `text:ruby-text` of the `text:ruby` whose base the span is
    /// in: its reading (W071).
    pub ruby: Option<String>,
}

/// A field of the text, which shows a value that the program fills in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Field {
    /// `text:page-number`, of the current page.
    PageNumber {
        /// `style:num-format`: `1`, `i`, `I`, `a` or `A`.
        num_format: Option<String>,
    },
    /// `text:page-count`.
    PageCount {
        /// `style:num-format`.
        num_format: Option<String>,
    },
    /// `text:date`. `desk:pattern` keeps the pattern of the date in the
    /// symbols of Unicode.
    Date {
        /// The pattern, as `EEEE, d MMMM y`.
        pattern: Option<String>,
        /// `text:fixed`: whether it keeps the date it shows, rather than
        /// showing the date the document is opened.
        fixed: bool,
    },
    /// `text:file-name`, fixed at the name it shows.
    FileName {
        /// `text:display`: `full`, `path`, `name` or
        /// `name-and-extension`.
        display: String,
    },
    /// `text:database-display`, a merge field: the column of a table of
    /// a source of data. Its text is the datum it shows, or the name of
    /// the column.
    Database {
        /// `text:database-name`, the source of the data.
        database: String,
        /// `text:table-name`, its table.
        table: String,
        /// `text:column-name`, the name of the field.
        column: String,
        /// `desk:merge-sender`: a sender field (MAL-01).
        sender: bool,
        /// `desk:single-line`: an address on one line (MAL-08).
        single_line: bool,
        /// `desk:filled`: whether the text is a datum, not the name of
        /// the column.
        filled: bool,
        /// `desk:datum`: the datum, when the text shows it otherwise, as
        /// an address on one line.
        datum: Option<String>,
    },
    /// `text:bookmark-ref` with `text:reference-format="page"`: the
    /// number of the page of a bookmark, by its name.
    PageOf {
        /// `text:ref-name`.
        name: String,
    },
    /// `text:note`, a footnote or an endnote where the text refers to it.
    /// The text of the span is that of its `text:note-citation`.
    Note(Box<Note>),
    /// A drawing object in the line of the text, anchored `as-char`; the
    /// text of the span is empty.
    Object(Box<crate::draw::DrawObject>),
    /// `office:annotation`, a comment, where the text it is on starts;
    /// the text of the span is empty.
    Annotation(Box<Annotation>),
    /// `office:annotation-end`, where the text of the comment of a name
    /// ends; the text of the span is empty.
    AnnotationEnd {
        /// `office:name`.
        name: String,
    },
    /// `text:change-start`, where the text of a tracked change starts,
    /// by the `text:id` of its region; the text of the span is empty.
    ChangeStart {
        /// `text:change-id`.
        id: String,
    },
    /// `text:change-end`, where the text of a tracked change ends.
    ChangeEnd {
        /// `text:change-id`.
        id: String,
    },
    /// `text:change`, where the text that a deletion took was.
    Change {
        /// `text:change-id`.
        id: String,
    },
}

/// What a tracked change did (`text:changed-region`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ChangeKind {
    /// `text:insertion`.
    #[default]
    Insertion,
    /// `text:deletion`.
    Deletion,
    /// `text:format-change`.
    FormatChange,
}

/// A tracked change (`text:changed-region`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ChangedRegion {
    /// `text:id`, which the marks of its text name.
    pub id: String,
    /// What it did.
    pub kind: ChangeKind,
    /// `dc:creator` of its `office:change-info`.
    pub creator: Option<String>,
    /// `dc:date` of its `office:change-info`, as written.
    pub date: Option<String>,
    /// The paragraphs that a deletion took: the text after the first
    /// joined the paragraph where it was.
    pub deleted: Vec<Paragraph>,
    /// `desk:style-name` of a `text:format-change`: the text style that
    /// holds the formatting its text had before, or empty for text that
    /// had no formatting of its own, which other programs do not keep
    /// (odf-extensions.md).
    pub previous_style: Option<String>,
    /// `desk:paragraph-style-name` of a `text:format-change`: the
    /// paragraph style that holds the style and formatting that the
    /// paragraphs between its marks had before, or empty when that is not
    /// known, for a change of the formatting of paragraphs
    /// (odf-extensions.md).
    pub previous_paragraph_style: Option<String>,
    /// `desk:change-name` of its insertion, deletion or change of
    /// formatting: the name that the regions of one change share, when
    /// another change interrupts it and ODF makes a region of each piece
    /// (odf-extensions.md, B-073).
    pub change_name: Option<String>,
}

/// A comment (`office:annotation`). One with an `office:name` is on the
/// text up to the `office:annotation-end` of that name; one without is at
/// its point. A reply is a comment of its own, on the same text as the
/// comment it answers, which `desk:parent-name` names (`loext:parent-name`
/// as LibreOffice writes it).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Annotation {
    /// `office:name`.
    pub name: Option<String>,
    /// `desk:parent-name`, or `loext:parent-name`: the name of the comment
    /// it is a reply to.
    pub parent: Option<String>,
    /// `dc:creator`.
    pub creator: Option<String>,
    /// `dc:date`, as written.
    pub date: Option<String>,
    /// The text of its paragraphs, a line each, `\n` between them.
    pub text: String,
}

/// A comment on a slide or a sheet itself, in a box at a place of it: the
/// `officeooo:annotation` of a `draw:page`, as LibreOffice writes one, and
/// the `desk:annotation` of the `table:table` of a sheet
/// (odf-extensions.md).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PlacedAnnotation {
    /// The comment.
    pub annotation: Annotation,
    /// `svg:x` and `svg:y`.
    pub at: Option<(crate::Length, crate::Length)>,
    /// `svg:width` and `svg:height`.
    pub size: Option<(crate::Length, crate::Length)>,
}

/// A footnote or an endnote (`text:note`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Note {
    /// `text:id`.
    pub id: Option<String>,
    /// Whether `text:note-class` is `endnote`, not `footnote`.
    pub endnote: bool,
    /// `text:label` of its citation: the mark of its own that it shows
    /// instead of a number.
    pub label: Option<String>,
    /// The paragraphs of `text:note-body`.
    pub body: Vec<Paragraph>,
}

/// A page template of a page layout document (`desk:page-template`,
/// W095): its name, the pages that come from it and its objects, on
/// page 1.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PageTemplate {
    /// `desk:name`.
    pub name: String,
    /// `desk:pages`: the pages from 1 whose template it is.
    pub pages: Vec<u32>,
    /// Its objects, the drawing objects in it.
    pub objects: Vec<crate::draw::DrawObject>,
    /// What fills its pages (B-091): a `style:drawing-page-properties`
    /// in it, as a drawing page style has them.
    pub background: Option<PageFill>,
    /// `desk:guides`: the guides its pages show, each as one of the
    /// settings of the document, with no page (OBJ-28).
    pub guides: Vec<String>,
}
